//! Las fuentes que un PDF nombra y no trae.
//!
//! Antes de buscar la primera, PDFium le pide a Windows la lista de todas las instaladas. Demora, y
//! casi nunca sirve: las básicas (Helvetica, Times y Courier) se resuelven igual sin ella. Pidi
//! arranca sin la lista y, si un documento nombra otra fuente, la pide y vuelve a abrirlo.

use crate::pdfium::{Api, FuentesDelSistema, Puntero};
use crate::tiempos::marcar;
use std::ffi::{CStr, c_char, c_int};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

/// La función de PDFium que elige una fuente.
static ELEGIR: OnceLock<crate::pdfium::ElegirFuente> = OnceLock::new();
static SIN_LISTA: AtomicBool = AtomicBool::new(false);
static HACE_FALTA: AtomicBool = AtomicBool::new(false);

const BASICAS: [&[u8]; 12] = [
    b"Courier",
    b"Courier-Bold",
    b"Courier-BoldOblique",
    b"Courier-Oblique",
    b"Helvetica",
    b"Helvetica-Bold",
    b"Helvetica-BoldOblique",
    b"Helvetica-Oblique",
    b"Times-Roman",
    b"Times-Bold",
    b"Times-BoldItalic",
    b"Times-Italic",
];
/// Japonés, coreano y chino, simplificado y tradicional.
const ASIATICOS: [c_int; 4] = [128, 129, 134, 136];

/// Solo en Windows: en los demás sistemas PDFium encuentra las fuentes gracias a la lista.
pub fn evitar_lista(api: &Api) {
    HACE_FALTA.store(false, Ordering::Relaxed);
    SIN_LISTA.store(false, Ordering::Relaxed);
    if !cfg!(windows) {
        return;
    }
    // SAFETY: PDFium ya está iniciado. El bloque que devuelve queda para él hasta el final.
    unsafe {
        let f = (api.FPDF_GetDefaultSystemFontInfo)();
        if f.is_null() {
            return;
        }
        _ = ELEGIR.set((*f).elegir);
        (*f).version = 2; // la 2 no enumera
        (*f).elegir = elegir;
        (api.FPDF_SetSystemFontInfo)(f);
    }
    SIN_LISTA.store(true, Ordering::Relaxed);
}

pub fn falta_la_lista() -> bool {
    SIN_LISTA.load(Ordering::Relaxed) && HACE_FALTA.load(Ordering::Relaxed)
}

/// Desde ahora PDFium trabaja como lo hace siempre. La lista se arma una sola vez.
pub fn pedir_lista(api: &Api) {
    if SIN_LISTA.swap(false, Ordering::Relaxed) {
        unsafe { (api.FPDF_SetSystemFontInfo)((api.FPDF_GetDefaultSystemFontInfo)()) };
        marcar("lista_de_fuentes_pedida");
    }
}

unsafe extern "C" fn elegir(
    f: *mut FuentesDelSistema,
    peso: c_int,
    cursiva: c_int,
    juego: c_int,
    familia: c_int,
    nombre: *const c_char,
    exacta: *mut c_int,
) -> Puntero {
    // SAFETY: PDFium pasa un texto terminado en cero, y `ELEGIR` se guardó antes de instalar esto.
    unsafe {
        let basica = !nombre.is_null() && BASICAS.contains(&CStr::from_ptr(nombre).to_bytes());
        if !basica || ASIATICOS.contains(&juego) {
            HACE_FALTA.store(true, Ordering::Relaxed);
        }
        match ELEGIR.get() {
            Some(original) => original(f, peso, cursiva, juego, familia, nombre, exacta),
            None => std::ptr::null_mut(),
        }
    }
}
