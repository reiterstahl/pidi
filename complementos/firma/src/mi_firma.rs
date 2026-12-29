//! La ventana donde cada persona carga su firma manuscrita: la dibuja, sube una imagen o la escribe. Lo
//! que dice el aviso no se toca acá: sale siempre de su firma digital.
//!
//! Nada cambia hasta que se elige Guardar. Preparar la imagen y dibujar el aviso va en otro hilo, de a
//! uno: si mientras tanto cambió algo más, al terminar empieza de nuevo con lo último.

use crate::marco::{
    self, Boton, ENCABEZADO, control, crear_control, escribir, leer_campo, mostrar_pintada, redondo,
};
use crate::tema::{self, PAPEL, SOBRE_PAPEL, Tono};
use crate::ventana::{self, Evento, abrir_archivo, en_su_hilo, mandar, pdfium};
use esign_motor::aviso::{
    Ajustes, BYTES_MAXIMOS, Diseno, Distribucion, Estilo, FirmaPropia, preparar_imagen,
};
use pidi_firma::dibujo::Aviso;
use pidi_firma::trazo::{AZUL, NEGRO, RECUADRO, Tinta, Trazos};
use pidi_firma::{disenos, mundo, textos};
use pidi_nucleo::complemento::Dibujo;
use std::cell::RefCell;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const ANCHO: i32 = 560;
const ALTO: i32 = 516;
const LIENZO: (i32, i32) = (20, 64);
const VISTA: RECT = RECT { left: 20, top: 296, right: 20 + 316, bottom: 296 + 114 };

const GUARDAR: u16 = 1;
const CANCELAR: u16 = 2;
const DIBUJAR: u16 = 3;
const SUBIR: u16 = 4;
const ESCRIBIR: u16 = 5;
const DESHACER: u16 = 6;
const BORRAR: u16 = 7;
const ELEGIR: u16 = 8;
const NOMBRE: u16 = 9;
const LETRA: u16 = 10;
const EN_AZUL: u16 = 11;
const EN_NEGRO: u16 = 12;
const ASI_QUEDA: u16 = 13;
const LUGAR: u16 = 14;
const ARRIBA: u16 = 15;
const AL_LADO: u16 = 16;
const TAMANO: u16 = 17;
const MENOS: u16 = 18;
const MAS: u16 = 19;
const DICHO: u16 = 20;
const QUITAR: u16 = 21;

/// En el orden en que se recorren con el teclado.
const PARADAS: [u16; 17] = [
    DIBUJAR, SUBIR, ESCRIBIR, DESHACER, BORRAR, ELEGIR, NOMBRE, LETRA, EN_AZUL, EN_NEGRO, ARRIBA,
    AL_LADO, MENOS, MAS, QUITAR, CANCELAR, GUARDAR,
];

const NOMBRE_MAXIMO: usize = 60;
const TAMANOS: (f64, f64) = (0.5, 1.0);
/// Las que parecen escritas a mano. Vienen con Windows, y algunas con Office.
const LETRAS: [&str; 6] = [
    "Segoe Script",
    "Ink Free",
    "Lucida Handwriting",
    "Brush Script MT",
    "Segoe Print",
    "Gabriola",
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Como {
    Dibujar,
    Subir,
    Escribir,
}

/// De dónde sale la imagen.
enum Fuente {
    Nada,
    Lista(FirmaPropia),
    Trazos(Trazos, [u8; 3]),
    Archivo(PathBuf),
    Texto(String, &'static str, [u8; 3]),
}

/// Lo que hizo el hilo.
pub struct Hecho {
    como: Como,
    firma: Result<Option<FirmaPropia>, String>,
    /// La imagen sola, sobre blanco.
    imagen: Option<Dibujo>,
    vista: Option<Dibujo>,
}

struct Editor {
    hwnd: HWND,
    pidi: HWND,
    casa: HWND,
    tx: mpsc::Sender<Evento>,
    aviso: Arc<Aviso>,
    como: Como,
    trazos: Trazos,
    /// Lo que se ve mientras se dibuja, del tamaño de la pantalla.
    tinta: Tinta,
    dibujando: bool,
    azul: bool,
    letras: Vec<&'static str>,
    letra: usize,
    /// La que se subió, o la que ya estaba guardada.
    subida: Option<FirmaPropia>,
    /// Lo que se va a guardar.
    firma: Option<FirmaPropia>,
    ajustes: Ajustes,
    imagen: Option<Dibujo>,
    vista: Option<Dibujo>,
    trabajando: bool,
    /// Cambió algo mientras se trabajaba, y si fue la imagen, cuál es.
    falta: Option<Option<PathBuf>>,
    /// Se apretó Guardar mientras se trabajaba.
    guardar: bool,
    habia: bool,
    problema: String,
}

thread_local! {
    static EDITOR: RefCell<Option<Editor>> = const { RefCell::new(None) };
}

/// Los diálogos de Windows atienden mensajes por su cuenta: ahí ya puede estar tomado.
fn con<R>(f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
    EDITOR.with(|e| e.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn abierta() -> bool {
    EDITOR.with(|e| e.try_borrow().map_or(true, |e| e.is_some()))
}

/// `casa` es la ventana que recibe lo que hace el hilo.
pub fn abrir(casa: HWND, pidi: HWND, tx: mpsc::Sender<Evento>, aviso: Arc<Aviso>, nombre: &str) {
    if abierta() {
        return;
    }
    let Ok(hwnd) = crear(pidi) else { return };
    let subida = disenos::mia().map(|f| (*f).clone());
    let letras = LETRAS.into_iter().filter(|l| esta(l)).collect::<Vec<_>>();
    // Wine no trae ninguna, y hay que poder probar.
    #[cfg(feature = "pruebas")]
    let letras = if letras.is_empty() { vec!["DejaVu Serif", "Arial"] } else { letras };
    EDITOR.set(Some(Editor {
        hwnd,
        pidi,
        casa,
        tx,
        aviso,
        // Si ya hay una, se empieza por mostrarla.
        como: if subida.is_some() { Como::Subir } else { Como::Dibujar },
        trazos: Trazos::default(),
        tinta: Tinta::nueva(1, 1),
        dibujando: false,
        azul: true,
        letras,
        letra: 0,
        habia: subida.is_some(),
        ajustes: subida.as_ref().map(|f| f.ajustes).unwrap_or_default(),
        subida,
        firma: None,
        imagen: None,
        vista: None,
        trabajando: false,
        falta: None,
        guardar: false,
        problema: String::new(),
    }));
    escribir(control(hwnd, NOMBRE), &a_mano(nombre));
    marco::colocar(hwnd, pidi, acomodar);
    con(|e| {
        e.mostrar_modo();
        e.hacer(None);
    });
    unsafe {
        _ = EnableWindow(pidi, false);
        mostrar_pintada(hwnd);
        _ = SetForegroundWindow(hwnd);
        _ = SetFocus(Some(hwnd));
    }
}

fn cerrar() {
    let Some(e) = EDITOR.with(|e| e.try_borrow_mut().ok()?.take()) else { return };
    unsafe {
        // Antes de cerrarla: así Windows no pone otra ventana al frente.
        _ = EnableWindow(e.pidi, true);
        _ = SetForegroundWindow(e.pidi);
        _ = DestroyWindow(e.hwnd);
    }
}

/// El certificado lo trae todo en mayúsculas, y nadie firma así.
fn a_mano(nombre: &str) -> String {
    let palabra = |p: &str| {
        let mut letras = p.chars();
        let primera = letras.next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        primera + &letras.as_str().to_lowercase()
    };
    nombre.split_whitespace().map(palabra).collect::<Vec<_>>().join(" ")
}

impl Editor {
    fn ppp(&self) -> i32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96) as i32
    }

    fn escala(&self) -> f32 {
        self.ppp() as f32 / 96.0
    }

    fn a_medida(&self, r: &RECT) -> RECT {
        let k = |v: i32| v * self.ppp() / 96;
        let y = |v: i32| k(v + ENCABEZADO);
        RECT { left: k(r.left), top: y(r.top), right: k(r.right), bottom: y(r.bottom) }
    }

    fn lienzo(&self) -> RECT {
        let (x, y) = LIENZO;
        let (w, h) = (RECUADRO.0 as i32, RECUADRO.1 as i32);
        self.a_medida(&RECT { left: x, top: y, right: x + w, bottom: y + h })
    }

    fn repintar(&self, r: &RECT) {
        unsafe { _ = InvalidateRect(Some(self.hwnd), Some(r), false) };
    }

    fn color(&self) -> [u8; 3] {
        if self.azul { AZUL } else { NEGRO }
    }

    /// Deja a la vista lo de esa forma de cargarla.
    fn mostrar_modo(&mut self) {
        let suyo = |id: u16| match id {
            DESHACER | BORRAR => self.como == Como::Dibujar,
            ELEGIR => self.como == Como::Subir,
            NOMBRE | LETRA => self.como == Como::Escribir,
            EN_AZUL | EN_NEGRO => self.como != Como::Subir,
            QUITAR => self.habia,
            _ => true,
        };
        for id in GUARDAR..=QUITAR {
            let como = if suyo(id) { SW_SHOWNA } else { SW_HIDE };
            unsafe { _ = ShowWindow(control(self.hwnd, id), como) };
        }
        self.rehacer_tinta();
        self.actualizar();
    }

    /// Qué se puede apretar, qué se dice, y todo dibujado de nuevo.
    fn actualizar(&self) {
        let c = |id| control(self.hwnd, id);
        let mal = !self.problema.is_empty();
        escribir(c(DICHO), if mal { &self.problema } else { textos::solo_aca() });
        for (id, si) in [
            (GUARDAR, self.firma.is_some()),
            (DESHACER, !self.trazos.vacio()),
            (BORRAR, !self.trazos.vacio()),
            (ESCRIBIR, !self.letras.is_empty()),
            (LETRA, self.letras.len() > 1),
            (MENOS, self.ajustes.tamano > TAMANOS.0),
            (MAS, self.ajustes.tamano < TAMANOS.1),
        ] {
            unsafe {
                if !si && GetFocus() == c(id) {
                    // Si no, el teclado quedaría en un botón apagado.
                    _ = SetFocus(Some(self.hwnd));
                }
                _ = EnableWindow(c(id), si);
            }
        }
        let todo = RDW_INVALIDATE | RDW_ALLCHILDREN;
        unsafe { _ = RedrawWindow(Some(self.hwnd), None, None, todo) };
    }

    fn rehacer_tinta(&mut self) {
        let r = self.lienzo();
        self.tinta = Tinta::nueva((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let k = self.escala();
        self.trazos.pintar(&mut self.tinta, k);
    }

    fn fuente(&self) -> Fuente {
        let texto = || leer_campo(control(self.hwnd, NOMBRE)).trim().to_string();
        match self.como {
            Como::Dibujar if self.trazos.vacio() => Fuente::Nada,
            Como::Dibujar => Fuente::Trazos(self.trazos.clone(), self.color()),
            Como::Subir => self.subida.clone().map_or(Fuente::Nada, Fuente::Lista),
            Como::Escribir => match (texto(), self.letras.get(self.letra)) {
                (t, Some(l)) if !t.is_empty() => Fuente::Texto(t, l, self.color()),
                _ => Fuente::Nada,
            },
        }
    }

    /// Prepara la imagen y dibuja el aviso con ella.
    fn hacer(&mut self, archivo: Option<PathBuf>) {
        if self.trabajando {
            self.falta = Some(archivo.or(self.falta.take().flatten()));
            return;
        }
        self.trabajando = true;
        let fuente = archivo.map_or_else(|| self.fuente(), Fuente::Archivo);
        let (como, ajustes, aviso) = (self.como, self.ajustes, self.aviso.clone());
        let ancho = self.a_medida(&VISTA);
        let escala = (ancho.right - ancho.left) as f64 / disenos::FORMATO.medidas().0;
        let (casa, tx) = (self.casa.0 as isize, self.tx.clone());
        en_su_hilo(move || {
            let hecho = hacer(como, fuente, ajustes, &aviso, escala as f32);
            mandar(casa, &tx, Evento::MiFirma(Box::new(hecho)));
        });
    }

    fn llego(&mut self, h: Hecho) {
        self.trabajando = false;
        let suyo = h.como == self.como;
        match h.firma {
            Ok(f) => {
                if h.como == Como::Subir {
                    self.subida = f.clone();
                }
                if suyo {
                    self.problema.clear();
                    (self.firma, self.imagen, self.vista) = (f, h.imagen, h.vista);
                }
            }
            // Una imagen que no sirve no reemplaza a la que había.
            Err(e) if suyo && self.como == Como::Subir => self.problema = e,
            Err(e) if suyo => (self.problema, self.firma) = (e, None),
            Err(_) => {}
        }
        if let Some(archivo) = self.falta.take() {
            self.hacer(archivo);
        }
        self.actualizar();
    }

    fn pasar_a(&mut self, como: Como) {
        if self.como != como {
            self.como = como;
            (self.firma, self.imagen) = (None, None);
            self.problema.clear();
            self.mostrar_modo();
            self.hacer(None);
        }
    }

    // --- Con la mano -----------------------------------------------------------------------------

    /// En las medidas del recuadro, y adentro de él.
    fn en_el_lienzo(&self, lp: LPARAM) -> ((f32, f32), bool) {
        let (x, y) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
        let r = self.lienzo();
        let dentro = (r.left..r.right).contains(&x) && (r.top..r.bottom).contains(&y);
        let k = self.escala();
        let p = ((x - r.left) as f32 / k, (y - r.top) as f32 / k);
        ((p.0.clamp(0.0, RECUADRO.0), p.1.clamp(0.0, RECUADRO.1)), dentro)
    }

    fn apoyar(&mut self, lp: LPARAM) {
        let (p, dentro) = self.en_el_lienzo(lp);
        if self.como == Como::Dibujar && dentro {
            self.trazos.empezar(p, unsafe { GetMessageTime() } as u32);
            self.dibujando = true;
            unsafe { SetCapture(self.hwnd) };
            self.pintar_lo_nuevo();
        }
    }

    fn mover(&mut self, lp: LPARAM) {
        let p = self.en_el_lienzo(lp).0;
        if self.dibujando && self.trazos.seguir(p, unsafe { GetMessageTime() } as u32) {
            self.pintar_lo_nuevo();
        }
    }

    fn pintar_lo_nuevo(&mut self) {
        let k = self.escala();
        self.trazos.pintar_lo_nuevo(&mut self.tinta, k);
        self.repintar(&self.lienzo());
    }

    fn levantar(&mut self) {
        if std::mem::take(&mut self.dibujando) {
            self.rehacer_tinta();
            self.hacer(None);
            self.actualizar();
        }
    }

    fn apretar(&mut self, id: u16) {
        match id {
            DIBUJAR => self.pasar_a(Como::Dibujar),
            SUBIR => self.pasar_a(Como::Subir),
            ESCRIBIR => self.pasar_a(Como::Escribir),
            DESHACER | BORRAR => {
                if id == DESHACER {
                    self.trazos.deshacer();
                } else {
                    self.trazos.borrar();
                }
                self.rehacer_tinta();
                self.hacer(None);
            }
            LETRA => {
                self.letra = (self.letra + 1) % self.letras.len().max(1);
                self.hacer(None);
            }
            EN_AZUL | EN_NEGRO => {
                self.azul = id == EN_AZUL;
                self.hacer(None);
            }
            ARRIBA | AL_LADO => {
                self.ajustes.distribucion =
                    if id == ARRIBA { Distribucion::Arriba } else { Distribucion::Izquierda };
                self.hacer(None);
            }
            MENOS | MAS => {
                let paso = if id == MAS { 0.1 } else { -0.1 };
                let t = ((self.ajustes.tamano + paso) * 10.0).round() / 10.0;
                self.ajustes.tamano = t.clamp(TAMANOS.0, TAMANOS.1);
                self.hacer(None);
            }
            _ => return,
        }
        self.actualizar();
    }

    // --- Dibujar la ventana ----------------------------------------------------------------------

    fn pintar(&self, dc: HDC, todo: &RECT) {
        let (t, k) = (tema::actual(), |v: i32| v * self.ppp() / 96);
        unsafe { FillRect(dc, todo, t.pincel_barra) };
        marco::pintar_encabezado(self.hwnd, dc, textos::mi_firma());
        let r = self.lienzo();
        let marco = |r: &RECT| {
            let r =
                RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 };
            unsafe {
                SetDCBrushColor(dc, t.borde);
                FrameRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
            }
        };
        marco(&r);
        let (w, h) = ((r.right - r.left) as usize, (r.bottom - r.top) as usize);
        let mut fondo = Dibujo { ancho: w, alto: h, pixeles: vec![0xFF; w * h * 4] };
        if self.como == Como::Dibujar {
            // El renglón sobre el que se firma.
            let fila = h * 3 / 4;
            for x in k(28) as usize..w.saturating_sub(k(28) as usize) {
                fondo.pixeles[(fila * w + x) * 4..][..3].fill(0xDD);
            }
            tenir(&mut fondo, &self.tinta, self.color());
        } else if let Some(i) = &self.imagen {
            poner_en_medio(&mut fondo, i, k(12) as usize);
        }
        entregar(dc, (r.left, r.top), &fondo);
        let vacio = match self.como {
            Como::Dibujar => self.trazos.vacio().then(textos::firma_aca),
            Como::Subir => self.imagen.is_none().then(textos::que_imagen),
            Como::Escribir => self.imagen.is_none().then(textos::escribi_tu_nombre),
        };
        if let Some(dice) = vacio {
            let mut dice: Vec<u16> = dice.encode_utf16().collect();
            let mut r = RECT { bottom: r.top + (r.bottom - r.top) * 3 / 4, ..r };
            unsafe {
                let antes = SelectObject(dc, marco::letras()[0].into());
                SetBkMode(dc, TRANSPARENT);
                SetTextColor(dc, SOBRE_PAPEL);
                let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
                DrawTextW(dc, &mut dice, &mut r, modo);
                SelectObject(dc, antes);
            }
        }
        let v = self.a_medida(&VISTA);
        marco(&v);
        unsafe {
            SetDCBrushColor(dc, PAPEL);
            FillRect(dc, &v, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
        if let Some(d) = &self.vista {
            let (w, h) = ((v.right - v.left) as usize, (v.bottom - v.top) as usize);
            entregar(dc, (v.left, v.top), &d.a_medida(w, h));
        }
        if self.como == Como::Escribir {
            let c = lugares().into_iter().find(|l| l.0 == NOMBRE).unwrap().1;
            let borde = RECT {
                left: c.left - 10,
                top: c.top - 5,
                right: c.right + 10,
                bottom: c.bottom + 5,
            };
            redondo(dc, self.a_medida(&borde), k(8), t.barra, t.borde);
        }
    }
}

// --- En el otro hilo -------------------------------------------------------------------------------

fn hacer(como: Como, de: Fuente, ajustes: Ajustes, aviso: &Aviso, escala: f32) -> Hecho {
    let png = match de {
        Fuente::Nada => Ok(None),
        Fuente::Lista(mut f) => {
            f.ajustes = ajustes;
            return terminar(como, Some(f), ajustes, aviso, escala);
        }
        Fuente::Trazos(t, color) => t.imagen().map(|i| i.png(color)).transpose(),
        Fuente::Texto(t, letra, color) => escrita(&t, letra).map(|i| i.png(color)).transpose(),
        Fuente::Archivo(ruta) => leer(&ruta).and_then(|b| preparar_imagen(&b)).map(Some),
    };
    let firma = png.and_then(|p| p.map(|p| FirmaPropia::nueva(p, ajustes)).transpose());
    match firma {
        Ok(f) => terminar(como, f, ajustes, aviso, escala),
        Err(e) => {
            let firma = Err(textos::imagen_mala(&e.to_string()));
            Hecho { como, firma, imagen: None, vista: None }
        }
    }
}

fn terminar(
    como: Como,
    firma: Option<FirmaPropia>,
    ajustes: Ajustes,
    aviso: &Aviso,
    escala: f32,
) -> Hecho {
    let imagen =
        firma.as_ref().and_then(|f| f.pixeles().ok()).map(|(w, h, p)| sobre_blanco(w, h, &p));
    // Mientras no hay ninguna se ve el aviso con su lugar vacío.
    let suya = firma.clone().or_else(|| {
        let nada = imagen_vacia()?;
        FirmaPropia::nueva(nada, ajustes).ok()
    });
    let vista = suya.and_then(|f| {
        let diseno = Diseno { estilo: Estilo::MiFirma(Arc::new(f)), formato: disenos::FORMATO };
        // Al doble y achicada: las letras del aviso son muy finas.
        aviso.a_escala(&pdfium(), &diseno, escala * 2.0).ok()
    });
    Hecho { como, firma: Ok(firma), imagen, vista }
}

fn imagen_vacia() -> Option<Vec<u8>> {
    use image::{ExtendedColorType::Rgba8, ImageEncoder, codecs::png::PngEncoder};
    let mut png = vec![];
    PngEncoder::new(&mut png).write_image(&[0; 4 * 64], 16, 4, Rgba8).ok()?;
    Some(png)
}

fn leer(ruta: &Path) -> esign_motor::R<Vec<u8>> {
    let mut b = vec![];
    // Un byte más que el máximo alcanza para saber que se pasa.
    std::fs::File::open(ruta)?.take(BYTES_MAXIMOS as u64 + 1).read_to_end(&mut b)?;
    Ok(b)
}

fn sobre_blanco(ancho: u32, alto: u32, rgba: &[u8]) -> Dibujo {
    let mezcla = |c: u8, a: u8| (255 - (255 - c as u32) * a as u32 / 255) as u8;
    let punto = |p: &[u8; 4]| [mezcla(p[2], p[3]), mezcla(p[1], p[3]), mezcla(p[0], p[3]), 0xFF];
    let pixeles = rgba.as_chunks::<4>().0.iter().flat_map(punto).collect();
    Dibujo { ancho: ancho as usize, alto: alto as usize, pixeles }
}

/// Si Windows tiene esa letra: si no, pone otra sin avisar.
fn esta(letra: &str) -> bool {
    con_letra(letra, 40, |dc| {
        let mut b = [0u16; 64];
        let n = unsafe { GetTextFaceW(dc, Some(&mut b)) };
        String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]).eq_ignore_ascii_case(letra)
    })
}

fn con_letra<R>(letra: &str, alto: i32, f: impl FnOnce(HDC) -> R) -> R {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let l = CreateFontW(
            -alto,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            &HSTRING::from(letra),
        );
        let antes = SelectObject(dc, l.into());
        let r = f(dc);
        SelectObject(dc, antes);
        _ = DeleteObject(l.into());
        _ = DeleteDC(dc);
        r
    }
}

/// El nombre escrito con esa letra, en grande.
fn escrita(texto: &str, letra: &str) -> Option<Tinta> {
    const ALTO: i32 = 220;
    const ANCHO_MAXIMO: i32 = 6000;
    con_letra(letra, ALTO, |dc| unsafe {
        let letras: Vec<u16> = texto.encode_utf16().take(NOMBRE_MAXIMO).collect();
        let mut mide = SIZE::default();
        _ = GetTextExtentPoint32W(dc, &letras, &mut mide);
        // Estas letras se salen de su lugar por todos lados. Y el motor pide un tamaño mínimo.
        let (ancho, alto) = ((mide.cx + 2 * ALTO).clamp(800, ANCHO_MAXIMO), mide.cy + ALTO);
        let info = crate::lienzo::informar(ancho as usize, alto as usize);
        let mut puntos = std::ptr::null_mut();
        let mapa = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut puntos, None, 0).ok()?;
        let antes = SelectObject(dc, mapa.into());
        // Blanco sobre negro: lo que brilla es la tinta.
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0xFF_FFFF));
        _ = TextOutW(dc, ALTO, ALTO / 2, &letras);
        _ = GdiFlush();
        // SAFETY: el mapa mide eso, con cuatro bytes por punto.
        let p = std::slice::from_raw_parts(puntos.cast::<u8>(), (ancho * alto * 4) as usize);
        let cuanta = p.as_chunks::<4>().0.iter().map(|p| p[0].max(p[1]).max(p[2])).collect();
        SelectObject(dc, antes);
        _ = DeleteObject(mapa.into());
        Some(Tinta { ancho: ancho as usize, alto: alto as usize, cuanta })
    })
}

// --- La ventana ------------------------------------------------------------------------------------

fn tenir(d: &mut Dibujo, tinta: &Tinta, [r, g, b]: [u8; 3]) {
    if (d.ancho, d.alto) != (tinta.ancho, tinta.alto) {
        return;
    }
    for (p, &a) in d.pixeles.as_chunks_mut::<4>().0.iter_mut().zip(&tinta.cuanta) {
        for (v, c) in p.iter_mut().zip([b, g, r]) {
            *v = ((*v as u32 * (255 - a as u32) + c as u32 * a as u32) / 255) as u8;
        }
    }
}

fn poner_en_medio(d: &mut Dibujo, i: &Dibujo, margen: usize) {
    let (w, h) = (d.ancho.saturating_sub(2 * margen), d.alto.saturating_sub(2 * margen));
    let k = (w as f32 / i.ancho as f32).min(h as f32 / i.alto as f32);
    let (w, h) = ((i.ancho as f32 * k) as usize, (i.alto as f32 * k) as usize);
    if w == 0 || h == 0 {
        return;
    }
    let chica = i.a_medida(w, h);
    let (x, y) = ((d.ancho - w) / 2, (d.alto - h) / 2);
    for (n, fila) in chica.pixeles.chunks_exact(w * 4).enumerate() {
        let desde = ((y + n) * d.ancho + x) * 4;
        d.pixeles[desde..desde + w * 4].copy_from_slice(fila);
    }
}

fn entregar(dc: HDC, (x, y): (i32, i32), d: &Dibujo) {
    let info = crate::lienzo::informar(d.ancho, d.alto);
    let (w, h) = (d.ancho as u32, d.alto as u32);
    let puntos = d.pixeles.as_ptr().cast();
    unsafe { SetDIBitsToDevice(dc, x, y, w, h, 0, 0, 0, h, puntos, &info, DIB_RGB_COLORS) };
}

fn crear(pidi: HWND) -> windows::core::Result<HWND> {
    const SS_NOPREFIX: i32 = 0x80;
    let titulo = textos::mi_firma();
    let hwnd = marco::crear_ventana(w!("PidiMiFirma"), titulo, (ANCHO, ALTO), pidi, procedimiento)?;
    let (boton, rotulo) = (w!("BUTTON"), w!("STATIC"));
    for (id, clase, texto, estilo) in [
        (DIBUJAR, boton, textos::dibujarla(), BS_OWNERDRAW),
        (SUBIR, boton, textos::subirla(), BS_OWNERDRAW),
        (ESCRIBIR, boton, textos::escribirla(), BS_OWNERDRAW),
        (DESHACER, boton, textos::deshacer(), BS_OWNERDRAW),
        (BORRAR, boton, textos::borrar(), BS_OWNERDRAW),
        (ELEGIR, boton, textos::elegir_imagen(), BS_OWNERDRAW),
        (NOMBRE, w!("EDIT"), "", ES_AUTOHSCROLL),
        (LETRA, boton, textos::otra_letra(), BS_OWNERDRAW),
        (EN_AZUL, boton, textos::azul(), BS_OWNERDRAW),
        (EN_NEGRO, boton, textos::negro(), BS_OWNERDRAW),
        (ASI_QUEDA, rotulo, textos::asi_queda(), SS_NOPREFIX),
        (LUGAR, rotulo, textos::lugar(), SS_NOPREFIX),
        (ARRIBA, boton, textos::arriba(), BS_OWNERDRAW),
        (AL_LADO, boton, textos::al_lado(), BS_OWNERDRAW),
        (TAMANO, rotulo, textos::tamano(), SS_NOPREFIX),
        (MENOS, boton, "−", BS_OWNERDRAW),
        (MAS, boton, "+", BS_OWNERDRAW),
        (DICHO, rotulo, "", SS_NOPREFIX),
        (QUITAR, boton, textos::quitarla(), BS_OWNERDRAW),
        (CANCELAR, boton, textos::cancelar(), BS_OWNERDRAW),
        (GUARDAR, boton, textos::guardar(), BS_OWNERDRAW),
    ] {
        crear_control(hwnd, clase, texto, estilo, id)?;
    }
    unsafe {
        let largo = Some(WPARAM(NOMBRE_MAXIMO));
        SendMessageW(control(hwnd, NOMBRE), EM_SETLIMITTEXT, largo, None);
    }
    Ok(hwnd)
}

/// Dónde va cada control, a 96 ppp y contando desde debajo del encabezado.
fn lugares() -> Vec<(u16, RECT)> {
    [
        (DIBUJAR, 20, 16, 168, 34),
        (SUBIR, 196, 16, 168, 34),
        (ESCRIBIR, 372, 16, 168, 34),
        (DESHACER, 20, 230, 96, 29),
        (BORRAR, 122, 230, 82, 29),
        (ELEGIR, 20, 230, 150, 29),
        (NOMBRE, 30, 235, 216, 19),
        (LETRA, 264, 230, 96, 29),
        (EN_AZUL, 388, 230, 73, 29),
        (EN_NEGRO, 467, 230, 73, 29),
        (ASI_QUEDA, 20, 272, 300, 20),
        (LUGAR, 356, 294, 184, 20),
        (ARRIBA, 356, 316, 89, 29),
        (AL_LADO, 451, 316, 89, 29),
        (TAMANO, 356, 358, 184, 20),
        (MENOS, 356, 380, 89, 29),
        (MAS, 451, 380, 89, 29),
        (DICHO, 20, 418, 520, 38),
        (QUITAR, 20, 466, 130, 34),
        (CANCELAR, 324, 466, 104, 34),
        (GUARDAR, 436, 466, 104, 34),
    ]
    .map(|(id, x, y, w, h)| (id, RECT { left: x, top: y, right: x + w, bottom: y + h }))
    .to_vec()
}

fn acomodar(hwnd: HWND) {
    unsafe {
        let ppp = GetDpiForWindow(hwnd).max(96);
        let k = |v: i32| v * ppp as i32 / 96;
        let (mut v, mut c) = (RECT::default(), RECT::default());
        _ = GetWindowRect(hwnd, &mut v);
        _ = GetClientRect(hwnd, &mut c);
        let (w, h) = (v.right - v.left - c.right, v.bottom - v.top - c.bottom);
        let (w, h) = (w + k(ANCHO), h + k(ENCABEZADO + ALTO));
        _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        let antes = marco::hacer_letras(ppp);
        let comun = marco::letras()[0];
        for (id, r) in lugares() {
            let c = control(hwnd, id);
            SendMessageW(c, WM_SETFONT, Some(WPARAM(comun.0 as usize)), Some(LPARAM(1)));
            let (y, w, h) = (r.top + ENCABEZADO, r.right - r.left, r.bottom - r.top);
            _ = MoveWindow(c, k(r.left), k(y), k(w), k(h), true);
        }
        antes.into_iter().for_each(|f| _ = DeleteObject(f.into()));
    }
    con(|e| {
        e.rehacer_tinta();
        e.actualizar();
    });
}

/// Lo que terminó el hilo.
pub fn llego(h: Hecho) {
    con(|e| e.llego(h));
    let falta_guardar = con(|e| !e.trabajando && std::mem::take(&mut e.guardar));
    if falta_guardar == Some(true) {
        guardar_lo_que_hay();
    }
}

fn guardar_lo_que_hay() {
    let lista = con(|e| {
        // Lo que se ve todavía no es lo último que se hizo.
        e.guardar = e.trabajando;
        e.firma.clone().filter(|_| !e.trabajando)
    });
    if let Some(f) = lista.flatten() {
        guardar(Some(f));
    }
}

fn elegir(hwnd: HWND) {
    let filtro = textos::filtro_imagenes();
    if let Some(ruta) = abrir_archivo(hwnd, textos::subirla(), filtro) {
        con(|e| e.hacer(Some(ruta)));
    }
}

/// `None` la quita.
fn guardar(f: Option<FirmaPropia>) {
    let carpeta = mundo::carpeta_firma();
    let (r, mal) = match &f {
        Some(f) => (f.guardar(&carpeta), textos::no_se_guardo_firma()),
        None => (FirmaPropia::eliminar(&carpeta), textos::no_se_quito_firma()),
    };
    if r.is_err() {
        con(|e| {
            e.problema = mal.into();
            e.actualizar();
        });
        return;
    }
    disenos::poner_mia(f);
    cerrar();
    ventana::cambio_mi_firma();
}

/// Devuelve si el mensaje ya quedó atendido.
pub fn atajo(m: &MSG) -> bool {
    let Some(hwnd) = con(|e| e.hwnd) else { return false };
    let suya = m.hwnd == hwnd || unsafe { IsChild(hwnd, m.hwnd).as_bool() };
    if m.message != WM_KEYDOWN || !suya {
        return false;
    }
    let en_campo = m.hwnd == control(hwnd, NOMBRE);
    let tecla = |t: VIRTUAL_KEY| unsafe { GetKeyState(t.0 as i32) } < 0;
    match VIRTUAL_KEY(m.wParam.0 as u16) {
        VK_ESCAPE => cerrar(),
        VK_Z if tecla(VK_CONTROL) && !en_campo => _ = con(|e| e.apretar(DESHACER)),
        VK_A if tecla(VK_CONTROL) && en_campo => marco::elegir_todo(m.hwnd),
        VK_RETURN if m.hwnd != hwnd && !en_campo => unsafe {
            SendMessageW(m.hwnd, BM_CLICK, None, None);
        },
        VK_RETURN => unsafe {
            SendMessageW(control(hwnd, GUARDAR), BM_CLICK, None, None);
        },
        VK_TAB => unsafe {
            let atras = tecla(VK_SHIFT);
            let sirve = |c: &HWND| IsWindowEnabled(*c).as_bool() && IsWindowVisible(*c).as_bool();
            let paradas: Vec<HWND> =
                PARADAS.iter().map(|&id| control(hwnd, id)).filter(sirve).collect();
            let n = paradas.len();
            // Sin nada elegido todavía, empieza por el primero o por el último.
            let i = paradas.iter().position(|c| *c == m.hwnd);
            let i = i.unwrap_or(if atras { 0 } else { n - 1 });
            _ = SetFocus(Some(paradas[(i + if atras { n - 1 } else { 1 }) % n]));
        },
        _ => return false,
    }
    true
}

fn como_se_ve(id: u16) -> Boton {
    let elegido = con(|e| match id {
        DIBUJAR => e.como == Como::Dibujar,
        SUBIR => e.como == Como::Subir,
        ESCRIBIR => e.como == Como::Escribir,
        EN_AZUL => e.azul,
        EN_NEGRO => !e.azul,
        ARRIBA => e.ajustes.distribucion == Distribucion::Arriba,
        AL_LADO => e.ajustes.distribucion == Distribucion::Izquierda,
        _ => false,
    });
    match id {
        GUARDAR => Boton::Principal,
        _ if elegido == Some(true) => Boton::Elegido,
        _ => Boton::Comun,
    }
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let mut r = RECT::default();
            _ = GetClientRect(h, &mut r);
            crate::lienzo::Lienzo::nuevo(dc, r, |dc| _ = con(|e| e.pintar(dc, &r))).entregar(dc);
            _ = EndPaint(h, &p);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => {
            let d = unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) };
            marco::pintar_boton(d, como_se_ve(d.CtlID as u16));
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            let (dc, t) = (HDC(wp.0 as _), tema::actual());
            let id = unsafe { GetDlgCtrlID(HWND(lp.0 as _)) } as u16;
            let mal = id == DICHO && con(|e| !e.problema.is_empty()) == Some(true);
            unsafe {
                let color = if mal { Tono::Rojo.colores().icono } else { t.apagado };
                SetTextColor(dc, if id == NOMBRE { t.texto } else { color });
                SetBkColor(dc, t.barra);
            }
            return LRESULT(t.pincel_barra.0 as isize);
        }
        WM_SETCURSOR if wp.0 == h.0 as usize && lp.0 as u16 as u32 == HTCLIENT => {
            let mut p = POINT::default();
            unsafe {
                _ = GetCursorPos(&mut p);
                _ = ScreenToClient(h, &mut p);
                let lp = LPARAM((p.y << 16 | p.x & 0xFFFF) as isize);
                let dibuja = con(|e| e.como == Como::Dibujar && e.en_el_lienzo(lp).1);
                let cual = if dibuja == Some(true) { IDC_CROSS } else { IDC_ARROW };
                SetCursor(LoadCursorW(None, cual).ok());
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => _ = con(|e| e.apoyar(lp)),
        WM_MOUSEMOVE => _ = con(|e| e.mover(lp)),
        WM_LBUTTONUP => {
            con(Editor::levantar);
            unsafe { _ = ReleaseCapture() };
        }
        WM_CAPTURECHANGED => _ = con(Editor::levantar),
        WM_DPICHANGED => {
            acomodar(h);
            con(|e| e.hacer(None));
        }
        WM_COMMAND if wp.0 == (EN_CHANGE as usize) << 16 | NOMBRE as usize => {
            con(|e| {
                if e.como == Como::Escribir {
                    e.hacer(None);
                }
            });
        }
        WM_COMMAND if lp.0 != 0 && (wp.0 >> 16) as u32 == BN_CLICKED => match wp.0 as u16 {
            GUARDAR => guardar_lo_que_hay(),
            CANCELAR => cerrar(),
            QUITAR => guardar(None),
            ELEGIR => elegir(h),
            id => _ = con(|e| e.apretar(id)),
        },
        WM_CLOSE => cerrar(),
        _ => return marco::atender(h, msg, wp, lp),
    }
    LRESULT(0)
}
