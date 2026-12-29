//! Los diseños del aviso. Son los de eSign, con sus mismos dibujos: acá solo se ordenan y se nombran.

use crate::textos;
use esign_motor::aviso::{Diseno, Estilo, FirmaPropia, Formato};
use pidi_nucleo::complemento::MI_FIRMA;
use std::sync::{Arc, PoisonError, RwLock};

/// Con qué nombre los conoce el motor, y cómo se llaman en español y en inglés.
const TODOS: [(&str, &str, &str); MI_FIRMA] = [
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

/// Con cuáles se puede firmar siempre. Después va «Mi firma», si la persona la cargó.
pub const CUANTOS: usize = TODOS.len();
const CLAVE_MIA: &str = "mifirma";

/// La firma manuscrita. La usan los hilos que dibujan y los que firman.
static MIA: RwLock<Option<Arc<FirmaPropia>>> = RwLock::new(None);

pub fn mia() -> Option<Arc<FirmaPropia>> {
    MIA.read().unwrap_or_else(PoisonError::into_inner).clone()
}

pub fn poner_mia(f: Option<FirmaPropia>) {
    *MIA.write().unwrap_or_else(PoisonError::into_inner) = f.map(Arc::new);
}

/// Todos miden lo mismo: al cambiar de uno a otro, el aviso queda donde estaba.
pub const FORMATO: Formato = Formato::Estandar;

pub fn cual(n: usize) -> Diseno {
    let estilo = match TODOS.get(n) {
        Some(d) => Estilo::de_nombre(d.0),
        None => mia().map(Estilo::MiFirma),
    };
    Diseno { estilo: estilo.unwrap_or(Estilo::Roseta), formato: FORMATO }
}

/// Los que se pueden elegir ahora.
pub fn hay() -> impl Iterator<Item = usize> {
    (0..CUANTOS).chain(mia().map(|_| MI_FIRMA))
}

/// Como se los guarda. El número podría cambiar en otra versión.
pub fn clave(n: usize) -> &'static str {
    TODOS.get(n).map_or(CLAVE_MIA, |d| d.0)
}

pub fn de_clave(clave: &str) -> Option<usize> {
    if clave == CLAVE_MIA {
        return mia().map(|_| MI_FIRMA);
    }
    TODOS.iter().position(|d| d.0 == clave)
}

pub fn nombres() -> Vec<String> {
    let todos = TODOS.iter().map(|d| textos::segun(d.1, d.2));
    todos.chain([textos::mi_firma()]).map(String::from).collect()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pidi_nucleo::complemento::DISENOS_MAXIMOS;

    #[test]
    fn el_motor_los_conoce_a_todos() {
        for (n, d) in TODOS.iter().enumerate() {
            assert!(Estilo::de_nombre(d.0).is_some(), "{}", d.0);
            assert_eq!(de_clave(clave(n)), Some(n));
        }
        assert_eq!(de_clave("otro"), None);
        assert_eq!(nombres().len(), DISENOS_MAXIMOS);
    }

    /// Es una sola prueba porque la firma es una sola para todo el programa.
    #[test]
    fn la_propia_esta_cuando_se_carga() {
        assert!(de_clave(clave(MI_FIRMA)).is_none() && hay().count() == CUANTOS);
        assert!(matches!(cual(MI_FIRMA).estilo, Estilo::Roseta));
        let mut t = crate::trazo::Trazos::default();
        t.empezar((10.0, 10.0), 0);
        t.seguir((200.0, 90.0), 100);
        let png = t.imagen().unwrap().png(crate::trazo::AZUL).unwrap();
        poner_mia(Some(FirmaPropia::nueva(png, Default::default()).unwrap()));
        assert_eq!(de_clave(clave(MI_FIRMA)), Some(MI_FIRMA));
        assert_eq!(hay().last(), Some(MI_FIRMA));
        assert!(matches!(cual(MI_FIRMA).estilo, Estilo::MiFirma(_)));
        poner_mia(None);
        assert_eq!(de_clave(clave(MI_FIRMA)), None);
    }
}
