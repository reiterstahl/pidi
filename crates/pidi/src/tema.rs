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
/// El papel es blanco también en el tema oscuro.
pub const SOBRE_PAPEL: COLORREF = rgb(0x5B606B);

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

pub struct Franja {
    pub fondo: COLORREF,
    pub texto: COLORREF,
    pub detalle: COLORREF,
    pub icono: COLORREF,
}

impl Tono {
    pub fn colores(self) -> Franja {
        let [fondo, texto, detalle, icono] = match (self, actual().oscuro) {
            (Self::Neutro, false) => [0xF1F2F4, 0x3C414B, 0x5B606B, 0x7A808C],
            (Self::Neutro, true) => [0x262A33, 0xE4E6EA, 0xA3A8B3, 0x8A909C],
            (Self::Verde, false) => [0xE1F3E8, 0x124A2C, 0x38664C, 0x1B7F4B],
            (Self::Verde, true) => [0x17382A, 0xC6F0D6, 0x93C7AA, 0x5BD08F],
            (Self::Ambar, false) => [0xFBF0D3, 0x553C00, 0x6E5519, 0xA06A00],
            (Self::Ambar, true) => [0x3B2F10, 0xFBE6B0, 0xCDB67F, 0xE5B84A],
            (Self::Rojo, false) => [0xFBE2E2, 0x761A1F, 0x8C3B3F, 0xC0343B],
            (Self::Rojo, true) => [0x43191D, 0xFFD3D5, 0xDCA4A7, 0xF27D84],
        }
        .map(rgb);
        Franja { fondo, texto, detalle, icono }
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
