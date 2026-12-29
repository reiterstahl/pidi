//! Pidi para Mac.
//!
//! macOS no pasa el documento como argumento: abre el programa y después le manda un mensaje. La
//! ventana aparece cuando ya hay algo que mostrar. Hay un solo Pidi, con una ventana por documento, y
//! sigue abierto cuando se cierra la última.
//!
//! `-PidiIdioma es|en` reemplaza al idioma del sistema. Va con un solo guion porque AppKit intenta
//! abrir como documento cualquier otro argumento.

#[cfg(target_os = "macos")]
mod app;
#[cfg(target_os = "macos")]
mod barra;
#[cfg(target_os = "macos")]
mod cartel;
#[cfg(target_os = "macos")]
mod contenido;
#[cfg(target_os = "macos")]
mod delegado;
#[cfg(target_os = "macos")]
mod hoja;
#[cfg(target_os = "macos")]
mod imagen;
#[cfg(target_os = "macos")]
mod imprimir;
#[cfg(target_os = "macos")]
mod indice;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod preferencias;
#[cfg(target_os = "macos")]
mod tema;
#[cfg(target_os = "macos")]
mod textos;
#[cfg(target_os = "macos")]
mod ventana;

#[cfg(target_os = "macos")]
fn main() {
    delegado::ejecutar();
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Esta versión de Pidi es para macOS.");
}
