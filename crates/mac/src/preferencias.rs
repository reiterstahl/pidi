//! Lo que Pidi recuerda entre una vez y otra, en las preferencias del usuario.

use objc2::runtime::AnyObject;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSUserDefaults, ns_string};
use pidi_nucleo::lector::Gustos;
use pidi_nucleo::vista::{Ajuste, Presentacion};

const PRESENTACION: &str = "Presentacion";
const SUAVE: &str = "DesplazamientoSuave";
const MARCADORES: &str = "Marcadores";

/// En una Mac se lee deslizando dos dedos: de fábrica, las hojas van una debajo de la otra.
pub fn leer() -> Gustos {
    let p = numero(PRESENTACION).unwrap_or(1);
    Gustos {
        presentacion: Presentacion { continua: p & 1 != 0, doble: p & 2 != 0 },
        suave: numero(SUAVE) != Some(0),
        marcadores: numero(MARCADORES) != Some(0),
        ajuste: Ajuste::Legible,
    }
}

pub fn guardar(g: &Gustos) {
    let p = g.presentacion;
    anotar(PRESENTACION, p.continua as isize | (p.doble as isize) << 1);
    anotar(SUAVE, g.suave as isize);
    anotar(MARCADORES, g.marcadores as isize);
}

fn numero(nombre: &str) -> Option<isize> {
    let (d, nombre) = (NSUserDefaults::standardUserDefaults(), NSString::from_str(nombre));
    d.objectForKey(&nombre).map(|_| d.integerForKey(&nombre))
}

fn anotar(nombre: &str, v: isize) {
    NSUserDefaults::standardUserDefaults().setInteger_forKey(v, &NSString::from_str(nombre));
}

/// El que se pide al abrir, para las pruebas.
pub fn idioma() -> Option<String> {
    let i = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("PidiIdioma"));
    i.map(|i| i.to_string())
}

/// macOS agrega al menú Edición el dictado y los emojis, que en un lector no sirven de nada.
pub fn sin_extras() {
    let si = NSNumber::new_bool(true);
    let d = NSDictionary::<NSString, AnyObject>::from_slices(
        &[
            ns_string!("NSDisabledDictationMenuItem"),
            ns_string!("NSDisabledCharacterPaletteMenuItem"),
        ],
        &[si.as_ref(), si.as_ref()],
    );
    unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&d) };
}
