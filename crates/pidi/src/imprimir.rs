//! Imprimir: el diálogo es el de Windows, y las páginas las manda el hilo de PDFium.

use crate::dinamico::{Funcion, funcion};
use pidi_nucleo::vista::{Papel, en_papel};
use pidi_nucleo::{Hoja, Impresora};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::core::{HRESULT, HSTRING, PCWSTR, s, w};

thread_local! {
    /// La impresora y las opciones que se eligieron la última vez.
    static ANTES: Cell<(HGLOBAL, HGLOBAL)> = const {
        let nada = HGLOBAL(std::ptr::null_mut());
        Cell::new((nada, nada))
    };
}

/// Pregunta en qué impresora y qué páginas. `None` si se cancela.
pub fn elegir(hwnd: HWND, paginas: usize, actual: usize) -> Option<(Vec<usize>, HDC)> {
    type F = unsafe extern "system" fn(*mut PRINTDLGEXW) -> HRESULT;
    type Iniciar = unsafe extern "system" fn(*const std::ffi::c_void, u32) -> HRESULT;
    let mut rangos = [PRINTPAGERANGE::default(); 32];
    let (modo, nombres) = ANTES.get();
    let mut d = PRINTDLGEXW {
        lStructSize: size_of::<PRINTDLGEXW>() as u32,
        hwndOwner: hwnd,
        hDevMode: modo,
        hDevNames: nombres,
        Flags: PD_RETURNDC | PD_USEDEVMODECOPIESANDCOLLATE | PD_NOSELECTION,
        nMaxPageRanges: rangos.len() as u32,
        lpPageRanges: rangos.as_mut_ptr(),
        nMinPage: 1,
        nMaxPage: paginas as u32,
        nCopies: 1,
        nStartPage: u32::MAX, // la pestaña general
        ..Default::default()
    };
    unsafe {
        // Algunas impresoras traen sus propias pestañas, que necesitan esto.
        if let Ok(f) = funcion(w!("ole32.dll"), s!("CoInitializeEx")) {
            _ = std::mem::transmute::<Funcion, Iniciar>(f)(std::ptr::null(), 2);
        }
        let f: F = std::mem::transmute(funcion(w!("comdlg32.dll"), s!("PrintDlgExW")).ok()?);
        let r = f(&mut d);
        ANTES.set((d.hDevMode, d.hDevNames));
        if d.hDC.is_invalid() {
            return None;
        }
        if r.is_err() || d.dwResultAction != PD_RESULT_PRINT {
            _ = DeleteDC(d.hDC);
            return None;
        }
    }
    let elegidas: Vec<usize> = if d.Flags.contains(PD_CURRENTPAGE) {
        vec![actual]
    } else if d.Flags.contains(PD_PAGENUMS) {
        let rangos = &rangos[..(d.nPageRanges as usize).min(rangos.len())];
        rangos
            .iter()
            .flat_map(|r| r.nFromPage.min(r.nToPage)..=r.nFromPage.max(r.nToPage))
            .map(|n| n as usize)
            .filter(|n| (1..=paginas).contains(n))
            .map(|n| n - 1)
            .collect()
    } else {
        (0..paginas).collect()
    };
    Some((elegidas, d.hDC))
}

pub struct EnWindows {
    dc: HDC,
    papel: Papel,
}

// SAFETY: después de creada la usa un solo hilo, el de PDFium. GDI lo permite con un contexto de
// impresora.
unsafe impl Send for EnWindows {}

impl EnWindows {
    /// Empieza el trabajo. Algunas impresoras preguntan ahí dónde guardar un archivo. Con `salida`,
    /// va a ese archivo sin preguntar.
    pub fn empezar(dc: HDC, nombre: &str, salida: Option<&str>) -> Result<Self, WIN32_ERROR> {
        let (nombre, salida) = (HSTRING::from(nombre), salida.map(HSTRING::from));
        let info = DOCINFOW {
            cbSize: size_of::<DOCINFOW>() as i32,
            lpszDocName: PCWSTR(nombre.as_ptr()),
            lpszOutput: salida.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr())),
            ..Default::default()
        };
        let ver = |que| unsafe { GetDeviceCaps(Some(dc), que) };
        let papel = Papel {
            ancho: ver(PHYSICALWIDTH),
            alto: ver(PHYSICALHEIGHT),
            util: (ver(PHYSICALOFFSETX), ver(PHYSICALOFFSETY), ver(HORZRES), ver(VERTRES)),
            ppp: (ver(LOGPIXELSX), ver(LOGPIXELSY)),
        };
        if unsafe { StartDocW(dc, &info) } <= 0 {
            let error = unsafe { GetLastError() };
            unsafe { _ = DeleteDC(dc) };
            return Err(error);
        }
        Ok(Self { dc, papel })
    }
}

impl Impresora for EnWindows {
    fn empezar(&mut self, hoja: (f32, f32)) -> Option<Hoja> {
        let (lugar, giro) = en_papel(hoja, self.papel);
        let bien = unsafe { StartPage(self.dc) } > 0;
        bien.then_some(Hoja { dc: self.dc.0, lugar, giro })
    }

    fn terminar(&mut self) -> bool {
        unsafe { EndPage(self.dc) > 0 }
    }

    fn cerrar(self: Box<Self>, bien: bool) {
        unsafe {
            _ = if bien { EndDoc(self.dc) } else { AbortDoc(self.dc) };
            _ = DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pidi_nucleo::complemento::Edicion;
    use pidi_nucleo::vista::{Ajuste, Area, Posicion, Puesto, encuadrar};
    use pidi_nucleo::{Apertura, Impresion, Mapa, Motor, Respuesta, Salida, Trabajador};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn raiz() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn pdfium() -> PathBuf {
        raiz().join("terceros/pdfium/win-x64/bin/pdfium.dll")
    }

    fn dibujar(m: &Motor, ruta: &Path, pagina: usize) -> Mapa {
        let area = Area { ancho: 1000, alto: 1000, ppp: 96 };
        let mut d = m.abrir(ruta, Some("pidi")).unwrap();
        let hoja = d.hoja(pagina).unwrap();
        let lugar = encuadrar(hoja, Ajuste::Pagina, Posicion::Inicio, area);
        let puesto = Puesto { pagina, lugar };
        let pieza = puesto.pieza(area, (0, 0)).unwrap();
        d.dibujar(&puesto, &pieza, &|| false).unwrap().unwrap()
    }

    /// Qué parte de cada uno de los 12 × 12 cuadros de la zona escrita está pintada.
    fn tinta(m: &Mapa) -> Vec<f32> {
        let oscuro = |x: usize, y: usize| {
            let p = &m.pixeles[(y * m.ancho + x) * 4..][..3];
            p.iter().any(|c| *c < 200)
        };
        let (mut a, mut b) = ((usize::MAX, usize::MAX), (0, 0));
        for y in 0..m.alto {
            for x in (0..m.ancho).filter(|x| oscuro(*x, y)) {
                a = (a.0.min(x), a.1.min(y));
                b = (b.0.max(x + 1), b.1.max(y + 1));
            }
        }
        assert!(b.0 > a.0, "la hoja salió en blanco");
        let (w, h) = (b.0 - a.0, b.1 - a.1);
        let mut n = vec![(0, 0); 144];
        for y in a.1..b.1 {
            for x in a.0..b.0 {
                let c = &mut n[(y - a.1) * 12 / h * 12 + (x - a.0) * 12 / w];
                *c = (c.0 + oscuro(x, y) as usize, c.1 + 1);
            }
        }
        n.into_iter().map(|(si, todos)| si as f32 / todos as f32).collect()
    }

    /// Imprime de verdad, en la impresora de Windows que hace un PDF, y compara con el original.
    #[test]
    fn el_papel_sale_igual_que_la_pantalla() {
        let dc = unsafe {
            CreateDCW(w!("WINSPOOL"), w!("Microsoft Print to PDF"), PCWSTR::null(), None)
        };
        if dc.is_invalid() {
            assert!(std::env::var_os("CI").is_none(), "falta «Microsoft Print to PDF»");
            return eprintln!("Sin impresora de PDF: no se prueba.");
        }
        unsafe { _ = DeleteDC(dc) };
        let (tx, rx) = mpsc::channel();
        let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
        let carpeta = raiz().join("target/impresos");
        std::fs::create_dir_all(&carpeta).unwrap();
        // Una factura, campos de formulario, y dos páginas salteadas de tamaños distintos.
        let casos = [
            ("factura", vec![0]),
            ("formulario", vec![0]),
            ("tamanos", vec![0, 2]),
            ("protegido", vec![0]),
        ];
        // A los demás no les molesta.
        let clave = Some("pidi");
        for (nombre, paginas) in &casos {
            let salida = carpeta.join(format!("{nombre}.pdf"));
            _ = std::fs::remove_file(&salida);
            let dc = unsafe {
                CreateDCW(w!("WINSPOOL"), w!("Microsoft Print to PDF"), PCWSTR::null(), None)
            };
            let impresora = EnWindows::empezar(dc, nombre, salida.to_str()).unwrap();
            let ruta = raiz().join(format!("muestras/{nombre}.pdf"));
            t.imprimir(Impresion {
                edicion: Edicion::de(&ruta.metadata().unwrap()),
                documento: Apertura { clave: clave.map(Into::into), ..ruta.into() },
                paginas: paginas.clone(),
                impresora: Box::new(impresora),
            });
        }
        t.esperar_impresiones();
        let bien = rx.try_iter().filter(|r| matches!(r, Respuesta::Impresa { como: Salida::Bien }));
        assert_eq!(bien.count(), casos.len());
        drop(t); // PDFium va de a uno por proceso
        let m = Motor::cargar(&pdfium()).unwrap();
        for (nombre, paginas) in &casos {
            let salida = carpeta.join(format!("{nombre}.pdf"));
            // Windows termina de escribirlo un poco después.
            let plazo = Instant::now() + Duration::from_secs(30);
            while m.abrir(&salida, None).map_or(0, |d| d.paginas()) != paginas.len() {
                assert!(Instant::now() < plazo, "{nombre}: no se terminó de imprimir");
                std::thread::sleep(Duration::from_millis(100));
            }
            for (i, pagina) in paginas.iter().enumerate() {
                let original = dibujar(&m, &raiz().join(format!("muestras/{nombre}.pdf")), *pagina);
                let (a, b) = (tinta(&original), tinta(&dibujar(&m, &salida, i)));
                let suma: f32 = a.iter().zip(&b).map(|(a, b)| (a - b).abs()).sum();
                let diferencia = suma / a.len() as f32;
                println!("{nombre}, página {}: diferencia {diferencia:.3}", pagina + 1);
                // Un campo de formulario que no sale da más de 0,1.
                assert!(diferencia < 0.06, "{nombre}, página {}: {a:?} {b:?}", pagina + 1);
            }
        }
    }
}
