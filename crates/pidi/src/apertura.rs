//! Efecto opcional, el mismo de Zas: la página crece desde donde se hizo doble clic mientras aparece
//! la ventana.
//!
//! Lo anima el compositor con miniaturas en vivo, como las de la barra de tareas: una de la ventana,
//! todavía tapada y sin la página, y otra de la página sola. No hace falta la tarjeta gráfica.

use crate::lienzo::Lienzo;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Result, w};

const DURACION: Duration = Duration::from_millis(220);
/// Alto inicial de la página a 96 ppp: más o menos lo que mide una miniatura del Explorador.
const MINIATURA: f64 = 96.0;

/// Lo que se ve durante el vuelo. Sigue a la vista hasta que se suelta.
pub struct Vuelo {
    aire: HWND,
    hoja: HWND,
    miniaturas: Vec<isize>,
}

impl Drop for Vuelo {
    fn drop(&mut self) {
        unsafe {
            for m in &self.miniaturas {
                _ = DwmUnregisterThumbnail(*m);
            }
            _ = DestroyWindow(self.aire);
            _ = DestroyWindow(self.hoja);
        }
    }
}

/// Una ventana de paso, que no se activa ni recibe clics.
fn de_paso(r: &RECT, estilo: WINDOW_EX_STYLE) -> Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            lpszClassName: w!("PidiApertura"),
            ..Default::default()
        };
        RegisterClassW(&clase); // la segunda vez falla sin consecuencias
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | estilo,
            w!("PidiApertura"),
            None,
            WS_POPUP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        poner(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED);
        Ok(hwnd)
    }
}

fn poner(hwnd: HWND, atributo: DWMWINDOWATTRIBUTE) {
    let si = BOOL::from(true);
    let largo = size_of::<BOOL>() as u32;
    unsafe { _ = DwmSetWindowAttribute(hwnd, atributo, (&raw const si).cast(), largo) };
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

fn ancho(r: &RECT) -> f64 {
    (r.right - r.left) as f64
}

fn alto(r: &RECT) -> f64 {
    (r.bottom - r.top) as f64
}

/// El lugar de la ventana que muestra su miniatura: con o sin los bordes invisibles, según cuánto
/// diga Windows que mide.
fn marco(ventana: HWND, medida: SIZE) -> RECT {
    let (mut entera, mut visible) = (RECT::default(), RECT::default());
    unsafe {
        _ = GetWindowRect(ventana, &mut entera);
        let largo = size_of::<RECT>() as u32;
        let cual = DWMWA_EXTENDED_FRAME_BOUNDS;
        _ = DwmGetWindowAttribute(ventana, cual, (&raw mut visible).cast(), largo);
    }
    if ancho(&visible) as i32 == medida.cx { visible } else { entera }
}

/// Anima hasta el final. `dibujo` es la ventana completa y `hoja`, el lugar de la página en ella.
pub fn volar(ventana: HWND, desde: POINT, dibujo: &Lienzo, hoja: RECT, ppp: u32) -> Result<Vuelo> {
    let mut origen = POINT::default();
    unsafe { _ = ClientToScreen(ventana, &mut origen) };
    let destino = RECT {
        left: origen.x + hoja.left,
        top: origen.y + hoja.top,
        right: origen.x + hoja.right,
        bottom: origen.y + hoja.bottom,
    };
    let (w, h) = (ancho(&destino), alto(&destino));
    let escala = (MINIATURA * ppp as f64 / 96.0 / h).min(0.4);
    let inicio = [
        desde.x as f64 - w * escala / 2.0,
        desde.y as f64 - h * escala / 2.0,
        desde.x as f64 + w * escala / 2.0,
        desde.y as f64 + h * escala / 2.0,
    ];
    let fin = [destino.left, destino.top, destino.right, destino.bottom].map(f64::from);
    // La ventana de paso cubre todo el recorrido.
    let mut todo = RECT::default();
    unsafe {
        _ = GetWindowRect(ventana, &mut todo);
        let i = inicio.map(|v| v as i32);
        let salida = RECT { left: i[0], top: i[1], right: i[2] + 1, bottom: i[3] + 1 };
        _ = UnionRect(&mut todo, &todo.clone(), &salida);
    }
    // Sin superficie propia es transparente: solo se ven las miniaturas.
    let sin_fondo = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED;
    let aire = de_paso(&todo, sin_fondo)?;
    let hoja_sola = de_paso(&destino, WINDOW_EX_STYLE(0)).inspect_err(|_| unsafe {
        _ = DestroyWindow(aire);
    })?;
    let mut v = Vuelo { aire, hoja: hoja_sola, miniaturas: vec![] };
    unsafe {
        SetLayeredWindowAttributes(aire, COLORREF(0), 255, LWA_ALPHA)?;
        poner(v.hoja, DWMWA_CLOAK);
        _ = ShowWindow(v.hoja, SW_SHOWNOACTIVATE);
        let dc = GetDC(Some(v.hoja));
        dibujo.entregar_parte(dc, hoja);
        ReleaseDC(Some(v.hoja), dc);
        _ = GdiFlush();
        for de in [ventana, v.hoja] {
            v.miniaturas.push(DwmRegisterThumbnail(aire, de)?);
        }
    }
    let marco = marco(ventana, unsafe { DwmQueryThumbnailSourceSize(v.miniaturas[0])? });
    let en_aire = |r: [f64; 4]| {
        let [left, top, right, bottom] = r.map(|v| v.round() as i32);
        RECT {
            left: left - todo.left,
            top: top - todo.top,
            right: right - todo.left,
            bottom: bottom - todo.top,
        }
    };
    let poner = |cual: isize, r: RECT, opacidad: u8| {
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: r,
            opacity: opacidad,
            fVisible: true.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(cual, &p) }
    };
    let fondo = en_aire([marco.left, marco.top, marco.right, marco.bottom].map(f64::from));
    let comienzo = Instant::now();
    let mut mostrada = false;
    loop {
        let t = (comienzo.elapsed().as_secs_f64() / DURACION.as_secs_f64()).min(1.0);
        let avance = 1.0 - (1.0 - t).powi(3);
        let lugar = std::array::from_fn(|i| inicio[i] + (fin[i] - inicio[i]) * avance);
        poner(v.miniaturas[0], fondo, (avance * 255.0) as u8)?;
        poner(v.miniaturas[1], en_aire(lugar), 255)?;
        if !mostrada {
            mostrada = true;
            unsafe { _ = ShowWindow(aire, SW_SHOWNOACTIVATE) };
        }
        unsafe { DwmFlush()? };
        if t >= 1.0 {
            return Ok(v);
        }
    }
}
