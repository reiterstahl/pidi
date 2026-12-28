//! Lo que Pidi hace igual en todos los sistemas: abrir un PDF, calcular dónde va la página y
//! dibujarla en un hilo aparte. La ventana de cada sistema vive en su propio programa.

pub mod aislado;
mod anexos;
mod archivo;
mod cifrado;
pub mod complemento;
pub mod firmas;
mod fuentes;
mod imprenta;
pub mod marca;
mod mensajes;
#[cfg(windows)]
mod meta;
mod motor;
pub mod papel;
mod pdfium;
pub mod texto;
pub mod tiempos;
mod trabajador;
pub mod vista;

pub use imprenta::{Impresion, Impresora, Salida};
pub use motor::{Documento, Fallo, Mapa, Motor};
pub use trabajador::{Apertura, Fin, Pedido, Respuesta, Trabajador};
