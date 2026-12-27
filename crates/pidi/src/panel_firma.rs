//! El panel que acompaña a la firma: qué está pasando y dos botones. Cuelga de la barra, como el de
//! buscar, y no le quita lugar a la página.

use crate::barra::{self, DESISTIR, DICE, OTRO_MEDIO, PANEL_FIRMA, SEGUIR, control};
use crate::lienzo::Lienzo;
use crate::{buscador, tema, textos};
use pidi_nucleo::complemento::Medio;
use std::cell::Cell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const MARGEN: i32 = 14;
const BOTON: (i32, i32) = (94, 30);
const BOTON_MEDIO: i32 = 112;
/// Los botones, de izquierda a derecha.
const TODOS: [u16; 3] = [SEGUIR, OTRO_MEDIO, DESISTIR];
const TEXTO_MAXIMO: i32 = 330;
/// Aire arriba y abajo del texto.
const AIRE: i32 = 13;
const SEPARACION: i32 = 18;

/// Qué se puede hacer desde el panel.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Botones {
    #[default]
    Cancelar,
    FirmarOCancelar,
    ReintentarOCancelar,
    Cerrar,
    /// Manda la ventana del PIN.
    Ninguno,
}

thread_local! {
    static BOTONES: Cell<Botones> = const { Cell::new(Botones::Cancelar) };
    /// Con qué más se puede firmar.
    static OTRO: Cell<Medio> = const { Cell::new(Medio::Telefono) };
}

pub fn rotulo(id: u16) -> &'static str {
    match (id, BOTONES.get()) {
        (SEGUIR, Botones::ReintentarOCancelar) => textos::reintentar(),
        (SEGUIR, _) => textos::firmar_aqui(),
        (OTRO_MEDIO, _) => textos::usar(OTRO.get()),
        (_, Botones::Cerrar) => textos::cerrar(),
        _ => textos::cancelar(),
    }
}

/// Lo muestra o cambia lo que dice. Falta colocarlo.
pub fn decir(padre: HWND, texto: &str, botones: Botones, otro: Medio) {
    if control(padre, PANEL_FIRMA).is_invalid() {
        unsafe {
            let modulo = GetModuleHandleW(None).unwrap_or_default();
            let clase = WNDCLASSW {
                lpfnWndProc: Some(procedimiento),
                hInstance: modulo.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("PidiPanelFirma"),
                ..Default::default()
            };
            RegisterClassW(&clase); // si ya existe, no hace nada
        }
        let recortar = (WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as i32;
        let panel = barra::crear(padre, w!("PidiPanelFirma"), "", recortar, PANEL_FIRMA);
        if panel.is_invalid() {
            return;
        }
        barra::crear(panel, w!("STATIC"), "", barra::SS_OWNERDRAW, DICE);
        for id in TODOS {
            barra::crear_boton(panel, "", id);
        }
        unsafe { _ = ShowWindow(control(padre, DICE), SW_SHOWNA) };
    }
    BOTONES.set(botones);
    OTRO.set(otro);
    unsafe {
        _ = SetWindowTextW(control(padre, DICE), &HSTRING::from(texto));
        for id in TODOS {
            let c = control(padre, id);
            _ = SetWindowTextW(c, &HSTRING::from(rotulo(id)));
            let va = hay(id);
            if !va {
                barra::devolver_foco(padre, c);
            }
            _ = ShowWindow(c, if va { SW_SHOWNA } else { SW_HIDE });
            // El tabulador salta los apagados.
            _ = EnableWindow(c, va);
        }
    }
}

fn hay(id: u16) -> bool {
    match BOTONES.get() {
        Botones::Ninguno => false,
        Botones::Cancelar => id == DESISTIR,
        // Aunque con esto no se pueda, quizá con lo otro sí.
        Botones::Cerrar => id != SEGUIR,
        _ => true,
    }
}

pub fn cerrar(padre: HWND) {
    let panel = control(padre, PANEL_FIRMA);
    if !panel.is_invalid() {
        unsafe {
            // Con el foco adentro, el teclado se perdería.
            _ = SetFocus(Some(padre));
            _ = DestroyWindow(panel);
        }
    }
}

/// `arriba` es donde empieza la página. Si también está el de buscar, va debajo.
pub fn colocar(padre: HWND, ancho: i32, arriba: i32, ppp: u32) {
    let panel = control(padre, PANEL_FIRMA);
    if panel.is_invalid() {
        return;
    }
    let k = |v: i32| v * ppp as i32 / 96;
    let botones = TODOS.into_iter().filter(|&id| hay(id)).count() as i32;
    let (dice, mut caja) = (barra::escrito(control(padre, DICE)), RECT::default());
    caja.right = k(TEXTO_MAXIMO);
    unsafe {
        let dc = GetDC(Some(panel));
        barra::escribir_texto(dc, &dice, &mut caja, MODO | DT_CALCRECT);
        ReleaseDC(Some(panel), dc);
    }
    let (w, h) = (caja.right + 1, caja.bottom);
    let alto = (h + k(2 * AIRE)).max(k(buscador::ALTO));
    let mut x = k(MARGEN);
    let y = (alto - h) / 2;
    barra::colocar_en(control(padre, DICE), &RECT { left: x, top: y, right: x + w, bottom: y + h });
    x += w + if botones > 0 { k(SEPARACION) } else { 0 };
    for id in TODOS.into_iter().filter(|&id| hay(id)) {
        let (bw, bh) = (k(if id == OTRO_MEDIO { BOTON_MEDIO } else { BOTON.0 }), k(BOTON.1));
        let y = (alto - bh) / 2;
        barra::colocar_en(
            control(padre, id),
            &RECT { left: x, top: y, right: x + bw, bottom: y + bh },
        );
        x += bw + k(6);
    }
    let total = x + if botones > 0 { k(MARGEN - 6) } else { k(MARGEN) };
    let bajo_buscar = if buscador::abierto(padre) { k(buscador::ALTO) } else { 0 };
    let (right, top) = (ancho - k(MARGEN), arriba + bajo_buscar);
    let r = RECT { left: right - total, top, right, bottom: top + alto };
    unsafe {
        barra::colocar_en(panel, &r);
        // Lo que tenía adentro cambió de lugar.
        _ = RedrawWindow(Some(panel), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
        if !IsWindowVisible(panel).as_bool() {
            _ = ShowWindow(panel, SW_SHOWNA);
        }
    }
}

const MODO: DRAW_TEXT_FORMAT = DRAW_TEXT_FORMAT(DT_WORDBREAK.0 | DT_NOPREFIX.0);

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            let (mut r, t) = (RECT::default(), tema::actual());
            _ = GetClientRect(h, &mut r);
            let dibujo = Lienzo::nuevo(dc, r, |dc| {
                // Sin borde arriba: es una continuación de la barra.
                SetDCBrushColor(dc, t.borde);
                FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
                let dentro = RECT { left: 1, top: 0, right: r.right - 1, bottom: r.bottom - 1 };
                FillRect(dc, &dentro, t.pincel_barra);
            });
            dibujo.entregar(dc);
            _ = EndPaint(h, &p);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => {
            let d = unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) };
            if d.CtlID as u16 != DICE {
                barra::pintar_control(d);
                return LRESULT(0);
            }
            let dice = barra::escrito(d.hwndItem);
            let l = Lienzo::nuevo(d.hDC, d.rcItem, |dc| {
                let mut r = d.rcItem;
                unsafe { FillRect(dc, &r, tema::actual().pincel_barra) };
                barra::escribir_texto(dc, &dice, &mut r, MODO);
            });
            l.entregar(d.hDC);
        }
        // Lo que se aprieta lo atiende la ventana.
        WM_COMMAND => unsafe {
            if let Ok(padre) = GetParent(h) {
                return SendMessageW(padre, msg, Some(wp), Some(lp));
            }
        },
        WM_SIZE => {
            // Cambió lo que dice, y con eso su forma.
            unsafe { _ = InvalidateRect(Some(h), None, false) };
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
