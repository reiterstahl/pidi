//! El menú del clic derecho: lo poco que se puede elegir, sin ventana de opciones.

use crate::app::Accion;
use crate::textos;
use pidi_nucleo::vista::Presentacion;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

// En el mismo orden que sus nombres en `textos`.
const PRESENTACIONES: [Presentacion; 4] = [
    Presentacion { continua: false, doble: false },
    Presentacion { continua: true, doble: false },
    Presentacion { continua: false, doble: true },
    Presentacion { continua: true, doble: true },
];

/// Atiende mensajes hasta que se elige algo, así que debe llamarse con `App` libre.
pub fn elegir(hwnd: HWND, donde: POINT, hay_documento: bool, p: Presentacion) -> Option<Accion> {
    let mut acciones = Vec::new();
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let elegido = armar(menu, hay_documento, p, &mut acciones).map(|()| {
            let opciones = TPM_RETURNCMD | TPM_RIGHTBUTTON;
            TrackPopupMenu(menu, opciones, donde.x, donde.y, None, hwnd, None).0 as usize
        });
        _ = DestroyMenu(menu);
        acciones.get(elegido.ok()?.checked_sub(1)?).copied()
    }
}

/// El número de cada renglón es su lugar en `acciones`, contando desde 1.
fn armar(m: HMENU, hay: bool, p: Presentacion, acciones: &mut Vec<Accion>) -> Result<()> {
    let mut renglon = |texto: &str, activo: bool, a: Accion| {
        acciones.push(a);
        let modo = if activo { MF_ENABLED } else { MF_GRAYED };
        unsafe { AppendMenuW(m, MF_STRING | modo, acciones.len(), &HSTRING::from(texto)) }
    };
    let separar = || unsafe { AppendMenuW(m, MF_SEPARATOR, 0, w!("")) };
    renglon(textos::MENU_ABRIR, true, Accion::Abrir)?;
    renglon(textos::MENU_IMPRIMIR, hay, Accion::Imprimir)?;
    separar()?;
    for (texto, p) in textos::PRESENTACIONES.into_iter().zip(PRESENTACIONES) {
        renglon(texto, true, Accion::Presentar(p))?;
    }
    if let Some(i) = PRESENTACIONES.iter().position(|o| *o == p) {
        let marcado = MF_BYCOMMAND.0;
        unsafe { CheckMenuRadioItem(m, 3, 6, 3 + i as u32, marcado)? };
    }
    separar()?;
    renglon(textos::MENU_CERRAR, true, Accion::Cerrar)
}
