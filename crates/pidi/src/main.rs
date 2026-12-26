#![windows_subsystem = "windows"]
//! Pidi: abre un PDF lo antes posible.
//!
//! `pidi [documento.pdf] [--tiempos archivo.jsonl] [--salir]`
//!
//! `--tiempos` agrega una línea con las marcas internas de la primera página, y `--salir` cierra
//! apenas se escribe. El formato está en docs/handoff-codex.md.

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod barra;
#[cfg(windows)]
mod dinamico;
#[cfg(windows)]
mod firmas;
#[cfg(windows)]
mod imprimir;
#[cfg(windows)]
mod informe;
#[cfg(windows)]
mod lienzo;
#[cfg(windows)]
mod menu;
#[cfg(windows)]
mod preferencias;
#[cfg(windows)]
mod tema;
#[cfg(windows)]
mod textos;
#[cfg(windows)]
mod ventana;

#[cfg(windows)]
fn main() {
    ventana::ejecutar();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Por ahora Pidi solo tiene ventana en Windows.");
}
