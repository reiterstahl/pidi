//! El panel para buscar: un campo, por cuál resultado se va, y tres botones. Cuelga de la barra, a la
//! derecha, y no le quita lugar a la página.

use crate::barra::{self, BUSCADO, CUENTA, DEJAR, PANEL, PREVIO, PROXIMO, control};
use crate::lienzo::Lienzo;
use crate::tema;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const ANCHO: i32 = 424;
pub const ALTO: i32 = 44;
const MARGEN: i32 = 14;
/// Nadie busca algo más largo.
const LETRAS_MAXIMAS: usize = 200;

pub fn abierto(padre: HWND) -> bool {
    !control(padre, PANEL).is_invalid()
}

/// Lo muestra, con `texto` si hay. Si ya estaba, solo lleva el teclado al campo.
pub fn abrir(padre: HWND, texto: &str) {
    if !abierto(padre) {
        unsafe {
            let modulo = GetModuleHandleW(None).unwrap_or_default();
            let clase = WNDCLASSW {
                lpfnWndProc: Some(procedimiento),
                hInstance: modulo.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("PidiBuscar"),
                ..Default::default()
            };
            RegisterClassW(&clase); // si ya existe, no hace nada
        }
        let recortar = (WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as i32;
        let panel = barra::crear(padre, w!("PidiBuscar"), "", recortar, PANEL);
        if panel.is_invalid() {
            return;
        }
        let campo = barra::crear(panel, w!("EDIT"), "", ES_AUTOHSCROLL, BUSCADO);
        unsafe { SendMessageW(campo, EM_SETLIMITTEXT, Some(WPARAM(LETRAS_MAXIMAS)), None) };
        barra::crear(panel, w!("STATIC"), "", barra::SS_OWNERDRAW, CUENTA);
        for id in [PREVIO, PROXIMO, DEJAR] {
            barra::crear_boton(panel, barra::nombre(id), id);
        }
        let ppp = unsafe { GetDpiForWindow(padre) };
        for (id, r) in lugares(ppp) {
            barra::colocar_en(control(padre, id), &r);
            unsafe { _ = ShowWindow(control(padre, id), SW_SHOWNA) };
        }
    }
    let campo = control(padre, BUSCADO);
    if !texto.is_empty() {
        unsafe { _ = SetWindowTextW(campo, &HSTRING::from(texto)) };
    }
    barra::escribir_en(campo);
}

pub fn cerrar(padre: HWND) {
    let panel = control(padre, PANEL);
    if !panel.is_invalid() {
        for id in [BUSCADO, PREVIO, PROXIMO, DEJAR] {
            barra::devolver_foco(padre, control(padre, id));
        }
        unsafe { _ = DestroyWindow(panel) };
    }
}

/// `arriba` es donde empieza la página.
pub fn colocar(padre: HWND, ancho: i32, arriba: i32, ppp: u32) {
    let panel = control(padre, PANEL);
    if panel.is_invalid() {
        return;
    }
    let k = |v: i32| v * ppp as i32 / 96;
    let (left, right) = (ancho - k(ANCHO + MARGEN), ancho - k(MARGEN));
    barra::colocar_en(panel, &RECT { left, top: arriba, right, bottom: arriba + k(ALTO) });
    for (id, r) in lugares(ppp) {
        barra::colocar_en(control(padre, id), &r);
    }
    if unsafe { !IsWindowVisible(panel).as_bool() } {
        unsafe { _ = ShowWindow(panel, SW_SHOWNA) };
    }
}

pub fn escrito(padre: HWND) -> String {
    barra::escrito(control(padre, BUSCADO))
}

pub fn decir(padre: HWND, cuenta: &str) {
    let c = control(padre, CUENTA);
    if !c.is_invalid() && barra::escrito(c) != cuenta {
        unsafe {
            _ = SetWindowTextW(c, &HSTRING::from(cuenta));
            _ = InvalidateRect(Some(c), None, false);
        }
    }
}

fn lugares(ppp: u32) -> [(u16, RECT); 5] {
    let k = |v: i32| v * ppp as i32 / 96;
    [
        (BUSCADO, 14, 196),
        (CUENTA, 218, 100),
        (PREVIO, 320, 30),
        (PROXIMO, 352, 30),
        (DEJAR, 386, 30),
    ]
    .map(|(id, x, w)| {
        let h = k(if id == BUSCADO { 18 } else { 30 });
        let y = (k(ALTO) - h) / 2;
        (id, RECT { left: k(x), top: y, right: k(x + w), bottom: y + h })
    })
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let (mut r, ppp, t) = (RECT::default(), GetDpiForWindow(h), tema::actual());
            _ = GetClientRect(h, &mut r);
            let dibujo = Lienzo::nuevo(dc, r, |dc| {
                // Sin borde arriba: es una continuación de la barra.
                SetDCBrushColor(dc, t.borde);
                FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
                let dentro = RECT { left: 1, top: 0, right: r.right - 1, bottom: r.bottom - 1 };
                FillRect(dc, &dentro, t.pincel_barra);
                let campo = barra::marco(&lugares(ppp)[0].1, ppp);
                barra::redondo(dc, campo, 6 * ppp as i32 / 96, t.barra, t.borde);
            });
            dibujo.entregar(dc);
            _ = EndPaint(h, &p);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => barra::pintar_control(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) }),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            return barra::colorear(HDC(wp.0 as _), HWND(lp.0 as _));
        }
        // Lo que se escribe y lo que se aprieta lo atiende la ventana.
        WM_COMMAND => unsafe {
            if let Ok(padre) = GetParent(h) {
                return SendMessageW(padre, msg, Some(wp), Some(lp));
            }
        },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
