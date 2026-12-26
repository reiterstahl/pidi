//! Colores claros u oscuros, según lo que diga Windows.

use std::cell::Cell;
use windows::Win32::Foundation::{COLORREF, ERROR_SUCCESS};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, HBRUSH};
use windows::Win32::System::Registry::*;
use windows::core::w;

#[derive(Clone, Copy, Default)]
pub struct Tema {
    pub oscuro: bool,
    pub texto: COLORREF,
    pub apagado: COLORREF,
    pub fondo: COLORREF,
    pub barra: COLORREF,
    /// Botón bajo el ratón, y botón apretado o elegido.
    pub encima: COLORREF,
    pub elegido: COLORREF,
    pub borde: COLORREF,
    /// Windows pide pinceles ya hechos para los controles.
    pub pincel_fondo: HBRUSH,
    pub pincel_barra: HBRUSH,
}

pub const ACENTO: COLORREF = rgb(0xFF4F2E);
pub const PAPEL: COLORREF = rgb(0xFFFFFF);

const fn rgb(c: u32) -> COLORREF {
    COLORREF((c & 0xFF) << 16 | c & 0xFF00 | c >> 16)
}

/// Color de la franja de la firma.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tono {
    Neutro,
    Verde,
    Ambar,
    Rojo,
}

impl Tono {
    /// Texto y fondo.
    pub fn colores(self) -> (COLORREF, COLORREF) {
        let t = actual();
        match (self, t.oscuro) {
            (Self::Neutro, _) => (t.apagado, t.barra),
            (Self::Verde, false) => (rgb(0x0F5132), rgb(0xCFEFDB)),
            (Self::Verde, true) => (rgb(0xB9F0CD), rgb(0x14432A)),
            (Self::Ambar, false) => (rgb(0x5F4300), rgb(0xFCEBC0)),
            (Self::Ambar, true) => (rgb(0xFBE3A6), rgb(0x4A3808)),
            (Self::Rojo, false) => (rgb(0x7A1620), rgb(0xFAD7D9)),
            (Self::Rojo, true) => (rgb(0xFFC9CD), rgb(0x5A1A20)),
        }
    }
}

thread_local! {
    static ACTUAL: Cell<Tema> = Cell::new(Tema::default());
}

pub fn actual() -> Tema {
    ACTUAL.get()
}

/// Vuelve a mirar la preferencia. Devuelve si cambió.
pub fn leer() -> bool {
    let oscuro = prefiere_oscuro();
    let antes = ACTUAL.get();
    if !antes.pincel_fondo.is_invalid() && antes.oscuro == oscuro {
        return false;
    }
    let mut t = if oscuro {
        Tema {
            oscuro,
            texto: rgb(0xF2F3F5),
            apagado: rgb(0xA3A8B3),
            fondo: rgb(0x16181D),
            barra: rgb(0x1F2229),
            encima: rgb(0x2C303A),
            elegido: rgb(0x3A3F4C),
            borde: rgb(0x5A6070),
            ..Tema::default()
        }
    } else {
        Tema {
            oscuro,
            texto: rgb(0x16181D),
            apagado: rgb(0x5B606B),
            fondo: rgb(0xE3E5E9),
            barra: rgb(0xF7F7F8),
            encima: rgb(0xE9EAED),
            elegido: rgb(0xDADDE3),
            borde: rgb(0x9A9FAA),
            ..Tema::default()
        }
    };
    unsafe {
        (t.pincel_fondo, t.pincel_barra) = (CreateSolidBrush(t.fondo), CreateSolidBrush(t.barra));
        ACTUAL.set(t);
        _ = DeleteObject(antes.pincel_fondo.into());
        _ = DeleteObject(antes.pincel_barra.into());
    }
    true
}

fn prefiere_oscuro() -> bool {
    let (mut claro, mut largo) = (1u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut claro).cast()),
            Some(&mut largo),
        )
    };
    r == ERROR_SUCCESS && claro == 0
}
