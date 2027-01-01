//! El cartelito que dice el nombre y la tecla de un botón al dejarle el ratón encima. Es el de Windows, y
//! se carga recién la primera vez.

use crate::barra::{self, Letra};
use crate::dinamico::funcion;
use crate::tema;
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PWSTR, s, w};

thread_local! {
    /// El cartel, y el botón del que habla.
    static CARTEL: Cell<(HWND, HWND)> = const { Cell::new((HWND(std::ptr::null_mut()), HWND(std::ptr::null_mut()))) };
}

fn crear(ventana: HWND) -> Option<HWND> {
    type F = unsafe extern "system" fn(*const INITCOMMONCONTROLSEX) -> BOOL;
    let que = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_BAR_CLASSES,
    };
    unsafe {
        let f: F =
            std::mem::transmute(funcion(w!("comctl32.dll"), s!("InitCommonControlsEx")).ok()?);
        _ = f(&que);
        let estilo = WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX);
        let clase = TOOLTIPS_CLASSW;
        let nada = CW_USEDEFAULT;
        let c = CreateWindowExW(
            WS_EX_TOPMOST,
            clase,
            None,
            estilo,
            nada,
            nada,
            nada,
            nada,
            Some(ventana),
            None,
            None,
            None,
        );
        c.ok()
    }
}

/// Cómo se le nombra un botón al cartel.
fn sobre(boton: HWND, texto: PWSTR) -> TTTOOLINFOW {
    TTTOOLINFOW {
        // Sin el último campo, que la versión de Windows que usa Pidi no conoce.
        cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
        uFlags: TTF_IDISHWND,
        hwnd: boton,
        uId: boton.0 as usize,
        lpszText: texto,
        ..Default::default()
    }
}

fn mandar(cartel: HWND, msg: u32, wp: usize, lp: isize) {
    unsafe { SendMessageW(cartel, msg, Some(WPARAM(wp)), Some(LPARAM(lp))) };
}

/// El ratón llegó a un botón. Si es de la barra, el cartel pasa a hablar de él.
pub fn preparar(boton: HWND) {
    quitar();
    let id = unsafe { GetDlgCtrlID(boton) } as u16;
    let Some(tecla) = barra::atajo(id) else { return };
    let (mut cartel, _) = CARTEL.get();
    if cartel.is_invalid() {
        let Some(c) = crear(unsafe { GetAncestor(boton, GA_ROOT) }) else { return };
        cartel = c;
    }
    let (t, margen) = (tema::actual(), barra::a_medida(5));
    let margenes = RECT { left: margen, top: margen / 2, right: margen, bottom: margen / 2 };
    mandar(cartel, WM_SETFONT, Letra::Normal.suya().0 as usize, 0);
    mandar(cartel, TTM_SETTIPBKCOLOR, t.encima.0 as usize, 0);
    mandar(cartel, TTM_SETTIPTEXTCOLOR, t.texto.0 as usize, 0);
    mandar(cartel, TTM_SETMARGIN, 0, &raw const margenes as isize);
    let texto = HSTRING::from(format!("{} ({tecla})", barra::nombre(id)));
    // El cartel copia el texto.
    let que = sobre(boton, PWSTR(texto.as_ptr().cast_mut()));
    mandar(cartel, TTM_ADDTOOLW, 0, &raw const que as isize);
    CARTEL.set((cartel, boton));
}

/// El ratón se movió sobre el botón. El cartel decide solo cuándo aparecer.
pub fn contar(boton: HWND, wp: WPARAM, lp: LPARAM) {
    let (cartel, suyo) = CARTEL.get();
    if suyo == boton && !cartel.is_invalid() {
        let m = MSG {
            hwnd: boton,
            message: WM_MOUSEMOVE,
            wParam: wp,
            lParam: lp,
            ..Default::default()
        };
        mandar(cartel, TTM_RELAYEVENT, 0, &raw const m as isize);
    }
}

/// El ratón se fue.
pub fn quitar() {
    let (cartel, boton) = CARTEL.get();
    if !boton.is_invalid() {
        let que = sobre(boton, PWSTR::null());
        mandar(cartel, TTM_DELTOOLW, 0, &raw const que as isize);
        CARTEL.set((cartel, HWND::default()));
    }
}
