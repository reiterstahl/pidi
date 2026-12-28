//! Marcas internas con reloj monotónico. Apagadas no guardan nada: cuestan leer un booleano.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static ENCENDIDO: AtomicBool = AtomicBool::new(false);
static MARCAS: Mutex<Vec<(&str, Instant)>> = Mutex::new(Vec::new());

pub fn encender() {
    ENCENDIDO.store(true, Ordering::Relaxed);
}

pub fn encendido() -> bool {
    ENCENDIDO.load(Ordering::Relaxed)
}

/// Solo cuenta la primera vez de cada marca: interesa la primera página.
pub fn marcar(nombre: &'static str) {
    marcar_en(nombre, None);
}

/// Con la hora tomada antes, cuando recién después se sabe si hay que anotarla.
pub fn marcar_en(nombre: &'static str, momento: Option<Instant>) {
    if encendido() {
        let momento = momento.unwrap_or_else(Instant::now);
        let mut m = MARCAS.lock().unwrap();
        if m.iter().all(|(n, _)| *n != nombre) {
            m.push((nombre, momento));
        }
    }
}

/// Las marcas en orden, como milisegundos desde `origen`.
pub fn desde(origen: Instant) -> Vec<(&'static str, f64)> {
    let mut m = MARCAS.lock().unwrap().clone();
    m.sort_by_key(|(_, t)| *t);
    let ms = |t: Instant| match t.checked_duration_since(origen) {
        Some(d) => d.as_secs_f64() * 1e3,
        None => -(origen - t).as_secs_f64() * 1e3,
    };
    m.into_iter().map(|(n, t)| (n, ms(t))).collect()
}

/// Hace cuánto fue cada marca, para contárselo a otro proceso.
pub fn hace() -> Vec<(&'static str, Duration)> {
    let ahora = Instant::now();
    MARCAS.lock().unwrap().iter().map(|(n, t)| (*n, ahora.saturating_duration_since(*t))).collect()
}
