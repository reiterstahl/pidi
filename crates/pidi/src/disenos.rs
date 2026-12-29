//! Los diseños de la firma: cómo se vería con cada uno, y el panel para elegir. Los dibuja el
//! complemento, con los datos de quien firma.

use crate::barra::{
    self, CARGAR_FIRMA, DISENO, Letra, PANEL_DISENOS, PRIMER_DISENO, Toque, ULTIMO_DISENO, control,
    escribir, medir,
};
use crate::lienzo::{Lienzo, informar};
use crate::tema::{self, ACENTO};
use crate::textos;
use pidi_nucleo::complemento::{Dibujo, MI_FIRMA};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const MARGEN: i32 = 10;
const SEPARACION: i32 = 4;
/// Entre la muestra y el borde de su botón, y el alto del nombre.
const AIRE: i32 = 5;
const NOMBRE: i32 = 20;
/// Cuántos por fila y qué ancho tiene cada muestra. Va el primero que entre en la ventana.
const FORMAS: [(i32, i32); 6] = [(3, 146), (4, 146), (4, 120), (6, 100), (6, 88), (8, 66)];
const ALTO_BOTON: i32 = 28;
/// Del tamaño de una muestra, para mostrar algo hasta que llegue la suya.
const MUESTRA: (usize, usize) = (399, 144);

#[derive(Default)]
struct Disenos {
    nombres: Vec<String>,
    elegido: usize,
    /// Si la persona cargó su firma manuscrita.
    con_firma: bool,
    muestras: HashMap<usize, Dibujo>,
    /// Ya achicadas.
    a_medida: HashMap<(usize, usize, usize), Dibujo>,
}

thread_local! {
    static TODOS: RefCell<Disenos> = RefCell::default();
    /// Cómo quedó el panel la última vez que se lo colocó.
    static FORMA: Cell<(i32, i32, i32)> = const { Cell::new((3, 146, 52)) };
}

pub fn nombrar(nombres: Vec<String>) {
    TODOS.with_borrow_mut(|d| d.nombres = nombres);
}

/// Firma otra persona, o con otra cosa.
pub fn olvidar_muestras() {
    TODOS.with_borrow_mut(|d| {
        d.muestras.clear();
        d.a_medida.clear();
    });
}

/// Se cargó la firma manuscrita, o se quitó.
pub fn hay_firma(padre: HWND, hay: bool) {
    TODOS.with_borrow_mut(|d| {
        d.con_firma = hay;
        d.muestras.remove(&MI_FIRMA);
        d.a_medida.retain(|k, _| k.0 != MI_FIRMA);
    });
    actualizar(padre);
}

/// Si ya se puede firmar con ese.
pub fn se_puede(n: usize) -> bool {
    n != MI_FIRMA || TODOS.with_borrow(|d| d.con_firma)
}

pub fn elegir(n: usize) {
    TODOS.with_borrow_mut(|d| d.elegido = n);
}

pub fn elegido() -> usize {
    TODOS.with_borrow(|d| d.elegido)
}

/// Cómo se llama el que está elegido.
pub fn nombre() -> String {
    TODOS.with_borrow(|d| d.nombres.get(d.elegido).cloned().unwrap_or_default())
}

/// El aviso de la página también sirve de muestra.
pub fn llego_aviso(padre: HWND, n: usize, aviso: &Dibujo) {
    if TODOS.with_borrow(|d| !d.muestras.contains_key(&n)) {
        llego(padre, n, aviso.a_medida(MUESTRA.0, MUESTRA.1));
    }
}

pub fn llego(padre: HWND, n: usize, muestra: Dibujo) {
    TODOS.with_borrow_mut(|d| {
        d.a_medida.retain(|k, _| k.0 != n);
        d.muestras.insert(n, muestra);
    });
    let suyo = (n == elegido()).then(|| control(padre, DISENO));
    for c in [Some(control(padre, PRIMER_DISENO + n as u16)), suyo].into_iter().flatten() {
        if !c.is_invalid() {
            unsafe { _ = InvalidateRect(Some(c), None, false) };
        }
    }
}

pub fn muestra(n: usize) -> Option<Dibujo> {
    TODOS.with_borrow(|d| d.muestras.get(&n).cloned())
}

/// En su recuadro, con un borde alrededor. Si todavía no llegó, queda el lugar.
pub fn pintar_muestra(dc: HDC, r: RECT, n: usize, borde: COLORREF) {
    let (w, h) = ((r.right - r.left).max(1) as usize, (r.bottom - r.top).max(1) as usize);
    let marco = RECT { left: r.left - 1, top: r.top - 1, right: r.right + 1, bottom: r.bottom + 1 };
    TODOS.with_borrow_mut(|d| unsafe {
        let Disenos { muestras, a_medida, .. } = d;
        SetDCBrushColor(dc, borde);
        FrameRect(dc, &marco, HBRUSH(GetStockObject(DC_BRUSH).0));
        let Some(original) = muestras.get(&n) else {
            FillRect(dc, &r, tema::actual().pincel_barra);
            return;
        };
        let m = a_medida.entry((n, w, h)).or_insert_with(|| original.a_medida(w, h));
        let (info, puntos) = (informar(w, h), m.pixeles.as_ptr().cast());
        let (w, h) = (w as u32, h as u32);
        SetDIBitsToDevice(dc, r.left, r.top, w, h, 0, 0, 0, h, puntos, &info, DIB_RGB_COLORS);
    });
}

pub fn abierto(padre: HWND) -> bool {
    !control(padre, PANEL_DISENOS).is_invalid()
}

pub fn abrir(padre: HWND) {
    let nombres = TODOS.with_borrow(|d| d.nombres.clone());
    if abierto(padre) || nombres.is_empty() {
        return;
    }
    // Quien viene con el teclado sigue adentro.
    let con_teclado = !barra::con_raton() && unsafe { GetFocus() } == control(padre, DISENO);
    unsafe {
        let modulo = GetModuleHandleW(None).unwrap_or_default();
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: w!("PidiDisenos"),
            ..Default::default()
        };
        RegisterClassW(&clase); // si ya existe, no hace nada
    }
    let recortar = (WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as i32;
    let panel = barra::crear(padre, w!("PidiDisenos"), "", recortar, PANEL_DISENOS);
    if panel.is_invalid() {
        return;
    }
    for id in (PRIMER_DISENO..=ULTIMO_DISENO).take(nombres.len()) {
        let b = barra::crear_boton(panel, "", id);
        unsafe { _ = ShowWindow(b, SW_SHOWNA) };
    }
    unsafe { _ = ShowWindow(barra::crear_boton(panel, "", CARGAR_FIRMA), SW_SHOWNA) };
    nombrar_botones(padre);
    if con_teclado {
        unsafe { _ = SetFocus(Some(control(padre, PRIMER_DISENO + elegido() as u16))) };
    }
}

fn nombrar_botones(padre: HWND) {
    // Windows puede dibujarlos mientras les cambia el nombre: que no esté tomado.
    let (nombres, elegido) = TODOS.with_borrow(|d| (d.nombres.clone(), d.elegido));
    for (n, nombre) in nombres.iter().enumerate() {
        let mut dice = textos::diseno(nombre);
        if n == elegido {
            dice = format!("{dice}, {}", textos::elegido());
        }
        let c = control(padre, PRIMER_DISENO + n as u16);
        unsafe { _ = SetWindowTextW(c, &HSTRING::from(dice)) };
    }
    let c = control(padre, CARGAR_FIRMA);
    unsafe { _ = SetWindowTextW(c, &HSTRING::from(dice_cargar())) };
}

fn dice_cargar() -> &'static str {
    if se_puede(MI_FIRMA) { textos::cambiar_firma() } else { textos::crear_firma() }
}

/// Se eligió otro: cambia cuál está marcado.
pub fn actualizar(padre: HWND) {
    if abierto(padre) {
        nombrar_botones(padre);
        let todo = RDW_INVALIDATE | RDW_ALLCHILDREN;
        unsafe { _ = RedrawWindow(Some(control(padre, PANEL_DISENOS)), None, None, todo) };
    }
}

/// Devuelve si estaba abierto.
pub fn cerrar(padre: HWND) -> bool {
    let panel = control(padre, PANEL_DISENOS);
    if panel.is_invalid() {
        return false;
    }
    unsafe {
        if IsChild(panel, GetFocus()).as_bool() {
            let c = control(padre, DISENO);
            _ = SetFocus(Some(if IsWindowEnabled(c).as_bool() { c } else { padre }));
        }
        _ = DestroyWindow(panel);
    }
    true
}

/// Cuántos por fila, y lo que mide cada muestra a 96 ppp.
fn forma(cuantos: i32, (ancho, alto): (i32, i32), ppp: u32) -> (i32, i32, i32) {
    let k = |v: i32| v * ppp as i32 / 96;
    FORMAS
        .into_iter()
        .map(|(por_fila, w)| (por_fila, w, w * 96 / 266))
        .find(|&(por_fila, w, h)| {
            let (a, b) = medidas(cuantos, (por_fila, w, h));
            k(a) <= ancho && k(b) <= alto
        })
        .unwrap_or((8, 66, 23))
}

/// Lo que mide todo el panel, a 96 ppp.
fn medidas(cuantos: i32, (por_fila, w, h): (i32, i32, i32)) -> (i32, i32) {
    let filas = (cuantos + por_fila - 1) / por_fila;
    let total = |n: i32, lado: i32| 2 * MARGEN + n * (lado + SEPARACION) - SEPARACION;
    (total(por_fila, w + 2 * AIRE), total(filas, h + 2 * AIRE + NOMBRE))
}

/// Lo que le sobra a la última fila, que es para la firma manuscrita. A 96 ppp.
fn sobra(cuantos: i32, (por_fila, w, h): (i32, i32, i32)) -> RECT {
    let (bw, bh) = (w + 2 * AIRE, h + 2 * AIRE + NOMBRE);
    let (van, filas) = ((cuantos - 1) % por_fila + 1, (cuantos - 1) / por_fila);
    let (left, top) = (MARGEN + van * (bw + SEPARACION) + 6, MARGEN + filas * (bh + SEPARACION));
    let right = medidas(cuantos, (por_fila, w, h)).0 - MARGEN;
    RECT { left, top, right, bottom: top + bh }
}

fn cuantos() -> i32 {
    TODOS.with_borrow(|d| d.nombres.len()) as i32
}

/// Cuelga de la franja, a la derecha. `lugar` es el ancho de la ventana y el alto de la página, que
/// empieza en `arriba`.
pub fn colocar(padre: HWND, (ancho, alto): (i32, i32), arriba: i32, ppp: u32) {
    let panel = control(padre, PANEL_DISENOS);
    if panel.is_invalid() {
        return;
    }
    let k = |v: i32| v * ppp as i32 / 96;
    let cuantos = cuantos();
    let f = forma(cuantos, (ancho - k(16), alto - k(12)), ppp);
    FORMA.set(f);
    for n in 0..cuantos {
        let (bw, bh) = (f.1 + 2 * AIRE, f.2 + 2 * AIRE + NOMBRE);
        let x = MARGEN + n % f.0 * (bw + SEPARACION);
        let y = MARGEN + n / f.0 * (bh + SEPARACION);
        let r = RECT { left: k(x), top: k(y), right: k(x + bw), bottom: k(y + bh) };
        barra::colocar_en(control(padre, PRIMER_DISENO + n as u16), &r);
    }
    unsafe {
        let (s, c) = (sobra(cuantos, f), control(padre, CARGAR_FIRMA));
        let dc = GetDC(Some(padre));
        let dice = [textos::crear_firma(), textos::cambiar_firma()];
        let w = dice.map(|t| medir(dc, t, Letra::Chica)).into_iter().max().unwrap_or(0) + k(24);
        ReleaseDC(Some(padre), dc);
        let r = RECT {
            left: k(s.left),
            top: k(s.bottom - 2 - ALTO_BOTON),
            right: (k(s.left) + w).min(k(s.right)),
            bottom: k(s.bottom - 2),
        };
        barra::colocar_en(c, &r);
    }
    let (w, h) = medidas(cuantos, f);
    let (right, top) = (ancho - k(8), arriba + k(6));
    barra::colocar_en(panel, &RECT { left: right - k(w), top, right, bottom: top + k(h) });
    unsafe {
        _ = SetWindowPos(
            panel,
            Some(HWND_TOP),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        _ = ShowWindow(panel, SW_SHOWNA);
        _ = RedrawWindow(Some(panel), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

/// Con las flechas, de un diseño a otro. Devuelve a cuál se va, si el teclado está en uno.
pub fn con_flecha(padre: HWND, tecla: VIRTUAL_KEY) -> Option<usize> {
    let foco = unsafe { GetFocus() };
    let cuantos = TODOS.with_borrow(|d| d.nombres.len());
    let lugar = |n: usize| {
        let mut r = RECT::default();
        unsafe { _ = GetWindowRect(control(padre, PRIMER_DISENO + n as u16), &mut r) };
        r
    };
    let en = (0..cuantos).find(|&n| control(padre, PRIMER_DISENO + n as u16) == foco)?;
    let arriba = lugar(0).top;
    let por_fila = (0..cuantos).take_while(|&n| lugar(n).top == arriba).count();
    let va = match tecla {
        VK_LEFT => en.checked_sub(1),
        VK_RIGHT => Some(en + 1),
        VK_UP => en.checked_sub(por_fila),
        VK_DOWN => Some(en + por_fila),
        _ => return None,
    };
    let va = va.filter(|&n| n < cuantos).unwrap_or(en);
    unsafe { _ = SetFocus(Some(control(padre, PRIMER_DISENO + va as u16))) };
    Some(va)
}

/// Qué es lo que va en la última fila. En una ventana chica entra solo el título.
fn pintar_que_es(dc: HDC) {
    let (t, k) = (tema::actual(), barra::a_medida);
    let s = sobra(cuantos(), FORMA.get());
    let modo = DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
    let mut r =
        RECT { left: k(s.left), top: k(s.top + 3), right: k(s.right), bottom: k(s.top + 21) };
    escribir(dc, textos::tu_firma(), Letra::ChicaFuerte, t.texto, &mut r, modo);
    if s.bottom - s.top >= 70 {
        (r.top, r.bottom) = (k(s.top + 21), k(s.top + 39));
        escribir(dc, textos::como_se_carga(), Letra::Chica, t.apagado, &mut r, modo);
    }
}

fn pintar_cargar(d: &DRAWITEMSTRUCT) {
    let (r, t, toque) = (d.rcItem, tema::actual(), Toque::de(d));
    let l = Lienzo::nuevo(d.hDC, r, |dc| {
        unsafe { FillRect(dc, &r, t.pincel_barra) };
        let relleno = if toque.encima || toque.apretado { t.elegido } else { t.encima };
        let borde = if toque.foco { t.texto } else { relleno };
        barra::redondo(dc, r, barra::a_medida(8), relleno, borde);
        let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        escribir(dc, dice_cargar(), Letra::Chica, t.texto, &mut r.clone(), modo);
    });
    l.entregar(d.hDC);
}

fn pintar_uno(d: &DRAWITEMSTRUCT) {
    let (n, r, toque) = ((d.CtlID as u16 - PRIMER_DISENO) as usize, d.rcItem, Toque::de(d));
    let (t, c, k) = (tema::actual(), tema::firmando(), barra::a_medida);
    let suyo = n == elegido();
    let nombre = TODOS.with_borrow(|d| d.nombres.get(n).cloned().unwrap_or_default());
    let l = Lienzo::nuevo(d.hDC, r, |dc| {
        let relleno = match () {
            _ if suyo => c.fondo,
            _ if toque.encima || toque.apretado => t.encima,
            _ => t.barra,
        };
        unsafe { FillRect(dc, &r, t.pincel_barra) };
        barra::redondo(dc, r, k(8), relleno, if toque.foco { t.texto } else { relleno });
        let a = k(AIRE);
        let muestra = RECT {
            left: r.left + a,
            top: r.top + a,
            right: r.right - a,
            bottom: r.bottom - a - k(NOMBRE),
        };
        pintar_muestra(dc, muestra, n, if suyo { ACENTO } else { t.borde });
        if !se_puede(n) {
            let lado = k(22);
            let x = (muestra.left + muestra.right - lado) / 2;
            let y = (muestra.top + muestra.bottom - lado) / 2;
            barra::trazar(dc, (x, y, lado), 14, t.apagado, t.barra, |m, p| unsafe {
                _ = Polyline(m, &[p(90, 25), p(90, 155)]);
                _ = Polyline(m, &[p(25, 90), p(155, 90)]);
            });
        }
        let mut abajo = RECT { top: muestra.bottom + k(2), bottom: r.bottom - k(1), ..r };
        let letra = if suyo { Letra::ChicaFuerte } else { Letra::Chica };
        let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        escribir(dc, &nombre, letra, t.texto, &mut abajo, modo);
    });
    l.entregar(d.hDC);
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let (mut r, t) = (RECT::default(), tema::actual());
            _ = GetClientRect(h, &mut r);
            Lienzo::nuevo(dc, r, |dc| {
                SetDCBrushColor(dc, t.borde);
                FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
                let dentro = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
                FillRect(dc, &dentro, t.pincel_barra);
                pintar_que_es(dc);
            })
            .entregar(dc);
            _ = EndPaint(h, &p);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => match unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) } {
            d if d.CtlID as u16 == CARGAR_FIRMA => pintar_cargar(d),
            d => pintar_uno(d),
        },
        // Lo que se aprieta lo atiende la ventana.
        WM_COMMAND => unsafe {
            if let Ok(padre) = GetParent(h) {
                return SendMessageW(padre, msg, Some(wp), Some(lp));
            }
        },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_panel_entra_en_cualquier_ventana() {
        // La más chica que se puede tener, sin la barra ni la franja, y una común.
        for (ancho, alto) in [(664, 180), (700, 400), (1100, 640)] {
            let f = forma(13, (ancho, alto), 96);
            let (w, h) = medidas(13, f);
            assert!(w <= ancho && h <= alto, "{ancho}×{alto}: {f:?} da {w}×{h}");
            // Al lado de la firma manuscrita entran su título y su botón.
            let s = sobra(13, f);
            assert!(s.right - s.left > 200 && s.bottom - s.top > 20 + ALTO_BOTON, "{f:?}: {s:?}");
        }
        assert_eq!(forma(13, (1100, 640), 96).0, 3);
    }
}
