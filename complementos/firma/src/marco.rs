//! Lo que tienen en común las ventanas del complemento: el encabezado, que dibuja Pidi, las letras, los
//! botones y dónde aparecen.

use crate::tema::{self, ACENTO};
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// El encabezado, a 96 ppp. El de Windows pone el título casi en el borde, y no se puede correr.
pub const ENCABEZADO: i32 = 32;
const ANCHO_CERRAR: i32 = 46;

thread_local! {
    static LETRAS: Cell<[HFONT; 3]> = const { Cell::new([HFONT(std::ptr::null_mut()); 3]) };
    /// Si el ratón está sobre la cruz de cerrar.
    static EN_LA_CRUZ: Cell<bool> = const { Cell::new(false) };
}

/// La común, la fuerte y la de los signos.
pub fn letras() -> [HFONT; 3] {
    LETRAS.get()
}

/// Las hace para esa escala. Devuelve las que había, para borrarlas cuando nadie las use.
pub fn hacer_letras(ppp: u32) -> [HFONT; 3] {
    let letra = |puntos: i32, peso: i32, cual: PCWSTR| unsafe {
        CreateFontW(
            -(puntos * ppp as i32 / 72),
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
            cual,
        )
    };
    let (texto, signos) = (w!("Segoe UI"), w!("Segoe MDL2 Assets"));
    let nuevas = [letra(10, 400, texto), letra(12, 600, texto), letra(8, 400, signos)];
    LETRAS.replace(nuevas)
}

/// La ventana, sin mostrarla. Cuelga de la de Pidi: queda siempre encima, y no aparece en la barra de
/// tareas.
pub fn crear_ventana(
    clase: PCWSTR,
    titulo: &str,
    (ancho, alto): (i32, i32),
    pidi: HWND,
    procedimiento: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
) -> windows::core::Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: clase,
            ..Default::default()
        }); // si ya existe, no hace nada
        let duena = IsWindow(Some(pidi)).as_bool().then_some(pidi);
        let hwnd = CreateWindowExW(
            // Compuesta: cada cambio aparece entero, sin que se vea borrar lo anterior.
            WS_EX_DLGMODALFRAME | WS_EX_COMPOSITED,
            clase,
            &HSTRING::from(titulo),
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            0,
            0,
            ancho,
            alto,
            duena,
            None,
            Some(modulo.into()),
            None,
        )?;
        let oscuro = windows::core::BOOL::from(tema::actual().oscuro);
        let cual = DWMWA_USE_IMMERSIVE_DARK_MODE;
        _ = DwmSetWindowAttribute(hwnd, cual, (&raw const oscuro).cast(), 4);
        Ok(hwnd)
    }
}

pub fn crear_control(
    padre: HWND,
    clase: PCWSTR,
    texto: &str,
    estilo: i32,
    id: u16,
) -> windows::core::Result<HWND> {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            clase,
            &HSTRING::from(texto),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(estilo as u32),
            0,
            0,
            0,
            0,
            Some(padre),
            Some(HMENU(id as usize as _)),
            GetModuleHandleW(None).ok().map(Into::into),
            None,
        )
    }
}

/// Lo que dice un control.
pub fn leer_campo(c: HWND) -> String {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(c) } as usize + 1];
    let n = unsafe { GetWindowTextW(c, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Así lo que se escriba reemplaza lo que ya había.
pub fn elegir_todo(campo: HWND) {
    unsafe { SendMessageW(campo, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
}

pub fn escribir(c: HWND, texto: &str) {
    // Volver a poner lo mismo lo borra y lo dibuja de nuevo.
    if leer_campo(c) != texto {
        unsafe { _ = SetWindowTextW(c, &HSTRING::from(texto)) };
    }
}

/// La destapa cuando ya está dibujada: si no, un instante se la ve vacía.
pub unsafe fn mostrar_pintada(h: HWND) {
    let tapar = |si: bool| {
        let si = windows::core::BOOL::from(si);
        unsafe { _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const si).cast(), 4) };
    };
    tapar(true);
    unsafe {
        _ = ShowWindow(h, SW_SHOW);
        _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW);
        // Que Windows junte lo dibujado antes de que se vea.
        _ = DwmFlush();
    }
    tapar(false);
}

pub fn control(padre: HWND, id: u16) -> HWND {
    unsafe { GetDlgItem(Some(padre), id as i32).unwrap_or_default() }
}

/// Le da el tamaño de la pantalla en la que está Pidi, y la centra sobre él.
pub fn colocar(hwnd: HWND, pidi: HWND, acomodar: fn(HWND)) {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(pidi, &mut r).is_err() || IsIconic(pidi).as_bool() {
            _ = GetWindowRect(GetDesktopWindow(), &mut r);
        }
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        // Primero se la lleva a esa pantalla: así Windows dice con qué escala se ve ahí.
        _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        acomodar(hwnd);
        let mut v = RECT::default();
        _ = GetWindowRect(hwnd, &mut v);
        let (w, h) = (v.right - v.left, v.bottom - v.top);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
        let t = m.rcWork;
        let x = (x - w / 2).clamp(t.left, (t.right - w).max(t.left));
        let y = (y - h / 2).clamp(t.top, (t.bottom - h).max(t.top));
        _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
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

pub fn cruz(h: HWND) -> RECT {
    let ppp = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    let mut r = RECT::default();
    unsafe { _ = GetClientRect(h, &mut r) };
    RECT { left: r.right - ANCHO_CERRAR * ppp / 96, bottom: ENCABEZADO * ppp / 96, ..r }
}

pub fn resaltar_cruz(h: HWND, si: bool) {
    if EN_LA_CRUZ.replace(si) != si {
        unsafe { _ = InvalidateRect(Some(h), Some(&cruz(h)), true) };
    }
}

/// El título, alineado con lo de abajo, y la cruz.
pub fn pintar_encabezado(h: HWND, dc: HDC, titulo: &str) {
    let (t, x) = (tema::actual(), cruz(h));
    let [comun, _, signos] = LETRAS.get();
    let encima = EN_LA_CRUZ.get();
    let mut caja = RECT { left: 20 * x.bottom / ENCABEZADO, right: x.left, ..x };
    let mut lugar = x;
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, t.texto);
        let antes = SelectObject(dc, comun.into());
        let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut texto: Vec<u16> = titulo.encode_utf16().collect();
        DrawTextW(dc, &mut texto, &mut caja, modo);
        if encima {
            // El rojo que usa Windows en la suya.
            let rojo = CreateSolidBrush(COLORREF(0x1C2BC4));
            FillRect(dc, &x, rojo);
            _ = DeleteObject(rojo.into());
            SetTextColor(dc, COLORREF(0xFFFFFF));
        }
        SelectObject(dc, signos.into());
        DrawTextW(dc, &mut [0xE8BB], &mut lugar, modo | DT_CENTER);
        SelectObject(dc, antes);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Boton {
    Comun,
    Elegido,
    Principal,
}

pub fn pintar_boton(d: &DRAWITEMSTRUCT, como: Boton) {
    let tiene = |e: ODS_FLAGS| d.itemState.0 & e.0 != 0;
    let (t, apagado) = (tema::actual(), tiene(ODS_DISABLED));
    let radio = 8 * unsafe { GetDpiForWindow(d.hwndItem) }.max(96) as i32 / 96;
    // La tinta oscura se lee bien sobre el coral; la blanca, no.
    const TINTA: COLORREF = COLORREF(0x1D1816);
    let elegido = como == Boton::Elegido;
    let (relleno, tinta) = match como {
        Boton::Principal if !apagado => (ACENTO, TINTA),
        _ if elegido || tiene(ODS_SELECTED) => (t.elegido, t.texto),
        _ => (t.encima, if apagado { t.borde } else { t.texto }),
    };
    let borde = match () {
        _ if tiene(ODS_FOCUS) => t.texto,
        _ if elegido => t.apagado,
        _ => relleno,
    };
    let mut texto: Vec<u16> = leer_campo(d.hwndItem).encode_utf16().collect();
    let mut r = d.rcItem;
    unsafe {
        FillRect(d.hDC, &r, t.pincel_barra);
        redondo(d.hDC, r, radio, relleno, borde);
        let antes = SelectObject(d.hDC, letras()[0].into());
        SetBkMode(d.hDC, TRANSPARENT);
        SetTextColor(d.hDC, tinta);
        let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        DrawTextW(d.hDC, &mut texto, &mut r, modo);
        SelectObject(d.hDC, antes);
    }
}

/// Lo que la ventana no atiende: lo del encabezado, y lo demás como siempre.
pub fn atender(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // El encabezado pasa a ser parte de lo que dibuja Pidi. Los demás bordes quedan como los da Windows, con su sombra.
        // SAFETY: en sus dos formas, `lp` empieza con el RECT de la ventana.
        WM_NCCALCSIZE => unsafe {
            let r = lp.0 as *mut RECT;
            let arriba = (*r).top;
            DefWindowProcW(h, msg, wp, lp);
            (*r).top = arriba;
        },
        WM_NCHITTEST => unsafe {
            let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
            _ = ScreenToClient(h, &mut p);
            let x = cruz(h);
            let donde = match () {
                _ if !(0..x.right).contains(&p.x) || !(0..x.bottom).contains(&p.y) => {
                    return DefWindowProcW(h, msg, wp, lp);
                }
                _ if p.x >= x.left => HTCLOSE,
                _ => HTCAPTION,
            };
            return LRESULT(donde as isize);
        },
        WM_NCMOUSEMOVE => {
            let si = wp.0 as u32 == HTCLOSE;
            resaltar_cruz(h, si);
            let mut e = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe {
                _ = TrackMouseEvent(&mut e);
                return DefWindowProcW(h, msg, wp, lp);
            }
        }
        WM_NCMOUSELEAVE => resaltar_cruz(h, false),
        // Windows dibujaría su propia cruz encima: se cierra al soltar, y nada más.
        WM_NCLBUTTONDOWN if wp.0 as u32 == HTCLOSE => {}
        WM_NCLBUTTONUP if wp.0 as u32 == HTCLOSE => {
            // Que no siga roja la próxima vez que aparezca.
            resaltar_cruz(h, false);
            unsafe { _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
