//! Firmar con GAUDI Móvil desde Pidi para Android, y comprobar las firmas sin Internet. Lo que decide algo
//! está acá y se prueba en Linux; `puerta.rs` solo lo une con Kotlin.

#[cfg(target_os = "android")]
mod puerta;
pub mod respuesta;
pub mod sesion;
mod sobre;
