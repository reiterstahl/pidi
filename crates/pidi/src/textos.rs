//! Lo que dice Pidi está en el núcleo. Acá se elige en qué idioma: el de Windows.

pub use pidi_nucleo::textos::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// `pedido` es `es` o `en`; sin eso, español si Windows está en español y si no, inglés.
pub fn elegir_idioma(pedido: Option<&str>) {
    const LANG_SPANISH: u16 = 0x0A;
    // Los 10 bits de abajo son el idioma; los demás, el país.
    pidi_nucleo::textos::elegir_idioma(match pedido {
        Some(i) => i != "es",
        None => (unsafe { GetUserDefaultUILanguage() }) & 0x3FF != LANG_SPANISH,
    });
}
