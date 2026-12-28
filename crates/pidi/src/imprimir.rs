//! Imprimir: el diálogo es el de Windows, y las páginas las dibuja un motor encerrado. Acá se repiten
//! en la impresora, trazo por trazo.

use crate::dinamico::{Funcion, funcion};
use pidi_nucleo::Impresora;
use pidi_nucleo::papel::{Dibujo, GEOMETRICA, Imagen, Marco, Pluma, Trazo};
use pidi_nucleo::vista::Papel;
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::core::{BOOL, HRESULT, HSTRING, PCWSTR, s, w};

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

// SAFETY: después de creada la usa un solo hilo, el de la imprenta. GDI lo permite con un contexto de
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
    fn papel(&self) -> Papel {
        self.papel
    }

    fn hoja(&mut self, dibujo: &Dibujo, lugar: Marco) -> bool {
        unsafe { StartPage(self.dc) > 0 && repetir(self.dc, dibujo, lugar) && EndPage(self.dc) > 0 }
    }

    fn cerrar(self: Box<Self>, bien: bool) {
        unsafe {
            _ = if bien { EndDoc(self.dc) } else { AbortDoc(self.dc) };
            _ = DeleteDC(self.dc);
        }
    }
}

/// Dibuja la hoja en ese lugar de `dc`, que queda como estaba.
fn repetir(dc: HDC, dibujo: &Dibujo, lugar: Marco) -> bool {
    unsafe {
        let antes = SaveDC(dc);
        let bien = dibujo.recorrer(lugar, &mut |t| trazar(dc, t));
        _ = RestoreDC(dc, antes);
        bien
    }
}

/// Lo que se elige para dibujar se suelta enseguida: una hoja puede tener miles de colores.
fn con(dc: HDC, objeto: HGDIOBJ, dibujar: impl FnOnce()) {
    unsafe {
        let antes = SelectObject(dc, objeto);
        dibujar();
        SelectObject(dc, antes);
        _ = DeleteObject(objeto);
    }
}

fn con_pincel(dc: HDC, color: u32, dibujar: impl FnOnce()) {
    con(dc, unsafe { CreateSolidBrush(COLORREF(color)) }.into(), dibujar);
}

fn con_pluma(dc: HDC, p: &Pluma, dibujar: impl FnOnce()) {
    let color = COLORREF(p.color);
    let pluma = unsafe {
        if p.estilo & GEOMETRICA == 0 {
            CreatePen(PS_SOLID, 1, color)
        } else {
            let (rayas, corte) = match p.rayas.is_empty() {
                true => (None, PS_SOLID),
                false => (Some(&p.rayas[..]), PS_USERSTYLE),
            };
            let relleno = LOGBRUSH { lbStyle: BS_SOLID, lbColor: color, lbHatch: 0 };
            _ = SetMiterLimit(dc, p.punta, None);
            ExtCreatePen(PEN_STYLE(p.estilo as i32) | corte, p.ancho, &relleno, rayas)
        }
    };
    con(dc, pluma.into(), dibujar);
}

fn trazar(dc: HDC, t: Trazo) {
    let p = |(x, y): (i32, i32)| POINT { x, y };
    let manera = |alterno| if alterno { ALTERNATE } else { WINDING };
    let hacer = |f: unsafe fn(HDC) -> BOOL| _ = unsafe { f(dc) };
    unsafe {
        match t {
            Trazo::Guardar => _ = SaveDC(dc),
            Trazo::Reponer => _ = RestoreDC(dc, -1),
            Trazo::Empezar => _ = BeginPath(dc),
            Trazo::Terminar => _ = EndPath(dc),
            Trazo::Cerrar => _ = CloseFigure(dc),
            Trazo::Ir((x, y)) => _ = MoveToEx(dc, x, y, None),
            Trazo::Linea((x, y)) => _ = LineTo(dc, x, y),
            Trazo::Curva(c) => _ = PolyBezierTo(dc, &c.map(p)),
            Trazo::Rellenar { color, alterno } => {
                SetPolyFillMode(dc, manera(alterno));
                con_pincel(dc, color, || hacer(FillPath));
            }
            Trazo::Trazar(pluma) => con_pluma(dc, pluma, || hacer(StrokePath)),
            Trazo::RellenarYTrazar { color, alterno, pluma } => {
                SetPolyFillMode(dc, manera(alterno));
                con_pincel(dc, color, || con_pluma(dc, pluma, || hacer(StrokeAndFillPath)));
            }
            Trazo::Ensanchar(pluma) => con_pluma(dc, pluma, || hacer(WidenPath)),
            Trazo::Recortar { alterno } => {
                SetPolyFillMode(dc, manera(alterno));
                _ = SelectClipPath(dc, RGN_AND);
            }
            Trazo::RecortarMarco(Marco { x, y, ancho, alto }) => {
                IntersectClipRect(dc, x, y, x + ancho, y + alto);
            }
            Trazo::Segmento((x, y), b, pluma) => con_pluma(dc, pluma, || {
                _ = MoveToEx(dc, x, y, None);
                _ = LineTo(dc, b.0, b.1);
            }),
            Trazo::Pintar(Marco { x, y, ancho, alto }, color) => {
                con_pincel(dc, color, || _ = PatBlt(dc, x, y, ancho, alto, PATCOPY));
            }
            Trazo::Imagen { que, desde, en, suave } => {
                SetStretchBltMode(dc, if suave { HALFTONE } else { COLORONCOLOR });
                pegar(dc, &que, desde, en, SRCCOPY);
            }
            Trazo::Molde { que, desde, en, color } => {
                // Resultado = color donde la imagen es negra, y lo que había donde es blanca.
                const MOLDE: ROP_CODE = ROP_CODE(0x00B8_074A);
                SetStretchBltMode(dc, HALFTONE);
                con_pincel(dc, color, || pegar(dc, &que, desde, en, MOLDE));
            }
        }
    }
}

fn pegar(dc: HDC, i: &Imagen, d: Marco, en: Marco, como: ROP_CODE) {
    #[repr(C)]
    struct Info {
        cabeza: BITMAPINFOHEADER,
        colores: [u32; 256],
    }
    let mut info = Info {
        cabeza: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: i.ancho,
            biHeight: i.alto,
            biPlanes: 1,
            biBitCount: i.bits,
            ..Default::default()
        },
        colores: [0; 256],
    };
    info.colores[..i.paleta.len()].copy_from_slice(&i.paleta);
    // SAFETY: `datos` tiene todas las filas que dice la cabeza, y `colores`, todos los que puede
    // nombrar: lo revisa `papel::leer`.
    unsafe {
        StretchDIBits(
            dc,
            en.x,
            en.y,
            en.ancho,
            en.alto,
            d.x,
            d.y,
            d.ancho,
            d.alto,
            Some(i.datos.as_ptr().cast()),
            (&raw const info).cast(),
            DIB_RGB_COLORS,
            como,
        );
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pidi_nucleo::vista::{Ajuste, Area, Posicion, Puesto, en_papel, encuadrar};
    use pidi_nucleo::{Mapa, Motor};
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// PDFium va de a uno por proceso.
    static TURNO: Mutex<()> = Mutex::new(());

    fn raiz() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn pdfium() -> PathBuf {
        raiz().join("terceros/pdfium/win-x64/bin/pdfium.dll")
    }

    fn dibujar(m: &Motor, ruta: &Path, pagina: usize, lado: u32) -> Mapa {
        let area = Area { ancho: lado, alto: lado, ppp: 96 };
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
        if b.0 <= a.0 {
            return vec![0.0; 144];
        }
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

    fn diferencia(original: &Mapa, papel: &Mapa) -> f32 {
        let (a, b) = (tinta(original), tinta(papel));
        a.iter().zip(&b).map(|(a, b)| (a - b).abs()).sum::<f32>() / a.len() as f32
    }

    /// Lo que quedaría en una hoja A4 a 300 puntos por pulgada: más grande que cualquier pantalla.
    fn en_memoria(m: &Motor, ruta: &Path, pagina: usize) -> (Mapa, bool) {
        const W: i32 = 2480;
        const H: i32 = 3508;
        let papel = Papel { ancho: W, alto: H, util: (0, 0, W, H), ppp: (300, 300) };
        let mut d = m.abrir(ruta, Some("pidi")).unwrap();
        let ((x, y, ancho, alto), giro) = en_papel(d.hoja(pagina).unwrap(), papel);
        let dibujo = d.para_papel(pagina, (ancho, alto), giro).unwrap();
        let cabeza = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W,
            biHeight: -H,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let info = BITMAPINFO { bmiHeader: cabeza, ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut donde = std::ptr::null_mut();
            let mapa = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut donde, None, 0);
            let antes = SelectObject(dc, mapa.unwrap().into());
            _ = PatBlt(dc, 0, 0, W, H, WHITENESS);
            assert!(repetir(dc, &dibujo, Marco { x, y, ancho, alto }));
            _ = GdiFlush();
            let largo = (W * H * 4) as usize;
            let pixeles = std::slice::from_raw_parts(donde.cast::<u8>(), largo).to_vec();
            _ = DeleteObject(SelectObject(dc, antes));
            _ = DeleteDC(dc);
            let (ancho, alto) = (W as usize, H as usize);
            (Mapa { x: 0, y: 0, ancho, alto, pixeles }, dibujo.es_imagen())
        }
    }

    /// Cada cosa que PDFium manda de otra manera a una impresora, en su propia hoja.
    fn raros() -> PathBuf {
        let marco = "0 0 0 RG 4 w 20 20 555 802 re S\n";
        let hojas = [
            (
                "rayas",
                "8 w [40 20] 0 d 60 80 m 540 780 l S 1 J 1 j [30 25] 0 d 80 700 m 200 500 l 500 720 l S",
            ),
            (
                "transparente",
                "/T gs 1 0 0 rg 100 100 300 300 re f 0 0 1 rg 250 300 200 400 re f 0 .5 0 RG 30 w 100 700 m 500 200 l S",
            ),
            ("molde", "q .8 0 .2 rg 400 0 0 500 100 150 cm /M Do Q"),
            (
                "imagen",
                "q 300 0 0 400 60 60 cm /I Do Q q 0 200 -150 0 520 500 cm /I Do Q q 120 90 -60 150 200 550 cm /I Do Q",
            ),
            (
                "recorte",
                "q 100 100 m 300 800 500 800 500 100 c h W n .9 .3 0 rg 0 0 600 850 re f Q q BT /F 200 Tf 7 Tr 60 600 Td (Pidi) Tj ET 0 .4 .8 rg 0 0 600 850 re f Q",
            ),
            (
                "letras",
                "BT /F 90 Tf 0 .6 .2 rg 60 600 Td (Relleno) Tj 1 Tr 5 w 0 -200 Td (Borde) Tj 2 Tr 0 -200 Td (Los dos) Tj ET",
            ),
            ("degrade", "q 80 80 430 680 re W n /D sh Q"),
            ("mezcla", "1 1 0 rg 100 100 300 300 re f /X gs 0 1 1 rg 250 250 250 400 re f"),
        ];
        let mut o: Vec<Vec<u8>> = vec![];
        let hijas: Vec<_> = (0..hojas.len()).map(|i| format!("{} 0 R", 10 + 2 * i)).collect();
        o.push(b"<</Type/Catalog/Pages 2 0 R>>".into());
        o.push(format!("<</Type/Pages/Kids[{}]/Count {}>>", hijas.join(" "), hojas.len()).into());
        o.push(b"<</Font<</F 4 0 R>>/ExtGState<</T 5 0 R/X 6 0 R>>/XObject<</M 7 0 R/I 8 0 R>>/Shading<</D 9 0 R>>>>".into());
        o.push(b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into());
        o.push(b"<</Type/ExtGState/ca .5/CA .5>>".into());
        o.push(b"<</Type/ExtGState/BM/Multiply>>".into());
        let flujo = |cabeza: &str, datos: &[u8]| {
            let mut b = format!("<<{cabeza}/Length {}>>\nstream\n", datos.len()).into_bytes();
            b.extend_from_slice(datos);
            b.extend(b"\nendstream");
            b
        };
        o.push(flujo(
            "/Type/XObject/Subtype/Image/ImageMask true/Width 8/Height 8/BitsPerComponent 1",
            &[0x18, 0x3C, 0x7E, 0xFF, 0x0F, 0xF0, 0xAA, 0x55],
        ));
        let color: Vec<u8> = (0..16 * 16 * 3).map(|i| (i * 37 % 200) as u8).collect();
        o.push(flujo(
            "/Type/XObject/Subtype/Image/ColorSpace/DeviceRGB/Width 16/Height 16/BitsPerComponent 8",
            &color,
        ));
        o.push(b"<</ShadingType 2/ColorSpace/DeviceRGB/Coords[80 80 510 760]/Extend[true true]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 .7]/N 1>>>>".into());
        for (i, (_, que)) in hojas.iter().enumerate() {
            o.push(format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources 3 0 R/Contents {} 0 R>>", 11 + 2 * i).into());
            o.push(flujo("", format!("{marco}{que}").as_bytes()));
        }
        let mut b = b"%PDF-1.7\n".to_vec();
        let mut lugares = vec![];
        for (i, que) in o.iter().enumerate() {
            lugares.push(b.len());
            b.extend(format!("{} 0 obj\n", i + 1).bytes());
            b.extend(que);
            b.extend(b"\nendobj\n");
        }
        let indice = b.len();
        b.extend(format!("xref\n0 {}\n0000000000 65535 f \n", o.len() + 1).bytes());
        lugares.iter().for_each(|l| b.extend(format!("{l:010} 00000 n \n").bytes()));
        let fin = o.len() + 1;
        b.extend(
            format!("trailer\n<</Size {fin}/Root 1 0 R>>\nstartxref\n{indice}\n%%EOF").bytes(),
        );
        let ruta = std::env::temp_dir().join(format!("pidi-raros-{}.pdf", std::process::id()));
        std::fs::write(&ruta, b).unwrap();
        ruta
    }

    #[test]
    fn la_hoja_sale_igual_que_la_pantalla() {
        let _uno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let m = Motor::cargar(&pdfium()).unwrap();
        let raros = raros();
        let muestra = |n: &str| raiz().join(format!("muestras/{n}.pdf"));
        let mut casos = vec![
            (muestra("factura"), 0),
            (muestra("formulario"), 0),
            (muestra("protegido"), 0),
            (muestra("escaneo"), 0),
            (muestra("informe"), 0),
            (muestra("informe"), 1),
            (muestra("tamanos"), 0),
            (muestra("tamanos"), 2),
        ];
        casos.extend((0..8).map(|n| (raros.clone(), n)));
        let mut mal = vec![];
        for (ruta, pagina) in &casos {
            let (salio, imagen) = en_memoria(&m, ruta, *pagina);
            let d = diferencia(&dibujar(&m, ruta, *pagina, 3508), &salio);
            let nombre = ruta.file_stem().unwrap().to_string_lossy().into_owned();
            println!("{nombre}, página {}: diferencia {d:.3}, imagen: {imagen}", pagina + 1);
            // Solo las transparencias van como imagen. En Wine van más, por un error suyo con las plumas.
            let transparente = *pagina == 1 && (*ruta == raros || *ruta == muestra("informe"));
            if d >= 0.03 || (imagen != transparente && std::env::var_os("CI").is_some()) {
                mal.push((nombre, pagina + 1, d, imagen));
                let carpeta = raiz().join("target/impresos");
                std::fs::create_dir_all(&carpeta).unwrap();
                guardar(&carpeta.join(format!("raro-{}.bmp", mal.len())), &salio);
            }
        }
        _ = std::fs::remove_file(raros);
        assert!(mal.is_empty(), "{mal:?}");
    }

    fn guardar(ruta: &Path, m: &Mapa) {
        let mut b = b"BM".to_vec();
        let numeros = [54 + m.pixeles.len() as i32, 0, 54, 40, m.ancho as i32, -(m.alto as i32)];
        numeros.iter().for_each(|n| b.extend(n.to_le_bytes()));
        b.extend([1, 0, 32, 0]);
        b.extend([0; 24]);
        b.extend(&m.pixeles);
        _ = std::fs::write(ruta, b);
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
        let _uno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
        let m = Motor::cargar(&pdfium()).unwrap();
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
            let mut impresora = Box::new(EnWindows::empezar(dc, nombre, salida.to_str()).unwrap());
            let mut d = m.abrir(&raiz().join(format!("muestras/{nombre}.pdf")), clave).unwrap();
            for &n in paginas {
                let ((x, y, ancho, alto), giro) = en_papel(d.hoja(n).unwrap(), impresora.papel());
                let dibujo = d.para_papel(n, (ancho, alto), giro).unwrap();
                assert!(impresora.hoja(&dibujo, Marco { x, y, ancho, alto }));
            }
            impresora.cerrar(true);
        }
        for (nombre, paginas) in &casos {
            let salida = carpeta.join(format!("{nombre}.pdf"));
            // Windows termina de escribirlo un poco después.
            let plazo = Instant::now() + Duration::from_secs(30);
            while m.abrir(&salida, None).map_or(0, |d| d.paginas()) != paginas.len() {
                assert!(Instant::now() < plazo, "{nombre}: no se terminó de imprimir");
                std::thread::sleep(Duration::from_millis(100));
            }
            for (i, pagina) in paginas.iter().enumerate() {
                let original =
                    dibujar(&m, &raiz().join(format!("muestras/{nombre}.pdf")), *pagina, 1000);
                let diferencia = diferencia(&original, &dibujar(&m, &salida, i, 1000));
                println!("{nombre}, página {}: diferencia {diferencia:.3}", pagina + 1);
                // Un campo de formulario que no sale da más de 0,1.
                assert!(diferencia < 0.06, "{nombre}, página {}", pagina + 1);
            }
        }
    }
}
