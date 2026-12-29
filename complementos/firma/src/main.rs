#![windows_subsystem = "windows"]
//! Pidi x eSign: el complemento con el que Pidi firma. No se abre solo: lo abre Pidi, que le habla por la
//! entrada y escucha su salida (`pidi_nucleo::complemento`).
//!
//! `pidi-firma --idioma es|en --ventana <la de Pidi> --edicion <la del archivo> documento.pdf`

#[cfg(windows)]
#[path = "../../../crates/pidi/src/lienzo.rs"]
#[allow(dead_code)]
mod lienzo;
#[cfg(windows)]
mod marco;
#[cfg(windows)]
mod mi_firma;
#[cfg(windows)]
mod recuerdos;
#[cfg(windows)]
#[path = "../../../crates/pidi/src/tema.rs"]
#[allow(dead_code)]
mod tema;
#[cfg(windows)]
mod ventana;

#[cfg(windows)]
fn main() {
    ventana::ejecutar();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Por ahora Pidi solo firma en Windows.");
}
