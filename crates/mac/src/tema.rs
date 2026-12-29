//! Los colores de Pidi, claros u oscuros según el sistema. Lo demás usa los de macOS.

use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::NSArray;

pub fn es_oscuro(v: &NSView) -> bool {
    let (claro, oscuro) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let cual = v
        .effectiveAppearance()
        .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[claro, oscuro]));
    cual.is_some_and(|c| &*c == oscuro)
}

/// Lo que se ve alrededor de las hojas.
pub fn fondo(oscuro: bool) -> [u8; 3] {
    if oscuro { [0x16, 0x18, 0x1D] } else { [0xE3, 0xE5, 0xE9] }
}

/// El fondo de la franja de la firma, su texto y el detalle.
pub fn franja(oscuro: bool) -> [[u8; 3]; 3] {
    if oscuro {
        [[0x26, 0x2A, 0x33], [0xE4, 0xE6, 0xEA], [0xA3, 0xA8, 0xB3]]
    } else {
        [[0xF1, 0xF2, 0xF4], [0x3C, 0x41, 0x4B], [0x5B, 0x60, 0x6B]]
    }
}

pub fn color(c: [u8; 3]) -> Retained<NSColor> {
    let [r, g, b] = c.map(|c| c as f64 / 255.0);
    NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.0)
}
