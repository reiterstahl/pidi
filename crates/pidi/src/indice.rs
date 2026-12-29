//! El panel con los marcadores del documento, a la izquierda de la página. La lista es la común de
//! Windows, así que los lectores de pantalla y el teclado la conocen; Pidi la dibuja.

use crate::barra::{
    self, CERRAR_INDICE, LISTA_INDICE, Letra, PANEL_INDICE, control, escribir, medir, redondo,
};
use crate::lienzo::Lienzo;
use crate::tema::{self, ACENTO, Tema};
use crate::{dinamico, textos};
use pidi_nucleo::indice::{Indice, Marcador, Meta};
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const ANCHO: i32 = 264;
const CABEZA: i32 = 40;
const PIE: i32 = 4;
/// Entre el borde y lo que se resalta, y de ahí al texto.
const MARGEN: i32 = 4;
const AIRE: i32 = 8;
/// Lo que ocupa la flechita, y lo que se corre cada nivel.
const FLECHA: i32 = 18;
const SANGRIA: i32 = 14;
/// Más adentro ya no se corre: no quedaría lugar para el título.
const SANGRIAS: usize = 5;
const RENGLON: i32 = 18;
const ENTRE_FILAS: i32 = 10;

#[derive(Default)]
struct Panel {
    indice: Indice,
    /// Cuáles están en la lista, en orden.
    filas: Vec<usize>,
    /// Donde se está leyendo.
    actual: Option<usize>,
    /// Alguno tiene otros adentro: hace falta lugar para la flechita.
    con_flechas: bool,
}

thread_local! {
    static PANEL: RefCell<Panel> = RefCell::default();
    static ORIGINAL: Cell<WNDPROC> = const { Cell::new(None) };
    /// La fila que tiene el ratón encima.
    static ENCIMA: Cell<Option<usize>> = const { Cell::new(None) };
    /// Para qué ancho y pantalla se midieron las filas.
    static MEDIDO: Cell<(i32, u32)> = const { Cell::new((0, 0)) };
}

/// Cuánto le quita a la página en una ventana de ese ancho.
pub fn ancho(ventana: u32, ppp: u32) -> u32 {
    (ANCHO as u32 * ppp / 96).min(ventana * 2 / 5)
}

pub fn abierto(padre: HWND) -> bool {
    !control(padre, PANEL_INDICE).is_invalid()
}

/// Los del documento que se abrió. Si son los mismos, como en una copia firmada, todo queda igual.
pub fn poner(padre: HWND, marcadores: Vec<Marcador>) {
    let cambia = PANEL.with_borrow_mut(|p| {
        let nuevo = Indice::nuevo(marcadores);
        if p.indice.es_igual(&nuevo) {
            return false;
        }
        let con_flechas = nuevo.hay_adentro();
        *p = Panel { filas: nuevo.a_la_vista(), indice: nuevo, actual: None, con_flechas };
        true
    });
    if cambia && abierto(padre) {
        llenar(padre);
    }
}

/// Muestra el panel. No mueve el teclado.
pub fn abrir(padre: HWND) {
    if abierto(padre) {
        return;
    }
    unsafe {
        let modulo = GetModuleHandleW(None).unwrap_or_default();
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("PidiIndice"),
            ..Default::default()
        };
        RegisterClassW(&clase); // si ya existe, no hace nada
    }
    let recortar = (WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as i32;
    let panel = barra::crear(padre, w!("PidiIndice"), textos::marcadores(), recortar, PANEL_INDICE);
    if panel.is_invalid() {
        return;
    }
    barra::crear_boton(panel, barra::nombre(CERRAR_INDICE), CERRAR_INDICE);
    let estilo = LBS_OWNERDRAWVARIABLE | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT;
    let estilo = estilo | WS_VSCROLL.0 as i32;
    let lista = barra::crear(panel, w!("LISTBOX"), textos::marcadores(), estilo, LISTA_INDICE);
    unsafe {
        let p = SetWindowLongPtrW(lista, GWLP_WNDPROC, de_la_lista as *const () as isize);
        // SAFETY: es el procedimiento que la clase LISTBOX tenía puesto.
        ORIGINAL.set(std::mem::transmute::<isize, WNDPROC>(p));
    }
    MEDIDO.set((0, 0));
    ENCIMA.set(None);
    vestir(padre);
}

/// La barra de desplazamiento la dibuja Windows: que también sea oscura.
pub fn vestir(padre: HWND) {
    let lista = control(padre, LISTA_INDICE);
    if !lista.is_invalid() {
        dinamico::vestir(lista, tema::actual().oscuro);
    }
}

pub fn cerrar(padre: HWND) {
    let panel = control(padre, PANEL_INDICE);
    if !panel.is_invalid() {
        for id in [LISTA_INDICE, CERRAR_INDICE] {
            barra::devolver_foco(padre, control(padre, id));
        }
        unsafe { _ = DestroyWindow(panel) };
    }
}

/// `r` es su lugar en la ventana.
pub fn colocar(padre: HWND, r: &RECT, ppp: u32) {
    let panel = control(padre, PANEL_INDICE);
    if panel.is_invalid() {
        return;
    }
    barra::colocar_en(panel, r);
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (cruz, lista) = lugares(w, h, ppp);
    barra::colocar_en(control(padre, CERRAR_INDICE), &cruz);
    barra::colocar_en(control(padre, LISTA_INDICE), &lista);
    if MEDIDO.replace((w, ppp)) != (w, ppp) {
        llenar(padre);
    }
    unsafe {
        // También lo que queda debajo de la última.
        _ = InvalidateRect(Some(control(padre, LISTA_INDICE)), None, true);
        if !IsWindowVisible(panel).as_bool() {
            for id in [CERRAR_INDICE, LISTA_INDICE] {
                _ = ShowWindow(control(padre, id), SW_SHOWNA);
            }
            _ = ShowWindow(panel, SW_SHOWNA);
        }
    }
}

/// La cruz y la lista, adentro del panel.
fn lugares(w: i32, h: i32, ppp: u32) -> (RECT, RECT) {
    let k = |v: i32| v * ppp as i32 / 96;
    let (lado, y) = (k(28), (k(CABEZA) - k(28)) / 2);
    let cruz = RECT { left: w - y - lado, top: y, right: w - y, bottom: y + lado };
    // A la derecha queda la línea que lo separa de la página.
    let bottom = (h - k(PIE)).max(k(CABEZA) + 1);
    (cruz, RECT { left: 0, top: k(CABEZA), right: w - 1, bottom })
}

fn mandar(lista: HWND, mensaje: u32, w: usize, l: isize) -> isize {
    unsafe { SendMessageW(lista, mensaje, Some(WPARAM(w)), Some(LPARAM(l))).0 }
}

/// Un grupo de cambios se ve de una sola vez.
fn sin_dibujar(lista: HWND, f: impl FnOnce()) {
    mandar(lista, WM_SETREDRAW, 0, 0);
    f();
    mandar(lista, WM_SETREDRAW, 1, 0);
    let todo = RDW_INVALIDATE | RDW_FRAME | RDW_ERASE;
    unsafe { _ = RedrawWindow(Some(lista), None, None, todo) };
}

fn agregar(lista: HWND, fila: usize, marcador: usize) {
    let titulo = PANEL.with_borrow(|p| HSTRING::from(titulo(p.indice.marcador(marcador))));
    mandar(lista, LB_INSERTSTRING, fila, titulo.as_ptr() as isize);
}

fn titulo(m: Option<&Marcador>) -> &str {
    m.map(|m| m.titulo.as_str()).filter(|t| !t.is_empty()).unwrap_or(textos::sin_titulo())
}

/// Toda la lista otra vez.
fn llenar(padre: HWND) {
    let lista = control(padre, LISTA_INDICE);
    if lista.is_invalid() || MEDIDO.get().0 == 0 {
        return;
    }
    // Windows pregunta cuánto mide cada una mientras se agregan: que no esté tomado.
    let filas = PANEL.with_borrow(|p| p.filas.clone());
    let (arriba, elegida) = (mandar(lista, LB_GETTOPINDEX, 0, 0), elegida(lista));
    sin_dibujar(lista, || {
        mandar(lista, LB_RESETCONTENT, 0, 0);
        for (fila, &m) in filas.iter().enumerate() {
            agregar(lista, fila, m);
        }
        mandar(lista, LB_SETTOPINDEX, arriba.max(0) as usize, 0);
        elegir(lista, elegida.unwrap_or(0));
    });
    mostrar_actual(padre);
}

/// Dónde está el teclado en la lista.
fn elegida(lista: HWND) -> Option<usize> {
    usize::try_from(mandar(lista, LB_GETCURSEL, 0, 0)).ok()
}

fn elegir(lista: HWND, fila: usize) {
    if elegida(lista) != Some(fila) {
        mandar(lista, LB_SETCURSEL, fila, 0);
    }
}

fn repintar_fila(lista: HWND, fila: usize) {
    let mut r = RECT::default();
    if mandar(lista, LB_GETITEMRECT, fila, &raw mut r as isize) >= 0 {
        unsafe { _ = InvalidateRect(Some(lista), Some(&r), false) };
    }
}

/// Dónde se está leyendo, en puntos desde arriba de esa página.
pub fn seguir(padre: HWND, pagina: usize, y: f32) {
    let ahora = PANEL.with_borrow(|p| p.indice.en(pagina, y));
    senalar(padre, ahora);
}

/// Señala uno como el que se está leyendo.
fn senalar(padre: HWND, cual: Option<usize>) {
    let antes = PANEL.with_borrow_mut(|p| std::mem::replace(&mut p.actual, cual));
    let lista = control(padre, LISTA_INDICE);
    if antes == cual || lista.is_invalid() {
        return;
    }
    if let Some(fila) = antes.and_then(fila_de) {
        repintar_fila(lista, fila);
    }
    mostrar_actual(padre);
}

/// En qué fila se ve un marcador, él o el que lo tiene adentro.
fn fila_de(m: usize) -> Option<usize> {
    PANEL.with_borrow(|p| p.filas.binary_search(&p.indice.el_que_se_ve(m)).ok())
}

/// Lleva a la vista el que se está leyendo, salvo que la persona esté usando el panel.
fn mostrar_actual(padre: HWND) {
    let lista = control(padre, LISTA_INDICE);
    let Some(fila) = PANEL.with_borrow(|p| p.actual).and_then(fila_de) else { return };
    repintar_fila(lista, fila);
    if ENCIMA.get().is_some() || unsafe { GetFocus() } == lista {
        return;
    }
    a_la_vista(lista, fila);
    elegir(lista, fila);
}

fn a_la_vista(lista: HWND, fila: usize) {
    let (mut r, mut todo) = (RECT::default(), RECT::default());
    mandar(lista, LB_GETITEMRECT, fila, &raw mut r as isize);
    unsafe { _ = GetClientRect(lista, &mut todo) };
    if r.top < 0 || r.bottom > todo.bottom {
        // Con algo de lo anterior a la vista.
        mandar(lista, LB_SETTOPINDEX, fila.saturating_sub(3), 0);
    }
}

/// Abre o cierra uno.
fn abrir_fila(lista: HWND, fila: usize, si: bool) {
    let Some((antes, ahora)) = PANEL.with_borrow_mut(|p| {
        let m = *p.filas.get(fila)?;
        if !p.indice.abrir(m, si) {
            return None;
        }
        let ahora = p.indice.a_la_vista();
        Some((std::mem::replace(&mut p.filas, ahora.clone()).len(), ahora))
    }) else {
        return;
    };
    let arriba = mandar(lista, LB_GETTOPINDEX, 0, 0) as usize;
    sin_dibujar(lista, || {
        // Lo que aparece o se va está justo después.
        for _ in ahora.len()..antes {
            mandar(lista, LB_DELETESTRING, fila + 1, 0);
        }
        let nuevas = ahora.len().saturating_sub(antes);
        for (i, &m) in ahora.iter().enumerate().skip(fila + 1).take(nuevas) {
            agregar(lista, i, m);
        }
        mandar(lista, LB_SETTOPINDEX, arriba, 0);
        mandar(lista, LB_SETCURSEL, fila, 0);
    });
    a_la_vista(lista, fila);
}

/// Si tiene otros adentro, si se los ve, y en qué fila está el que lo contiene.
fn adentro_de(fila: usize) -> Option<(bool, bool, Option<usize>)> {
    PANEL.with_borrow(|p| {
        let m = *p.filas.get(fila)?;
        let abierto = p.indice.marcador(m)?.abierto;
        let padre = p.indice.padre(m).and_then(|q| p.filas.binary_search(&q).ok());
        Some((p.indice.tiene_adentro(m), abierto, padre))
    })
}

/// Con el teclado en la lista: izquierda y derecha cierran, abren o pasan al de afuera o al de
/// adentro. Devuelve si la tecla era para eso.
pub fn con_flecha(padre: HWND, tecla: VIRTUAL_KEY) -> bool {
    let lista = control(padre, LISTA_INDICE);
    let Some(fila) = elegida(lista) else { return false };
    let Some((tiene, abierto, afuera)) = adentro_de(fila) else { return false };
    match tecla {
        VK_RIGHT if tiene && !abierto => abrir_fila(lista, fila, true),
        VK_RIGHT if tiene => elegir(lista, fila + 1),
        VK_LEFT if tiene && abierto => abrir_fila(lista, fila, false),
        VK_LEFT => elegir(lista, afuera.unwrap_or(fila)),
        VK_RIGHT => {}
        _ => return false,
    }
    true
}

/// A dónde lleva el que tiene el teclado, y queda como el que se lee. `None` si no lleva a ningún lado.
pub fn seguir_elegido(padre: HWND) -> Option<Meta> {
    let lista = control(padre, LISTA_INDICE);
    let fila = elegida(lista)?;
    let (m, meta) = PANEL.with_borrow(|p| {
        let m = *p.filas.get(fila)?;
        Some((m, p.indice.marcador(m)?.meta?))
    })?;
    senalar(padre, Some(m));
    Some(meta)
}

/// La fila en ese punto de la lista, y si es sobre su flechita.
fn en_punto(lista: HWND, (x, y): (i32, i32)) -> Option<(usize, bool)> {
    let filas = PANEL.with_borrow(|p| p.filas.len());
    let mut fila = mandar(lista, LB_GETTOPINDEX, 0, 0) as usize;
    let mut r = RECT::default();
    // `LB_ITEMFROMPOINT` devuelve la fila en 16 bits.
    while fila < filas && mandar(lista, LB_GETITEMRECT, fila, &raw mut r as isize) >= 0 {
        if y < r.bottom {
            let sangria = PANEL.with_borrow(|p| p.sangria(fila));
            let flecha = x < sangria + barra::a_medida(FLECHA);
            return (y >= r.top).then(|| (fila, flecha && adentro_de(fila).is_some_and(|a| a.0)));
        }
        fila += 1;
    }
    None
}

impl Panel {
    fn de(&self, fila: usize) -> Option<(usize, &Marcador)> {
        let m = *self.filas.get(fila)?;
        Some((m, self.indice.marcador(m)?))
    }

    /// Dónde empieza la flechita de esa fila.
    fn sangria(&self, fila: usize) -> i32 {
        let nivel = self.de(fila).map_or(0, |(_, m)| m.nivel.min(SANGRIAS)) as i32;
        barra::a_medida(MARGEN + if self.con_flechas { 2 } else { AIRE } + nivel * SANGRIA)
    }

    /// Dónde va el texto de esa fila en una lista de ese ancho. La barra de desplazamiento puede
    /// aparecer después: su lugar no se usa nunca.
    fn a_lo_ancho(&self, fila: usize, ancho: i32) -> (i32, i32) {
        let flecha = if self.con_flechas { barra::a_medida(FLECHA) } else { 0 };
        let izquierda = self.sangria(fila) + flecha;
        (izquierda, (ancho - desplazador() - barra::a_medida(MARGEN)).max(izquierda + 1))
    }

    /// Un renglón o dos: un título más largo termina en puntos suspensivos.
    fn alto(&self, dc: HDC, fila: usize, ancho: i32) -> i32 {
        let k = barra::a_medida;
        let (a, b) = self.a_lo_ancho(fila, ancho);
        let texto = titulo(self.de(fila).map(|(_, m)| m));
        // Con la letra del que se está leyendo, así al señalarlo no cambia de alto.
        // Los muy cortos entran seguro, y medir miles demoraría.
        let entra = texto.len() as i32 * k(13) < b - a || medir(dc, texto, Letra::Fuerte) <= b - a;
        k(ENTRE_FILAS + if entra { RENGLON } else { 2 * RENGLON })
    }

    fn pintar(&self, dc: HDC, r: RECT, ancho: i32, fila: usize, foco: bool) {
        let (t, k) = (tema::actual(), barra::a_medida);
        unsafe { FillRect(dc, &r, t.pincel_barra) };
        let Some((m, marcador)) = self.de(fila) else { return };
        let actual = self.actual.is_some_and(|a| self.indice.el_que_se_ve(a) == m);
        let encima = ENCIMA.get() == Some(fila);
        if actual || encima || foco {
            let relleno = match () {
                _ if actual => t.elegido,
                _ if encima => t.encima,
                _ => t.barra,
            };
            let caja = RECT {
                left: r.left + k(MARGEN),
                top: r.top + 1,
                right: r.right - k(MARGEN),
                bottom: r.bottom - 1,
            };
            redondo(dc, caja, k(8), relleno, if foco { ACENTO } else { relleno });
        }
        if self.indice.tiene_adentro(m) {
            let x = r.left + self.sangria(fila) + k(1);
            let y = r.top + k(ENTRE_FILAS + RENGLON) / 2 - k(6);
            pintar_flecha(dc, (x, y, k(12)), marcador.abierto, &t, actual, encima);
        }
        let (a, b) = self.a_lo_ancho(fila, ancho);
        let letra = if actual { Letra::Fuerte } else { Letra::Normal };
        // Puede entrar en uno, y necesitar dos recién cuando se lo está leyendo.
        let un_renglon = r.bottom - r.top < k(ENTRE_FILAS + 2 * RENGLON)
            || medir(dc, titulo(Some(marcador)), letra) <= b - a;
        let mut caja = RECT { left: r.left + a, right: r.left + b, ..r };
        let modo = if un_renglon {
            DT_SINGLELINE | DT_VCENTER
        } else {
            caja.top += k(ENTRE_FILAS) / 2;
            caja.bottom -= k(ENTRE_FILAS) / 2;
            DT_WORDBREAK | DT_EDITCONTROL
        };
        // Los que no llevan a ningún lado se ven más suaves.
        let color = if marcador.meta.is_some() { t.texto } else { t.apagado };
        let modo = modo | DT_END_ELLIPSIS | DT_NOPREFIX;
        escribir(dc, titulo(Some(marcador)), letra, color, &mut caja, modo);
    }
}

/// Lo que mide a lo ancho la barra de desplazamiento.
fn desplazador() -> i32 {
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    unsafe { GetSystemMetricsForDpi(SM_CXVSCROLL, barra::ppp()) }
}

/// Hacia abajo si se ve lo que tiene adentro; si no, hacia la derecha.
fn pintar_flecha(
    dc: HDC,
    lugar: (i32, i32, i32),
    abierta: bool,
    t: &Tema,
    actual: bool,
    encima: bool,
) {
    let fondo = match () {
        _ if actual => t.elegido,
        _ if encima => t.encima,
        _ => t.barra,
    };
    barra::trazar(dc, lugar, 20, t.apagado, fondo, |m, p| unsafe {
        let puntas = if abierta {
            [p(35, 65), p(90, 120), p(145, 65)]
        } else {
            [p(65, 35), p(120, 90), p(65, 145)]
        };
        _ = Polyline(m, &puntas);
    });
}

fn pintar_cabeza(dc: HDC, r: RECT, ppp: u32) {
    let (t, k) = (tema::actual(), |v: i32| v * ppp as i32 / 96);
    unsafe {
        FillRect(dc, &r, t.pincel_barra);
        SetDCBrushColor(dc, t.elegido);
        FillRect(dc, &RECT { left: r.right - 1, ..r }, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
    let mut caja = RECT { left: r.left + k(14), bottom: r.top + k(CABEZA), ..r };
    let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    escribir(dc, textos::marcadores(), Letra::Fuerte, t.texto, &mut caja, modo);
}

/// Dibuja el panel en la ventana, esté o no el control: en el primer cuadro, y al cambiar de tamaño.
pub fn pintar(dc: HDC, padre: HWND, r: RECT, ppp: u32) {
    if unsafe { !RectVisible(dc, &r).as_bool() } {
        return; // lo pinta el control
    }
    let lista = control(padre, LISTA_INDICE);
    let dibujo = Lienzo::nuevo(dc, r, |dc| {
        pintar_cabeza(dc, r, ppp);
        let (cruz, caja) = lugares(r.right - r.left, r.bottom - r.top, ppp);
        let mover = |c: RECT| RECT {
            left: c.left + r.left,
            top: c.top + r.top,
            right: c.right + r.left,
            bottom: c.bottom + r.top,
        };
        barra::pintar_suelto(dc, mover(cruz), CERRAR_INDICE);
        let caja = mover(caja);
        let foco = (unsafe { GetFocus() } == lista).then(|| elegida(lista)).flatten();
        let mut y = caja.top;
        let mut fila = if lista.is_invalid() {
            0
        } else {
            mandar(lista, LB_GETTOPINDEX, 0, 0).max(0) as usize
        };
        unsafe { IntersectClipRect(dc, caja.left, caja.top, caja.right, caja.bottom) };
        PANEL.with_borrow(|p| {
            while y < caja.bottom && fila < p.filas.len() {
                let ancho = caja.right - caja.left;
                let alto = p.alto(dc, fila, ancho);
                let suya = RECT { top: y, bottom: y + alto, ..caja };
                p.pintar(dc, suya, ancho, fila, foco == Some(fila));
                (y, fila) = (y + alto, fila + 1);
            }
        });
        // La barra de desplazamiento es de Windows: se copia como está.
        unsafe {
            if !lista.is_invalid() && GetWindowLongW(lista, GWL_STYLE) as u32 & WS_VSCROLL.0 != 0 {
                let mut suya = RECT::default();
                _ = GetWindowRect(lista, &mut suya);
                let (w, h) = (suya.right - suya.left, suya.bottom - suya.top);
                let (a, de) = (desplazador(), GetWindowDC(Some(lista)));
                let (x, alto) = (caja.right - a, caja.bottom - caja.top);
                _ = StretchBlt(dc, x, caja.top, a, alto, Some(de), w - a, 0, a, h, SRCCOPY);
                ReleaseDC(Some(lista), de);
            }
        }
    });
    dibujo.entregar(dc);
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let ventana = || unsafe { GetParent(h) }.unwrap_or_default();
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let mut r = RECT::default();
            _ = GetClientRect(h, &mut r);
            let ppp = GetDpiForWindow(h);
            Lienzo::nuevo(dc, r, |dc| pintar_cabeza(dc, r, ppp)).entregar(dc);
            _ = EndPaint(h, &p);
        },
        WM_MEASUREITEM => {
            // SAFETY: con este mensaje, `lp` es un MEASUREITEMSTRUCT.
            let m = unsafe { &mut *(lp.0 as *mut MEASUREITEMSTRUCT) };
            let (ancho, ppp) = MEDIDO.get();
            let (_, lista) = lugares(ancho, 0, ppp.max(96));
            let fila = m.itemID as usize;
            unsafe {
                let dc = GetDC(Some(h));
                let alto = PANEL.with_borrow(|p| p.alto(dc, fila, lista.right));
                ReleaseDC(Some(h), dc);
                m.itemHeight = alto as u32;
            }
            return LRESULT(1);
        }
        WM_DRAWITEM => {
            // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
            let d = unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) };
            if d.CtlID as u16 != LISTA_INDICE {
                barra::pintar_control(d);
            } else if d.itemID != u32::MAX {
                let r = d.rcItem;
                let foco =
                    d.itemState.0 & ODS_SELECTED.0 != 0 && unsafe { GetFocus() } == d.hwndItem;
                let (_, lista) = lugares(MEDIDO.get().0, 0, barra::ppp());
                let dibujo = Lienzo::nuevo(d.hDC, r, |dc| {
                    PANEL.with_borrow(|p| p.pintar(dc, r, lista.right, d.itemID as usize, foco))
                });
                dibujo.entregar(d.hDC);
            }
            return LRESULT(1);
        }
        // Que la rueda no mueva la página cuando la lista ya no tiene más.
        WM_MOUSEWHEEL => {}
        WM_CTLCOLORLISTBOX => return LRESULT(tema::actual().pincel_barra.0 as isize),
        WM_COMMAND if lp.0 != 0 => unsafe {
            return SendMessageW(ventana(), msg, Some(wp), Some(lp));
        },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

fn poner_encima(lista: HWND, fila: Option<usize>) {
    let antes = ENCIMA.replace(fila);
    if antes != fila {
        antes.into_iter().chain(fila).for_each(|f| repintar_fila(lista, f));
    }
}

/// El ratón lo atiende Pidi: un clic lleva o abre, y el teclado sigue en la página.
extern "system" fn de_la_lista(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let punto = || (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32);
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some((fila, flecha)) = en_punto(h, punto()) {
                if flecha {
                    let abierto = adentro_de(fila).is_some_and(|a| a.1);
                    abrir_fila(h, fila, !abierto);
                } else {
                    elegir(h, fila);
                    unsafe {
                        let ventana = GetAncestor(h, GA_ROOT);
                        let que = WPARAM(LISTA_INDICE as usize);
                        SendMessageW(ventana, WM_COMMAND, Some(que), Some(LPARAM(h.0 as isize)));
                    }
                }
                // Lo que se corrió puede haber dejado otra bajo el ratón.
                poner_encima(h, en_punto(h, punto()).map(|p| p.0));
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => return LRESULT(0),
        WM_MOUSEMOVE => {
            poner_encima(h, en_punto(h, punto()).map(|p| p.0));
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe { _ = TrackMouseEvent(&mut t) };
            return LRESULT(0);
        }
        WM_MOUSELEAVE => poner_encima(h, None),
        // Cada fila se pinta entera; solo falta lo que queda debajo de la última.
        WM_ERASEBKGND => {
            let mut r = RECT::default();
            unsafe { _ = GetClientRect(h, &mut r) };
            let cuantas = mandar(h, LB_GETCOUNT, 0, 0);
            let mut ultima = RECT::default();
            if cuantas > 0 {
                mandar(h, LB_GETITEMRECT, cuantas as usize - 1, &raw mut ultima as isize);
            }
            r.top = ultima.bottom.max(0);
            if r.top < r.bottom {
                unsafe { FillRect(HDC(wp.0 as _), &r, tema::actual().pincel_barra) };
            }
            return LRESULT(1);
        }
        _ => {}
    }
    let r = unsafe { CallWindowProcW(ORIGINAL.get(), h, msg, wp, lp) };
    if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS)
        && let Some(fila) = elegida(h)
    {
        repintar_fila(h, fila);
    }
    r
}
