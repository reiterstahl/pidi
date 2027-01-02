//! La barra de arriba. Son controles comunes de Windows, así que los lectores de pantalla y el
//! teclado los conocen; Pidi solo les pone los colores.
//!
//! El primer cuadro sale antes de crearlos, así que la ventana también sabe dibujarlos: mismo lugar y
//! mismo dibujo, para que al aparecer no cambie nada.

use crate::firmas::Firmante;
use crate::lienzo::Lienzo;
use crate::tema::{self, ACENTO, Tono};
use crate::textos;
use crate::{ayuda, firmador, panel_firma};
use pidi_nucleo::complemento::DISENOS_MAXIMOS;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Alto en píxeles a 96 ppp.
const ALTO: i32 = 44;
const ALTO_FRANJA: i32 = 36;
const ANCHO_MINIMO: i32 = 696;
/// Con el botón de firmar, que en una ventana angosta es solo su icono.
const MINIMO_CON_FIRMA: i32 = 716;
const DESDE_ENTERO: i32 = 780;

pub const ABRIR: u16 = 1;
pub const ANTERIOR: u16 = 2;
pub const CAMPO: u16 = 3;
pub const TOTAL: u16 = 4;
pub const SIGUIENTE: u16 = 5;
pub const ALEJAR: u16 = 6;
pub const ZOOM: u16 = 7;
pub const ACERCAR: u16 = 8;
pub const ANCHO: u16 = 9;
pub const PAGINA: u16 = 10;
pub const AVISO_TITULO: u16 = 11;
pub const AVISO_DETALLE: u16 = 12;
pub const FRANJA: u16 = 13;
pub const BUSCAR: u16 = 14;
pub const CLAVE: u16 = 15;
pub const ENTRAR: u16 = 16;
/// Lo que sigue va adentro del panel de búsqueda.
pub const PANEL: u16 = 17;
pub const BUSCADO: u16 = 18;
pub const CUENTA: u16 = 19;
pub const PREVIO: u16 = 20;
pub const PROXIMO: u16 = 21;
pub const DEJAR: u16 = 22;
/// Y lo que sigue, adentro de la franja para firmar.
pub const PANEL_FIRMA: u16 = 23;
pub const DICE: u16 = 24;
pub const CON_TELEFONO: u16 = 25;
pub const CON_TARJETA: u16 = 26;
pub const DISENO: u16 = 27;
pub const OPCIONES: u16 = 28;
pub const DESISTIR: u16 = 29;
pub const SEGUIR: u16 = 30;
/// A dónde lleva el enlace que está bajo el ratón.
pub const LLEVA_A: u16 = 31;
/// Empezar a firmar. Está en la barra si el complemento está instalado.
pub const FIRMAR: u16 = 32;
/// Los diseños de la firma, uno por botón, y el panel que los tiene.
pub const PANEL_DISENOS: u16 = 33;
pub const PRIMER_DISENO: u16 = 34;
pub const ULTIMO_DISENO: u16 = PRIMER_DISENO + DISENOS_MAXIMOS as u16 - 1;
/// Cargar la firma manuscrita, o cambiarla. Va en el mismo panel.
pub const CARGAR_FIRMA: u16 = ULTIMO_DISENO + 1;
/// Mostrar el índice. Está en la barra si el documento trae uno.
pub const MARCADORES: u16 = CARGAR_FIRMA + 1;
/// El panel del índice, su lista y la cruz.
pub const PANEL_INDICE: u16 = MARCADORES + 1;
pub const LISTA_INDICE: u16 = MARCADORES + 2;
pub const CERRAR_INDICE: u16 = MARCADORES + 3;
pub const GUARDAR: u16 = MARCADORES + 4;

/// Los controles de la barra, de izquierda a derecha.
const DE_LA_BARRA: [u16; 12] = [
    ABRIR, GUARDAR, BUSCAR, ANTERIOR, CAMPO, TOTAL, SIGUIENTE, ALEJAR, ZOOM, ACERCAR, ANCHO, PAGINA,
];
/// Los que dicen su nombre al lado del icono, mientras entren todos. Si no, queda solo el icono.
const CON_NOMBRE: [u16; 4] = [ABRIR, GUARDAR, BUSCAR, MARCADORES];
/// Un botón con solo el icono, el dibujo, y el aire antes, entre el icono y el nombre, y después.
const SOLO_ICONO: i32 = 36;
const ICONO: i32 = 18;
const AIRE: (i32, i32, i32) = (10, 7, 11);

// Estilos de STATIC: el paquete `windows` los tiene en un módulo enorme que no hace falta.
const SS_CENTER: i32 = 0x1;
const SS_NOPREFIX: i32 = 0x80;
pub const SS_OWNERDRAW: i32 = 0xD;

/// Lo que leen los lectores de pantalla y lo que se ve. `None` si no es un botón.
fn boton(id: u16) -> Option<(&'static str, &'static str)> {
    let t = textos::botones();
    Some(match id {
        ABRIR => t.abrir,
        GUARDAR => t.guardar,
        BUSCAR => t.buscar,
        ANTERIOR => (t.anterior, "‹"),
        SIGUIENTE => (t.siguiente, "›"),
        ALEJAR => (t.alejar, "−"),
        ACERCAR => (t.acercar, "+"),
        ANCHO => t.ancho,
        PAGINA => t.pagina,
        PREVIO => (t.resultado_anterior, "↑"),
        PROXIMO => (t.resultado_siguiente, "↓"),
        DEJAR => (t.cerrar_busqueda, "×"),
        MARCADORES => t.marcadores,
        CERRAR_INDICE => (t.cerrar_marcadores, "×"),
        ENTRAR => (textos::entrar(), textos::entrar()),
        FIRMAR => (textos::firmar(), textos::firmar()),
        _ => return None,
    })
}

pub fn nombre(id: u16) -> &'static str {
    boton(id).map_or("", |b| b.0)
}

/// Con qué tecla se hace lo mismo que con un botón de la barra, y `None` si es de otro lado. Las que
/// cambian con el idioma son las del menú.
pub fn atajo(id: u16) -> Option<&'static str> {
    let del_menu = |t: &'static str| t.split_once('\t').map_or("", |t| t.1);
    Some(match id {
        ABRIR => del_menu(textos::menu_abrir()),
        GUARDAR => del_menu(textos::menu_guardar()),
        BUSCAR => del_menu(textos::menu_buscar()),
        MARCADORES => del_menu(textos::menu_marcadores()),
        FIRMAR => del_menu(textos::menu_firmar()),
        ANTERIOR => "←",
        SIGUIENTE => "→",
        ALEJAR => "−",
        ACERCAR => "+",
        ANCHO => "2",
        PAGINA => "0",
        _ => return None,
    })
}

thread_local! {
    static ORIGINAL: Cell<WNDPROC> = const { Cell::new(None) };
    static ENCIMA: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static ESTADO: RefCell<Estado> = RefCell::default();
    static FIRMA: RefCell<Option<Firma>> = const { RefCell::new(None) };
    static LETRAS: Cell<Letras> = const { Cell::new(Letras::NINGUNA) };
    /// Cuánto miden los de `CON_NOMBRE` con esas letras, en píxeles a 96 ppp.
    static ANCHOS: Cell<[i32; 4]> = const { Cell::new([0; 4]) };
    /// Se está soltando el ratón sobre un botón.
    static CON_RATON: Cell<bool> = const { Cell::new(false) };
    static SE_FIRMA: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Si se ofrece firmar. Se mira una sola vez.
fn se_firma() -> bool {
    SE_FIRMA.get().unwrap_or_else(|| {
        let si = firmador::ofrecido().is_some();
        SE_FIRMA.set(Some(si));
        si
    })
}

/// Si lo que se está haciendo se pidió con el ratón, y no con el teclado.
pub fn con_raton() -> bool {
    CON_RATON.get()
}

/// Más angosta, los controles no entrarían.
pub fn ancho_minimo() -> i32 {
    if se_firma() { MINIMO_CON_FIRMA } else { ANCHO_MINIMO }
}

#[derive(Clone, Copy)]
pub struct Letras {
    ppp: u32,
    normal: HFONT,
    fuerte: HFONT,
    signo: HFONT,
    titulo: HFONT,
    firma: HFONT,
    detalle: HFONT,
    grande: HFONT,
    chica: HFONT,
    chica_fuerte: HFONT,
}

/// Con qué se escribe en los paneles.
#[derive(Clone, Copy)]
pub enum Letra {
    Normal,
    Fuerte,
    Grande,
    Chica,
    ChicaFuerte,
}

impl Letra {
    pub fn suya(self) -> HFONT {
        let l = LETRAS.get();
        match self {
            Self::Normal => l.normal,
            Self::Fuerte => l.fuerte,
            Self::Grande => l.grande,
            Self::Chica => l.chica,
            Self::ChicaFuerte => l.chica_fuerte,
        }
    }
}

impl Letras {
    const NINGUNA: Self = {
        let n = HFONT(std::ptr::null_mut());
        Self {
            ppp: 0,
            normal: n,
            fuerte: n,
            signo: n,
            titulo: n,
            firma: n,
            detalle: n,
            grande: n,
            chica: n,
            chica_fuerte: n,
        }
    };

    fn todas(&self) -> [HFONT; 9] {
        [
            self.normal,
            self.fuerte,
            self.signo,
            self.titulo,
            self.firma,
            self.detalle,
            self.grande,
            self.chica,
            self.chica_fuerte,
        ]
    }
}

/// Lo que muestra la barra.
#[derive(Clone, PartialEq, Default)]
pub struct Estado {
    /// Desde uno; cero si no hay documento.
    pub pagina: usize,
    pub paginas: usize,
    /// Si hay páginas después de las que se ven.
    pub hay_mas: bool,
    pub zoom: Option<u32>,
    pub elegido: u16,
    /// Ya se está firmando: el botón descansa.
    pub firmando: bool,
    /// Si trae un índice, y si se lo está viendo.
    pub indice: Option<bool>,
}

impl Estado {
    fn activo(&self, id: u16) -> bool {
        match id {
            ABRIR | ENTRAR | DEJAR | CERRAR_INDICE => true,
            FIRMAR => self.paginas > 0 && !self.firmando,
            ANTERIOR => self.pagina > 1,
            SIGUIENTE => self.hay_mas,
            _ => self.paginas > 0,
        }
    }

    /// Lo que se escribe; los botones siempre dicen lo mismo.
    fn texto(&self, id: u16) -> String {
        let hay = self.paginas > 0;
        match id {
            CAMPO if hay => self.pagina.to_string(),
            TOTAL if hay => textos::de_cuantas(self.paginas),
            ZOOM => self.zoom.map_or(String::new(), |z| format!("{z} %")),
            _ => boton(id).map_or("", |b| b.1).into(),
        }
    }
}

/// Los de la pantalla en la que está.
pub fn ppp() -> u32 {
    LETRAS.get().ppp.max(96)
}

pub fn a_medida(v: i32) -> i32 {
    v * ppp() as i32 / 96
}

/// Cómo se ve un control según lo que se esté haciendo con él.
#[derive(Clone, Copy, Default)]
pub struct Toque {
    pub encima: bool,
    pub apretado: bool,
    pub foco: bool,
}

impl Toque {
    /// Al dibujar la ventana entera, solo se sabe si tiene el ratón encima.
    pub fn suelto(c: HWND) -> Self {
        Self { encima: !c.is_invalid() && ENCIMA.get() == c, ..Self::default() }
    }

    pub fn de(d: &DRAWITEMSTRUCT) -> Self {
        let tiene = |e: ODS_FLAGS| d.itemState.0 & e.0 != 0;
        Self {
            encima: ENCIMA.get() == d.hwndItem,
            apretado: tiene(ODS_SELECTED),
            foco: tiene(ODS_FOCUS) && !tiene(ODS_NOFOCUSRECT),
        }
    }
}

pub struct Barra {
    padre: HWND,
}

pub fn alto(ppp: u32) -> i32 {
    ALTO * ppp as i32 / 96
}

/// La franja de la firma, que va debajo de la barra cuando el documento trae una.
pub fn alto_franja(ppp: u32) -> i32 {
    ALTO_FRANJA * ppp as i32 / 96
}

/// Lo que dice la franja: lo principal y un detalle.
#[derive(Clone)]
pub struct Firma {
    pub tono: Tono,
    pub texto: String,
    pub detalle: String,
    pub firmantes: Rc<[Firmante]>,
    /// Con los certificados de Costa Rica instalados se podría saber más.
    pub faltan: bool,
}

/// Lo que se elige en el menú de la franja.
pub enum DeLaFranja {
    Firmante(usize),
    InstalarCertificados,
}

impl Firma {
    /// Tiene una, y todavía no se sabe más.
    pub fn comprobando() -> Self {
        let texto = textos::comprobando().into();
        let (detalle, firmantes) = (String::new(), Rc::default());
        Self { tono: Tono::Neutro, texto, detalle, firmantes, faltan: false }
    }
}

/// Cambia lo que dice la franja. Se ve en el próximo cuadro.
pub fn decir_firma(firma: Option<Firma>) {
    FIRMA.set(firma);
}

/// Crea el control de la franja, o lo quita. Es un botón de Windows con su texto, aunque Pidi lo
/// dibuje: los lectores de pantalla lo leen. Apretarlo muestra el certificado.
pub fn poner_franja(padre: HWND, ancho: i32, ppp: u32) {
    let c = control(padre, FRANJA);
    let Some((texto, hay_certificado)) = FIRMA.with_borrow(|f| {
        let f = f.as_ref()?;
        let texto = match f.detalle.as_str() {
            "" => f.texto.clone(),
            d => format!("{}. {d}", f.texto),
        };
        Some((texto, !f.firmantes.is_empty()))
    }) else {
        if !c.is_invalid() {
            devolver_foco(padre, c);
            unsafe { _ = DestroyWindow(c) };
        }
        return;
    };
    let nueva = c.is_invalid();
    let c = if nueva { crear_boton(padre, &texto, FRANJA) } else { c };
    if !hay_certificado {
        devolver_foco(padre, c);
    }
    unsafe {
        if !nueva {
            _ = SetWindowTextW(c, &HSTRING::from(texto));
        }
        _ = EnableWindow(c, hay_certificado);
    }
    colocar_franja(padre, ancho, ppp);
    if nueva {
        mostrar_encima(c);
    }
}

/// Un control apagado con el foco se tragaría el teclado.
pub fn devolver_foco(padre: HWND, c: HWND) {
    unsafe {
        if GetFocus() == c {
            _ = SetFocus(Some(padre));
        }
    }
}

/// Pregunta de quién se quiere ver el certificado, si firmaron varios, y si faltan los de Costa Rica
/// ofrece la página que los tiene. Con una sola cosa para elegir, no pregunta.
pub fn elegir_en_la_franja(padre: HWND, f: &Firma) -> Option<DeLaFranja> {
    const INSTALAR: usize = 1;
    const PRIMERO: usize = 2;
    if f.firmantes.len() < 2 && !f.faltan {
        return (f.firmantes.len() == 1).then_some(DeLaFranja::Firmante(0));
    }
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        if f.faltan {
            let texto = HSTRING::from(textos::instalar_certificados());
            _ = AppendMenuW(menu, MF_STRING, INSTALAR, &texto);
            _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        for (i, f) in f.firmantes.iter().enumerate() {
            // Un solo `&` subrayaría la letra que sigue.
            let texto = HSTRING::from(textos::certificado_de(&f.quien).replace('&', "&&"));
            _ = AppendMenuW(menu, MF_STRING, PRIMERO + i, &texto);
        }
        let (mut r, mut p) = (RECT::default(), POINT::default());
        _ = GetWindowRect(control(padre, FRANJA), &mut r);
        _ = GetCursorPos(&mut p);
        // Con el teclado, el ratón puede estar en cualquier lado.
        let x = if PtInRect(&r, p).as_bool() { p.x } else { (r.left + r.right) / 2 };
        let elegido = TrackPopupMenu(menu, TPM_RETURNCMD, x, r.bottom, None, padre, None);
        _ = DestroyMenu(menu);
        match elegido.0 as usize {
            0 => None,
            INSTALAR => Some(DeLaFranja::InstalarCertificados),
            n => Some(DeLaFranja::Firmante(n - PRIMERO)),
        }
    }
}

fn lugar_franja(ancho: i32, ppp: u32) -> RECT {
    RECT { left: 0, top: alto(ppp), right: ancho.max(1), bottom: alto(ppp) + alto_franja(ppp) }
}

pub fn colocar_franja(padre: HWND, ancho: i32, ppp: u32) {
    colocar_en(control(padre, FRANJA), &lugar_franja(ancho, ppp));
}

/// Mueve un control sin tocar la pantalla: lo que había debajo lo pinta la ventana.
pub fn colocar_en(c: HWND, r: &RECT) {
    if !c.is_invalid() {
        let modo = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS | SWP_NOREDRAW;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            _ = SetWindowPos(c, None, r.left, r.top, w, h, modo);
            _ = InvalidateRect(Some(c), None, false);
        }
    }
}

/// Dice en la esquina de abajo a dónde lleva un enlace, como en un navegador. `alto` es el de la ventana.
pub fn decir_destino(padre: HWND, destino: Option<&str>, (ancho, alto): (i32, i32), ppp: u32) {
    let c = control(padre, LLEVA_A);
    let Some(destino) = destino else {
        if !c.is_invalid() {
            unsafe { _ = DestroyWindow(c) };
        }
        return;
    };
    if !c.is_invalid() && escrito(c) == destino {
        return;
    }
    if !c.is_invalid() {
        // Uno más corto dejaría a la vista un resto del anterior.
        unsafe { _ = DestroyWindow(c) };
    }
    let c = crear(padre, w!("STATIC"), destino, SS_OWNERDRAW, LLEVA_A);
    let k = |v: i32| v * ppp as i32 / 96;
    let mut r = RECT::default();
    unsafe {
        let dc = GetDC(Some(padre));
        let modo = DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX;
        texto(dc, destino, LETRAS.get().normal, tema::actual().texto, &mut r, modo);
        ReleaseDC(Some(padre), dc);
    }
    let w = (r.right + k(20)).min(ancho * 3 / 4);
    colocar_en(c, &RECT { left: 0, top: alto - k(28), right: w, bottom: alto });
    unsafe { _ = ShowWindow(c, SW_SHOWNA) };
}

/// Lo muestra sin borrar lo que hay: en ese lugar la ventana ya dibujó lo mismo.
pub fn mostrar_encima(c: HWND) {
    let modo = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    unsafe {
        _ = SetWindowPos(c, None, 0, 0, 0, 0, modo | SWP_SHOWWINDOW | SWP_NOREDRAW);
        _ = InvalidateRect(Some(c), None, false);
    }
}

/// Un icono, el texto en negrita y el detalle más suave, centrados. Si no caben, se corta el detalle.
fn pintar_franja(dc: HDC, r: RECT, toque: Toque) {
    let Some(f) = FIRMA.with_borrow(Clone::clone) else { return };
    let (t, l) = (f.tono.colores(), LETRAS.get());
    let k = |v: i32| v * l.ppp as i32 / 96;
    let (icono, aire, margen) = (k(17), k(9), k(18));
    let mut partes = [(&f.texto, l.firma, t.texto), (&f.detalle, l.detalle, t.detalle)]
        .map(|(t, l, c)| (t.encode_utf16().collect::<Vec<u16>>(), l, c));
    unsafe {
        SetDCBrushColor(dc, t.fondo);
        FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
        let antes = SelectObject(dc, l.firma.into());
        let anchos = [0, 1].map(|i| {
            let mut m = SIZE::default();
            SelectObject(dc, partes[i].1.into());
            _ = GetTextExtentPoint32W(dc, &partes[i].0, &mut m);
            if m.cx > 0 { m.cx + aire } else { 0 }
        });
        let total = icono + anchos[0] + anchos[1];
        let mut x = r.left + ((r.right - r.left - total) / 2).max(margen);
        pintar_icono(dc, x, (r.top + r.bottom - icono) / 2, icono, f.tono, &t);
        x += icono;
        SetBkMode(dc, TRANSPARENT);
        for ((texto, letra, color), ancho) in partes.iter_mut().zip(anchos) {
            let fin = (x + ancho).min(r.right - margen);
            let mut caja = RECT { left: x + aire, right: fin, ..r };
            if caja.right - caja.left > aire {
                SelectObject(dc, (*letra).into());
                SetTextColor(dc, *color);
                let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
                DrawTextW(dc, texto, &mut caja, modo);
            }
            x += ancho;
        }
        SelectObject(dc, antes);
        // Con el ratón o el teclado encima, se nota que se puede apretar.
        if toque.encima || toque.foco {
            SetDCBrushColor(dc, t.icono);
            let alto = k(2).max(1);
            FillRect(dc, &RECT { top: r.bottom - alto, ..r }, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
    }
}

fn pintar_icono(dc: HDC, x: i32, y: i32, lado: i32, tono: Tono, t: &tema::Franja) {
    trazar(dc, (x, y, lado), 17, t.icono, t.fondo, |m, p| unsafe {
        let (a, b) = (p(18, 18), p(162, 162));
        match tono {
            Tono::Verde => {
                _ = Ellipse(m, a.x, a.y, b.x, b.y);
                _ = Polyline(m, &[p(59, 93), p(80, 114), p(121, 69)]);
            }
            Tono::Rojo => {
                _ = Ellipse(m, a.x, a.y, b.x, b.y);
                _ = Polyline(m, &[p(64, 64), p(116, 116)]);
                _ = Polyline(m, &[p(116, 64), p(64, 116)]);
            }
            Tono::Ambar => {
                _ = Polyline(m, &[p(90, 23), p(160, 150), p(20, 150), p(90, 23)]);
                _ = Polyline(m, &[p(90, 70), p(90, 103)]);
                _ = Polyline(m, &[p(90, 126), p(90, 128)]);
            }
            Tono::Neutro => {
                let (desde, hasta) = (p(18, 90), p(90, 18));
                _ = Arc(m, a.x, a.y, b.x, b.y, desde.x, desde.y, hasta.x, hasta.y);
            }
        }
    });
}

/// Una lapicera.
pub fn pintar_firma(dc: HDC, x: i32, y: i32, lado: i32, color: COLORREF, fondo: COLORREF) {
    trazar(dc, (x, y, lado), 15, color, fondo, |m, p| unsafe {
        let punta = [(27, 153), (36, 117), (120, 33), (133, 28), (147, 33), (152, 47), (147, 60)];
        let vuelta = [(63, 144), (27, 153)];
        let todos: Vec<POINT> = punta.into_iter().chain(vuelta).map(|(x, y)| p(x, y)).collect();
        _ = Polyline(m, &todos);
        _ = Polyline(m, &[p(108, 45), p(135, 72)]);
    });
}

type Trazos = fn(HDC, &dyn Fn(i32, i32) -> POINT);

/// El icono de un botón, para `trazar`. `None` si lleva un signo o un texto.
fn trazos(id: u16) -> Option<Trazos> {
    fn linea(m: HDC, p: &dyn Fn(i32, i32) -> POINT, puntos: &[(i32, i32)]) {
        let puntos: Vec<POINT> = puntos.iter().map(|&(x, y)| p(x, y)).collect();
        unsafe { _ = Polyline(m, &puntos) };
    }
    Some(match id {
        // Una carpeta.
        ABRIR => |m, p| {
            let borde = [(23, 140), (23, 41), (68, 41), (86, 63), (158, 63), (158, 140), (23, 140)];
            linea(m, p, &borde);
        },
        // Un disquete.
        GUARDAR => |m, p| {
            linea(m, p, &[(27, 27), (126, 27), (153, 54), (153, 153), (27, 153), (27, 27)]);
            linea(m, p, &[(59, 27), (59, 68), (113, 68), (113, 27)]);
            linea(m, p, &[(54, 153), (54, 99), (126, 99), (126, 153)]);
        },
        // Una lupa.
        BUSCAR => |m, p| {
            let (a, b) = (p(29, 29), p(128, 128));
            unsafe { _ = Ellipse(m, a.x, a.y, b.x, b.y) };
            linea(m, p, &[(114, 114), (156, 156)]);
        },
        // La cinta de un libro.
        MARCADORES => |m, p| {
            linea(m, p, &[(50, 25), (131, 25), (131, 155), (90, 122), (50, 155), (50, 25)]);
        },
        // De borde a borde.
        ANCHO => |m, p| {
            linea(m, p, &[(23, 36), (23, 144)]);
            linea(m, p, &[(158, 36), (158, 144)]);
            linea(m, p, &[(50, 90), (131, 90)]);
            linea(m, p, &[(72, 66), (48, 90), (72, 114)]);
            linea(m, p, &[(109, 66), (133, 90), (109, 114)]);
        },
        // Una hoja.
        PAGINA => |m, p| {
            linea(m, p, &[(45, 25), (108, 25), (137, 54), (137, 155), (45, 155), (45, 25)]);
            linea(m, p, &[(108, 25), (108, 54), (137, 54)]);
        },
        _ => return None,
    })
}

/// GDI no suaviza las líneas: se dibuja cuatro veces más grande y se reduce. `lugar` es la esquina y el
/// lado. Las medidas de adentro, también la de la línea, están en décimas sobre un cuadro de 18.
pub fn trazar(
    dc: HDC,
    (x, y, lado): (i32, i32, i32),
    linea: i32,
    color: COLORREF,
    fondo: COLORREF,
    dibujar: impl FnOnce(HDC, &dyn Fn(i32, i32) -> POINT),
) {
    let n = lado * 4;
    let p = |x: i32, y: i32| POINT { x: x * n / 180, y: y * n / 180 };
    unsafe {
        let m = CreateCompatibleDC(Some(dc));
        let mapa = CreateCompatibleBitmap(dc, n, n);
        let pluma = CreatePen(PS_SOLID, linea * n / 180, color);
        let antes = (SelectObject(m, mapa.into()), SelectObject(m, pluma.into()));
        SelectObject(m, GetStockObject(NULL_BRUSH));
        SetDCBrushColor(m, fondo);
        let todo = RECT { left: 0, top: 0, right: n, bottom: n };
        FillRect(m, &todo, HBRUSH(GetStockObject(DC_BRUSH).0));
        dibujar(m, &p);
        SetStretchBltMode(dc, HALFTONE);
        _ = SetBrushOrgEx(dc, 0, 0, None);
        _ = StretchBlt(dc, x, y, lado, lado, Some(m), 0, 0, n, n, SRCCOPY);
        SelectObject(m, antes.0);
        SelectObject(m, antes.1);
        _ = DeleteObject(pluma.into());
        _ = DeleteObject(mapa.into());
        _ = DeleteDC(m);
    }
}

pub fn control(padre: HWND, id: u16) -> HWND {
    let padre = match id {
        BUSCADO..=DEJAR => control(padre, PANEL),
        DICE..=SEGUIR => control(padre, PANEL_FIRMA),
        PRIMER_DISENO..=CARGAR_FIRMA => control(padre, PANEL_DISENOS),
        LISTA_INDICE | CERRAR_INDICE => control(padre, PANEL_INDICE),
        _ => padre,
    };
    if padre.is_invalid() {
        return padre;
    }
    unsafe { GetDlgItem(Some(padre), id as i32).unwrap_or_default() }
}

fn letra(ppp: u32, puntos: i32, peso: i32) -> HFONT {
    letra_de(puntos * ppp as i32 / 72, peso)
}

fn letra_de(pixeles: i32, peso: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -pixeles,
            0,
            0,
            0,
            peso,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

/// Las letras para esa pantalla. Si es otra, los controles pasan a usarlas.
pub fn letras(padre: HWND, ppp: u32) -> Letras {
    let antes = LETRAS.get();
    if antes.ppp == ppp {
        return antes;
    }
    let l = Letras {
        ppp,
        normal: letra(ppp, 10, 400),
        fuerte: letra(ppp, 10, 600),
        signo: letra(ppp, 15, 400),
        titulo: letra(ppp, 18, 600),
        firma: letra_de(14 * ppp as i32 / 96, 600),
        detalle: letra_de(14 * ppp as i32 / 96, 400),
        grande: letra_de(16 * ppp as i32 / 96, 600),
        chica: letra_de(13 * ppp as i32 / 96, 400),
        chica_fuerte: letra_de(13 * ppp as i32 / 96, 600),
    };
    LETRAS.set(l);
    ANCHOS.set(medir_botones(ppp));
    for id in ABRIR..=GUARDAR {
        poner_letra(control(padre, id), id);
    }
    for f in antes.todas() {
        unsafe { _ = DeleteObject(f.into()) };
    }
    l
}

/// «Marcadores» va en negrita con el panel abierto, y no cambia de tamaño: se deja lugar para eso. Medirla
/// daría lo justo, pero cargar otra letra al abrir demora 3 ms la primera página.
fn medir_botones(ppp: u32) -> [i32; 4] {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let anchos = CON_NOMBRE.map(|id| {
            let negrita = if id == MARCADORES { 117 } else { 100 };
            let nombre = medir(dc, boton(id).map_or("", |b| b.1), Letra::Normal) * negrita / 100;
            (nombre * 96 + ppp as i32 - 1) / ppp as i32 + AIRE.0 + ICONO + AIRE.1 + AIRE.2
        });
        _ = DeleteDC(dc);
        anchos
    }
}

fn poner_letra(c: HWND, id: u16) {
    let l = LETRAS.get();
    let f = if id == AVISO_TITULO { l.titulo } else { l.normal };
    if !c.is_invalid() {
        unsafe { SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(0))) };
    }
}

/// Nace oculto: se muestra cuando ya está en su lugar.
pub fn crear(padre: HWND, clase: PCWSTR, texto: &str, estilo: i32, id: u16) -> HWND {
    let c = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            clase,
            &HSTRING::from(texto),
            WS_CHILD | WINDOW_STYLE(estilo as u32),
            0,
            0,
            0,
            0,
            Some(padre),
            Some(HMENU(id as usize as _)),
            GetModuleHandleW(None).ok().map(Into::into),
            None,
        )
        .unwrap_or_default()
    };
    poner_letra(c, id);
    c
}

pub fn crear_boton(padre: HWND, nombre: &str, id: u16) -> HWND {
    let b = crear(padre, w!("BUTTON"), nombre, BS_OWNERDRAW, id);
    unsafe {
        let p = SetWindowLongPtrW(b, GWLP_WNDPROC, procedimiento_boton as *const () as isize);
        // SAFETY: es el procedimiento que la clase BUTTON tenía puesto.
        ORIGINAL.set(std::mem::transmute::<isize, WNDPROC>(p));
    }
    b
}

/// Dónde va cada control a lo ancho de la ventana.
fn lugares(ancho: i32, ppp: u32, con_indice: bool) -> Vec<(u16, RECT)> {
    let k = |v: i32| v * ppp as i32 / 96;
    let total = ancho * 96 / ppp as i32;
    // El de firmar va en la punta, y corre a los demás.
    let firmar = se_firma().then_some(if total < DESDE_ENTERO { 36 } else { 100 });
    let derecha = total - 8 - firmar.map_or(0, |w| w + 10);
    let hasta = derecha - 204 - 222;
    // Con sus nombres si entran todos, para que no quede uno sí y otro no.
    let de_la_izquierda = |anchos: [i32; 4]| {
        let mut x = 8;
        let puestos: Vec<_> = CON_NOMBRE
            .into_iter()
            .zip(anchos)
            .filter(|b| b.0 != MARCADORES || con_indice)
            .map(|(id, w)| {
                x += w + 2;
                (id, x - w - 2, w)
            })
            .collect();
        (puestos, x + 6)
    };
    let (mut puestos, mut izquierda) = de_la_izquierda(ANCHOS.get());
    if izquierda > hasta {
        (puestos, izquierda) = de_la_izquierda([SOLO_ICONO; 4]);
    }
    // La navegación va al centro, pero sin tocar los grupos de los lados.
    let medio = (total / 2 - 106).clamp(izquierda, hasta.max(izquierda));
    [
        (ANTERIOR, medio, 32),
        (CAMPO, medio + 40, 44),
        (TOTAL, medio + 90, 84),
        (SIGUIENTE, medio + 180, 32),
        (ALEJAR, derecha - 204, 32),
        (ZOOM, derecha - 172, 54),
        (ACERCAR, derecha - 118, 32),
        (ANCHO, derecha - 74, SOLO_ICONO),
        (PAGINA, derecha - 36, SOLO_ICONO),
    ]
    .into_iter()
    .chain(puestos)
    .chain(firmar.map(|w| (FIRMAR, derecha + 10, w)))
    .map(|(id, x, w)| {
        // El campo de una línea escribe pegado arriba: se le da justo el alto de la letra.
        let h = k(if id == CAMPO { 18 } else { 30 });
        let (x, y) = (k(x), (k(ALTO) - h) / 2);
        (id, RECT { left: x, top: y, right: x + k(w), bottom: y + h })
    })
    .collect()
}

/// Los que tiene: el de firmar, solo si se puede, y el del índice, solo si hay.
fn de_la_barra(con_indice: bool) -> impl Iterator<Item = u16> {
    let otros = [con_indice.then_some(MARCADORES), se_firma().then_some(FIRMAR)];
    DE_LA_BARRA.into_iter().chain(otros.into_iter().flatten())
}

impl Barra {
    pub fn nueva(padre: HWND, ancho: i32, ppp: u32, estado: Estado) -> Self {
        letras(padre, ppp);
        let con_indice = estado.indice.is_some();
        for id in de_la_barra(con_indice) {
            if let Some((nombre, _)) = boton(id) {
                crear_boton(padre, nombre, id);
            }
        }
        let campo = crear(padre, w!("EDIT"), "", ES_CENTER | ES_NUMBER, CAMPO);
        unsafe { SendMessageW(campo, EM_SETLIMITTEXT, Some(WPARAM(7)), None) };
        crear(padre, w!("STATIC"), "", SS_OWNERDRAW, TOTAL);
        crear(padre, w!("STATIC"), "", SS_OWNERDRAW, ZOOM);
        ESTADO.set(estado);
        let b = Self { padre };
        b.colocar(ancho, ppp);
        b.escribir();
        for id in de_la_barra(con_indice) {
            mostrar_encima(control(padre, id));
        }
        b
    }

    pub fn colocar(&self, ancho: i32, ppp: u32) {
        letras(self.padre, ppp);
        let con_indice = ESTADO.with_borrow(|e| e.indice.is_some());
        for (id, r) in lugares(ancho, ppp, con_indice) {
            colocar_en(control(self.padre, id), &r);
        }
    }

    pub fn mostrar(&mut self, e: Estado) {
        if ESTADO.with_borrow(|antes| *antes != e) {
            let con_indice = e.indice.is_some();
            let antes = ESTADO.replace(e);
            if antes.indice.is_some() != con_indice {
                self.poner(MARCADORES, con_indice);
            }
            self.escribir();
        }
    }

    /// Pone el botón de firmar o lo quita, si cambió lo que la persona quiere.
    pub fn revisar_firmar(&self) {
        let antes = se_firma();
        SE_FIRMA.set(None);
        if se_firma() != antes {
            self.poner(FIRMAR, !antes);
            self.escribir();
        }
    }

    /// Agrega un botón, o lo quita, y corre a los demás.
    fn poner(&self, id: u16, si: bool) {
        if si {
            crear_boton(self.padre, nombre(id), id);
        } else {
            let c = control(self.padre, id);
            devolver_foco(self.padre, c);
            unsafe { _ = DestroyWindow(c) };
        }
        let mut r = RECT::default();
        unsafe { _ = GetClientRect(self.padre, &mut r) };
        self.colocar(r.right, ppp());
        if si {
            mostrar_encima(control(self.padre, id));
        }
        r.bottom = alto(ppp());
        unsafe { _ = InvalidateRect(Some(self.padre), Some(&r), false) };
    }

    /// Vuelve a poner el número de la página que se ve.
    pub fn escribir(&self) {
        let e = ESTADO.with_borrow(Clone::clone);
        for id in [CAMPO, TOTAL, ZOOM] {
            unsafe {
                _ = SetWindowTextW(control(self.padre, id), &HSTRING::from(e.texto(id)));
            }
        }
        for id in de_la_barra(e.indice.is_some()) {
            let c = control(self.padre, id);
            if !matches!(id, TOTAL | ZOOM) {
                if !e.activo(id) {
                    devolver_foco(self.padre, c);
                }
                unsafe { _ = EnableWindow(c, e.activo(id)) };
            }
            unsafe { _ = InvalidateRect(Some(c), None, false) };
        }
    }
}

pub fn campo(padre: HWND) -> HWND {
    control(padre, CAMPO)
}

/// Lo que hay escrito en un control.
pub fn escrito(c: HWND) -> String {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(c) } as usize + 1];
    let n = unsafe { GetWindowTextW(c, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Lleva el teclado a un campo, con lo que tenga ya elegido para escribir encima.
pub fn escribir_en(c: HWND) {
    unsafe {
        _ = SetFocus(Some(c));
        SendMessageW(c, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
    }
}

/// El número escrito en el campo.
pub fn numero(padre: HWND) -> Option<usize> {
    escrito(campo(padre)).trim().parse().ok()
}

/// Pasa el foco al control siguiente, o de vuelta a la página.
pub fn tabular(padre: HWND, atras: bool) {
    const ORDEN: [u16; 26] = [
        ABRIR,
        GUARDAR,
        BUSCAR,
        MARCADORES,
        ANTERIOR,
        CAMPO,
        SIGUIENTE,
        ALEJAR,
        ACERCAR,
        ANCHO,
        PAGINA,
        FIRMAR,
        FRANJA,
        LISTA_INDICE,
        CERRAR_INDICE,
        CLAVE,
        ENTRAR,
        BUSCADO,
        PREVIO,
        PROXIMO,
        DEJAR,
        CON_TELEFONO,
        CON_TARJETA,
        DISENO,
        // Con los diseños a la vista, siguen al botón que los abre.
        PRIMER_DISENO,
        OPCIONES,
    ];
    let orden = ORDEN.into_iter().flat_map(|id| match id {
        PRIMER_DISENO => PRIMER_DISENO..=CARGAR_FIRMA,
        // Los dos últimos.
        OPCIONES => OPCIONES..=SEGUIR,
        _ => id..=id,
    });
    unsafe {
        let foco = GetFocus();
        let paradas: Vec<HWND> = std::iter::once(padre)
            .chain(orden.map(|id| control(padre, id)))
            .filter(|&c| !c.is_invalid() && IsWindowEnabled(c).as_bool())
            .collect();
        let i = paradas.iter().position(|&c| c == foco).unwrap_or(0);
        let n = paradas.len();
        let destino = paradas[(i + if atras { n - 1 } else { 1 }) % n];
        if [CAMPO, CLAVE, BUSCADO].map(|id| control(padre, id)).contains(&destino) {
            return escribir_en(destino);
        }
        _ = SetFocus(Some(destino));
        if destino != padre {
            // Desde acá se usa el teclado: que se vea dónde está el foco.
            let mostrar = UIS_CLEAR as usize | (UISF_HIDEFOCUS as usize) << 16;
            SendMessageW(destino, WM_UPDATEUISTATE, Some(WPARAM(mostrar)), None);
        }
    }
}

/// Dibuja la barra entera y la franja, estén o no sus controles.
pub fn pintar(dc: HDC, padre: HWND, ancho: i32, ppp: u32, e: &Estado) {
    letras(padre, ppp);
    let t = tema::actual();
    let k = |v: i32| v * ppp as i32 / 96;
    let toque = |id| Toque::suelto(control(padre, id));
    let r = RECT { left: 0, top: 0, right: ancho, bottom: alto(ppp) };
    let barra = Lienzo::nuevo(dc, r, |dc| {
        unsafe { FillRect(dc, &r, t.pincel_barra) };
        for (id, r) in lugares(ancho, ppp, e.indice.is_some()) {
            if id == CAMPO {
                redondo(dc, marco(&r, ppp), k(6), t.barra, t.borde);
            }
            if id == ANCHO {
                // Separa el zoom de las dos maneras de acomodar la página.
                let x = r.left - k(6);
                unsafe {
                    SetDCBrushColor(dc, t.elegido);
                    let raya = RECT { left: x, right: x + k(1), top: k(12), bottom: k(ALTO - 12) };
                    FillRect(dc, &raya, HBRUSH(GetStockObject(DC_BRUSH).0));
                }
            }
            pintar_pieza(dc, r, id, e, toque(id));
        }
    });
    barra.entregar(dc);
    if FIRMA.with_borrow(Option::is_some) {
        let r = lugar_franja(ancho, ppp);
        Lienzo::nuevo(dc, r, |dc| pintar_franja(dc, r, toque(FRANJA))).entregar(dc);
    }
    panel_firma::pintar(dc, padre, ancho, ppp);
}

/// El borde de un campo para escribir, alrededor de su control.
pub fn marco(r: &RECT, ppp: u32) -> RECT {
    let (x, y) = (4 * ppp as i32 / 96, 5 * ppp as i32 / 96);
    RECT { left: r.left - x, top: r.top - y, right: r.right + x, bottom: r.bottom + y }
}

/// Dibuja la barra en ningún lado. La primera vez, Windows tarda en cargar las letras.
pub fn ensayar(dc: HDC, padre: HWND, ancho: i32, ppp: u32) {
    let r = RECT { left: 0, top: 0, right: ancho, bottom: alto(ppp) };
    let e = Estado {
        pagina: 1,
        paginas: 2,
        hay_mas: true,
        zoom: Some(100),
        elegido: PAGINA,
        firmando: false,
        indice: None,
    };
    Lienzo::nuevo(dc, r, |dc| pintar(dc, padre, ancho, ppp, &e));
}

pub fn redondo(dc: HDC, r: RECT, radio: i32, relleno: COLORREF, borde: COLORREF) {
    unsafe {
        let (pincel, pluma) = (CreateSolidBrush(relleno), CreatePen(PS_SOLID, 1, borde));
        let antes = (SelectObject(dc, pincel.into()), SelectObject(dc, pluma.into()));
        _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radio, radio);
        SelectObject(dc, antes.0);
        SelectObject(dc, antes.1);
        _ = DeleteObject(pincel.into());
        _ = DeleteObject(pluma.into());
    }
}

/// Dibuja lo que Windows deja en manos de Pidi: los botones, los textos y la franja.
pub fn pintar_control(d: &DRAWITEMSTRUCT) {
    let toque = Toque::de(d);
    let (id, r) = (d.CtlID as u16, d.rcItem);
    let l = Lienzo::nuevo(d.hDC, r, |dc| match id {
        FRANJA => pintar_franja(dc, r, toque),
        CUENTA => unsafe {
            FillRect(dc, &r, tema::actual().pincel_barra);
            let mut r = r;
            let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
            texto(
                dc,
                &escrito(d.hwndItem),
                LETRAS.get().normal,
                tema::actual().apagado,
                &mut r,
                modo,
            );
        },
        LLEVA_A => unsafe {
            let (t, k) = (tema::actual(), |v: i32| v * LETRAS.get().ppp as i32 / 96);
            SetDCBrushColor(dc, t.borde);
            FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
            // Los otros dos lados son los de la ventana.
            FillRect(dc, &RECT { top: r.top + 1, right: r.right - 1, ..r }, t.pincel_barra);
            let mut r = RECT { left: r.left + k(10), right: r.right - k(8), ..r };
            let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
            texto(dc, &escrito(d.hwndItem), LETRAS.get().normal, t.texto, &mut r, modo);
        },
        _ => {
            let t = tema::actual();
            let fondo = if id == ENTRAR { t.pincel_fondo } else { t.pincel_barra };
            unsafe { FillRect(dc, &r, fondo) };
            ESTADO.with_borrow(|e| pintar_pieza(dc, r, id, e, toque));
        }
    });
    l.entregar(d.hDC);
}

/// Un botón de un panel, aunque todavía no esté.
pub fn pintar_suelto(dc: HDC, r: RECT, id: u16) {
    ESTADO.with_borrow(|e| pintar_pieza(dc, r, id, e, Toque::default()));
}

/// Un control de la barra, sobre un fondo ya pintado.
fn pintar_pieza(dc: HDC, mut r: RECT, id: u16, e: &Estado, toque: Toque) {
    let (t, l) = (tema::actual(), LETRAS.get());
    let dice = e.texto(id);
    let mut color = t.texto;
    let mut modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    let mut fuente = l.normal;
    match id {
        CAMPO => modo = DT_CENTER | DT_SINGLELINE | DT_NOPREFIX,
        TOTAL | ZOOM => color = t.apagado,
        FIRMAR => return pintar_firmar(dc, r, &dice, e.activo(id), toque),
        _ => {
            let elegido = e.elegido == id || id == MARCADORES && e.indice == Some(true);
            let activo = e.activo(id);
            let relleno = if toque.apretado || elegido || id == ENTRAR {
                t.elegido
            } else if toque.encima && activo {
                t.encima
            } else {
                t.barra
            };
            let borde = if toque.foco { ACENTO } else { relleno };
            redondo(dc, r, 8 * l.ppp as i32 / 96, relleno, borde);
            if !activo {
                color = t.borde;
            }
            if let Some(trazos) = trazos(id) {
                let (lado, ancho) = (a_medida(ICONO), r.right - r.left);
                let con_nombre = ancho > a_medida(60);
                let antes = if con_nombre { a_medida(AIRE.0) } else { (ancho - lado) / 2 };
                let (x, y) = (r.left + antes, (r.top + r.bottom - lado) / 2);
                trazar(dc, (x, y, lado), 14, color, relleno, trazos);
                if con_nombre {
                    r.left = x + lado + a_medida(AIRE.1);
                    let fuente = if elegido { l.fuerte } else { l.normal };
                    let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
                    texto(dc, &dice, fuente, color, &mut r, modo);
                }
                return;
            }
            if dice.chars().count() == 1 {
                fuente = l.signo;
                r.bottom -= 4 * l.ppp as i32 / 96; // los signos cuelgan un poco
            } else if elegido {
                fuente = l.fuerte;
            }
        }
    }
    texto(dc, &dice, fuente, color, &mut r, modo);
}

/// El único botón con color: es lo que se vino a buscar. Sin lugar para el texto, queda el icono.
fn pintar_firmar(dc: HDC, r: RECT, dice: &str, activo: bool, toque: Toque) {
    let (t, l) = (tema::actual(), LETRAS.get());
    let k = |v: i32| v * l.ppp as i32 / 96;
    let (relleno, tinta) = match activo {
        true if toque.encima || toque.apretado => (tema::ACENTO_ENCIMA, tema::TINTA),
        true => (ACENTO, tema::TINTA),
        false => (t.encima, t.borde),
    };
    redondo(dc, r, k(8), relleno, if toque.foco { t.texto } else { relleno });
    let entero = r.right - r.left > k(60);
    pintar_con_icono(dc, r, if entero { dice } else { "" }, Letra::Fuerte, tinta, |x, y, lado| {
        pintar_firma(dc, x, y, lado, tinta, relleno)
    });
}

/// Un icono y un texto, centrados juntos.
pub fn pintar_con_icono(
    dc: HDC,
    r: RECT,
    dice: &str,
    letra: Letra,
    tinta: COLORREF,
    icono: impl FnOnce(i32, i32, i32),
) {
    let k = |v: i32| v * LETRAS.get().ppp as i32 / 96;
    let lado = k(17);
    let ancho = if dice.is_empty() { 0 } else { k(7) + medir(dc, dice, letra) };
    let x = (r.left + r.right - lado - ancho) / 2;
    icono(x, (r.top + r.bottom - lado) / 2, lado);
    let mut caja = RECT { left: x + lado + k(7), ..r };
    escribir(dc, dice, letra, tinta, &mut caja, DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
}

/// Un texto de los paneles.
pub fn escribir(
    dc: HDC,
    s: &str,
    letra: Letra,
    color: COLORREF,
    r: &mut RECT,
    modo: DRAW_TEXT_FORMAT,
) {
    texto(dc, s, letra.suya(), color, r, modo);
}

/// Cuánto ocupa en un renglón.
pub fn medir(dc: HDC, s: &str, letra: Letra) -> i32 {
    let mut r = RECT::default();
    texto(dc, s, letra.suya(), COLORREF(0), &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.right
}

fn texto(dc: HDC, s: &str, f: HFONT, color: COLORREF, r: &mut RECT, modo: DRAW_TEXT_FORMAT) {
    let mut s: Vec<u16> = s.encode_utf16().collect();
    if s.is_empty() {
        return; // un `Vec` vacío no apunta a nada, y `DrawTextW` lo lee igual
    }
    unsafe {
        let antes = SelectObject(dc, f.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, color);
        DrawTextW(dc, &mut s, r, modo);
        SelectObject(dc, antes);
    }
}

/// Agrega a los botones el cambio de color bajo el ratón.
extern "system" fn procedimiento_boton(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pintar = |h: HWND| unsafe { _ = InvalidateRect(Some(h), None, false) };
    match msg {
        WM_MOUSEMOVE if ENCIMA.get() != h => {
            ayuda::preparar(h);
            pintar(ENCIMA.replace(h));
            pintar(h);
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe { _ = TrackMouseEvent(&mut t) };
        }
        WM_MOUSELEAVE => {
            // Puede llegar cuando el ratón ya está en otro botón.
            if ENCIMA.get() == h {
                ayuda::quitar();
                ENCIMA.set(HWND::default());
            }
            pintar(h);
        }
        // Se pinta entero: borrarlo antes sería un parpadeo.
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETCURSOR if unsafe { GetDlgCtrlID(h) } == FRANJA as i32 => unsafe {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        },
        _ => {}
    }
    match msg {
        WM_MOUSEMOVE => ayuda::contar(h, wp, lp),
        // Después de apretarlo ya se sabe qué hace: no vuelve hasta que el ratón salga y entre.
        WM_LBUTTONDOWN => ayuda::quitar(),
        _ => {}
    }
    if msg == WM_LBUTTONUP {
        CON_RATON.set(true);
    }
    let r = unsafe { CallWindowProcW(ORIGINAL.get(), h, msg, wp, lp) };
    if msg == WM_LBUTTONUP {
        CON_RATON.set(false);
        // Después de un clic, el teclado vuelve a la página. El botón pudo haberse ido con el clic.
        unsafe {
            let ventana = GetAncestor(h, GA_ROOT);
            if !ventana.is_invalid() && GetFocus() == h {
                _ = SetFocus(Some(ventana));
            }
        }
    }
    r
}

/// Mensaje en el centro: la bienvenida o un problema. Sin nada, lo quita. En la bienvenida no hay título: va el logo.
pub fn avisar(padre: HWND, aviso: Option<(&str, &str)>) {
    let titulo = aviso.map(|a| a.0).filter(|t| !t.is_empty());
    for (id, texto) in [(AVISO_TITULO, titulo), (AVISO_DETALLE, aviso.map(|a| a.1))] {
        let c = control(padre, id);
        match texto {
            None if c.is_invalid() => {}
            None => unsafe { _ = DestroyWindow(c) },
            Some(t) if c.is_invalid() => {
                let c = crear(padre, w!("STATIC"), t, SS_CENTER | SS_NOPREFIX, id);
                unsafe { _ = ShowWindow(c, SW_SHOWNA) };
            }
            Some(t) => unsafe { _ = SetWindowTextW(c, &HSTRING::from(t)) },
        }
    }
}

/// Va centrado entre `de` y `a`. `bajo_el_logo` es dónde va el texto en la bienvenida.
pub fn colocar_aviso(
    padre: HWND,
    (de, a): (i32, i32),
    alto: i32,
    bajo_el_logo: Option<i32>,
    ppp: u32,
) {
    letras(padre, ppp);
    let k = |v: i32| v * ppp as i32 / 96;
    let left = de + k(24);
    let right = (a - k(24)).max(left + 1);
    let y = (alto - k(ALTO)) * 2 / 5 + k(ALTO) - k(40);
    // Con un campo debajo, el detalle es una sola línea.
    let alto_detalle = k(if control(padre, CLAVE).is_invalid() { 110 } else { 30 });
    let detalle = bajo_el_logo.unwrap_or(y + k(44));
    for (id, top, h) in [(AVISO_TITULO, y, k(36)), (AVISO_DETALLE, detalle, alto_detalle)] {
        colocar_en(control(padre, id), &RECT { left, top, right, bottom: top + h });
    }
    // El campo y su botón, centrados debajo.
    let (x, top) = ((de + a - k(330)) / 2, y + k(96));
    let campo = RECT { left: x + k(8), top, right: x + k(240), bottom: top + k(18) };
    let boton = RECT { left: x + k(256), top: top - k(6), right: x + k(330), bottom: top + k(24) };
    colocar_en(control(padre, CLAVE), &campo);
    colocar_en(control(padre, ENTRAR), &boton);
}

/// Pone o quita dónde escribir la contraseña, debajo del mensaje.
pub fn pedir_clave(padre: HWND, si: bool) {
    let c = control(padre, CLAVE);
    if !si {
        if !c.is_invalid() {
            let controles = [CLAVE, ENTRAR].map(|id| control(padre, id));
            unsafe {
                let foco = controles.contains(&GetFocus());
                controles.into_iter().for_each(|c| _ = DestroyWindow(c));
                // Después de quitarlos: mientras el campo exista, el teclado es suyo.
                if foco {
                    _ = SetFocus(Some(padre));
                }
            }
        }
        return;
    }
    let c = if c.is_invalid() {
        let c = crear(padre, w!("EDIT"), "", ES_PASSWORD | ES_AUTOHSCROLL, CLAVE);
        crear_boton(padre, textos::entrar(), ENTRAR);
        unsafe {
            SendMessageW(c, EM_SETPASSWORDCHAR, Some(WPARAM('●' as usize)), None);
            for id in [CLAVE, ENTRAR] {
                _ = ShowWindow(control(padre, id), SW_SHOWNA);
            }
        }
        c
    } else {
        c
    };
    escribir_en(c);
}

/// El borde del campo de la contraseña, si está. Devuelve lo que ya quedó pintado.
pub fn pintar_marco_clave(dc: HDC, padre: HWND, ppp: u32) -> Option<RECT> {
    let c = control(padre, CLAVE);
    let mut r = RECT::default();
    unsafe {
        if c.is_invalid() || GetClientRect(c, &mut r).is_err() {
            return None;
        }
        let mut p = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
        MapWindowPoints(Some(c), Some(padre), &mut p);
        r = RECT { left: p[0].x, top: p[0].y, right: p[1].x, bottom: p[1].y };
    }
    let (t, r) = (tema::actual(), marco(&r, ppp));
    let l = Lienzo::nuevo(dc, r, |dc| {
        unsafe { FillRect(dc, &r, t.pincel_fondo) };
        redondo(dc, r, 6 * ppp as i32 / 96, t.barra, t.borde);
    });
    l.entregar(dc);
    Some(r)
}

/// En el lugar de una página que no se pudo dibujar.
pub fn pintar_mala(dc: HDC, mut r: RECT, pagina: usize) {
    let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    texto(dc, &textos::pagina_mala(pagina), LETRAS.get().normal, tema::SOBRE_PAPEL, &mut r, modo);
}

/// Colores de los textos y del campo.
pub fn colorear(dc: HDC, control: HWND) -> LRESULT {
    let t = tema::actual();
    let id = unsafe { GetDlgCtrlID(control) } as u16;
    let (texto, fondo, pincel) = match id {
        AVISO_TITULO => (t.texto, t.fondo, t.pincel_fondo),
        AVISO_DETALLE => (t.apagado, t.fondo, t.pincel_fondo),
        CAMPO | CLAVE | BUSCADO => (t.texto, t.barra, t.pincel_barra),
        _ => (t.apagado, t.barra, t.pincel_barra),
    };
    unsafe {
        SetTextColor(dc, texto);
        SetBkColor(dc, fondo);
    }
    LRESULT(pincel.0 as isize)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// A cualquier ancho, ningún botón pisa a otro ni se sale.
    #[test]
    fn todo_entra() {
        ANCHOS.set([82, 98, 92, 126]);
        for (ppp, con_indice, firma) in [96, 120, 144, 192]
            .into_iter()
            .flat_map(|p| [(p, false, false), (p, true, false), (p, false, true), (p, true, true)])
        {
            SE_FIRMA.set(Some(firma));
            let (mut con, mut sin) = (0, 0);
            for ancho in ancho_minimo()..1600 {
                let ancho = ancho * ppp as i32 / 96;
                let mut l = lugares(ancho, ppp, con_indice);
                l.sort_by_key(|(_, r)| r.left);
                assert_eq!(l.len(), 12 + con_indice as usize + firma as usize);
                assert!(l[0].1.left >= 0 && l[l.len() - 1].1.right <= ancho, "{ancho} a {ppp}");
                for p in l.windows(2) {
                    let ids = (p[0].0, p[1].0);
                    assert!(p[0].1.right <= p[1].1.left, "{ids:?} con {ancho} a {ppp}");
                }
                let anchos = l.iter().filter(|b| CON_NOMBRE.contains(&b.0));
                let solos = anchos.filter(|b| b.1.right - b.1.left < 60 * ppp as i32 / 96).count();
                assert!(solos == 0 || solos == 3 + con_indice as usize, "unos sí y otros no");
                *(if solos == 0 { &mut con } else { &mut sin }) += 1;
            }
            assert!(con > 0 && (sin > 0 || !con_indice), "{ppp} {con_indice} {firma}");
        }
    }
}
