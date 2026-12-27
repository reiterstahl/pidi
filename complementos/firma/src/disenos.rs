//! Los diseños del aviso. Son los de eSign, con sus mismos dibujos: acá solo se ordenan y se nombran.

use crate::textos;
use esign_motor::aviso::{Diseno, Estilo, Formato};
use pidi_nucleo::complemento::DISENOS_MAXIMOS;

/// Con qué nombre los conoce el motor, y cómo se llaman en español y en inglés.
const TODOS: [(&str, &str, &str); DISENOS_MAXIMOS] = [
    ("roseta", "Roseta", "Rosette"),
    ("mosaico", "Mosaico", "Mosaic"),
    ("dial", "Dial", "Dial"),
    ("trazo", "Trazo", "Stroke"),
    ("mandelbrot", "Mandelbrot", "Mandelbrot"),
    ("julia", "Julia", "Julia"),
    ("helecho", "Helecho", "Fern"),
    ("carreta", "Carreta", "Oxcart"),
    ("cielo", "Cielo", "Sky"),
    ("pulso", "Pulso", "Pulse"),
    ("linea", "Línea", "Line"),
    ("sello", "Sello", "Seal"),
];

pub const CUANTOS: usize = TODOS.len();

/// Todos miden lo mismo: al cambiar de uno a otro, el aviso queda donde estaba.
pub const FORMATO: Formato = Formato::Estandar;

pub fn cual(n: usize) -> Diseno {
    let estilo = TODOS.get(n).and_then(|d| Estilo::de_nombre(d.0)).unwrap_or(Estilo::Roseta);
    Diseno { estilo, formato: FORMATO }
}

/// Como se los guarda. El número podría cambiar en otra versión.
pub fn clave(n: usize) -> &'static str {
    TODOS[n.min(CUANTOS - 1)].0
}

pub fn de_clave(clave: &str) -> Option<usize> {
    TODOS.iter().position(|d| d.0 == clave)
}

pub fn nombres() -> Vec<String> {
    TODOS.iter().map(|d| textos::segun(d.1, d.2).into()).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_motor_los_conoce_a_todos() {
        for (n, d) in TODOS.iter().enumerate() {
            assert!(Estilo::de_nombre(d.0).is_some(), "{}", d.0);
            assert_eq!(de_clave(clave(n)), Some(n));
        }
        assert_eq!(de_clave("otro"), None);
    }
}
