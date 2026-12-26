#![windows_subsystem = "windows"]
//! Pidi: abre un PDF lo antes posible.
//!
//! `pidi [--de-fabrica] [--efecto] [--tiempos archivo.jsonl] [--salir] [documento.pdf]`
//!
//! `--tiempos` agrega una línea con las marcas internas de la primera página, y `--salir` cierra
//! apenas se escribe. `--de-fabrica` no mira las preferencias, y `--efecto` enciende el de apertura. El formato está en docs/handoff-codex.md.

#[cfg(windows)]
mod apertura;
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
