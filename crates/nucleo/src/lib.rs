//! Lo que Pidi hace igual en todos los sistemas: abrir un PDF, calcular dónde va la página y
//! dibujarla en un hilo aparte. La ventana de cada sistema vive en su propio programa.

pub mod aislado;
mod anexos;
mod archivo;
mod cifrado;
pub mod complemento;
pub mod firmas;
mod fuentes;
pub mod marca;
mod mensajes;
mod motor;
mod pdfium;
pub mod texto;
pub mod tiempos;
mod trabajador;
pub mod vista;

pub use motor::{Documento, Fallo, Mapa, Motor};
pub use trabajador::{
    Apertura, Fin, Hoja, Impresion, Impresora, Pedido, Respuesta, Salida, Trabajador,
};
