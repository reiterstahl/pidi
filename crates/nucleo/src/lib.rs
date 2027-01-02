//! Lo que Pidi hace igual en todos los sistemas: abrir un PDF, calcular dónde va la página y
//! dibujarla en un hilo aparte. La ventana de cada sistema vive en su propio programa.

mod anexos;
mod archivo;
mod cifrado;
pub mod complemento;
pub mod copia;
pub mod firmas;
pub mod formato;
mod fuentes;
pub mod indice;
pub mod lector;
pub mod marca;
mod motor;
mod pdfium;
pub mod texto;
pub mod textos;
pub mod tiempos;
#[cfg(windows)]
pub mod tienda;
mod trabajador;
pub mod vista;

pub use motor::{Documento, Fallo, LeyendoIndice, Mapa, Motor};
pub use trabajador::{
    Apertura, Fin, Hoja, Impresion, Impresora, Pedido, Respuesta, Salida, Trabajador,
};
