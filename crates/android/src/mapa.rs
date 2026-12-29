//! Los dibujos del núcleo, llevados a los mapas de bits de Android.

use jni::Env;
use jni::objects::JObject;
use pidi_nucleo::Mapa;
use std::ffi::{c_int, c_void};

#[repr(C)]
#[derive(Default)]
struct Datos {
    ancho: u32,
    alto: u32,
    /// Bytes de una fila a la otra.
    fila: u32,
    formato: i32,
    marcas: u32,
}

const RGBA_8888: i32 = 1;

#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AndroidBitmap_getInfo(env: *mut c_void, mapa: *mut c_void, datos: *mut Datos) -> c_int;
    fn AndroidBitmap_lockPixels(env: *mut c_void, mapa: *mut c_void, p: *mut *mut c_void) -> c_int;
    fn AndroidBitmap_unlockPixels(env: *mut c_void, mapa: *mut c_void) -> c_int;
}

/// Copia unos píxeles BGRX a un mapa de Android que mide lo mismo. Devuelve si pudo.
pub fn copiar(env: &Env, destino: &JObject, ancho: usize, alto: usize, pixeles: &[u8]) -> bool {
    let (env, destino) = (env.get_raw().cast::<c_void>(), destino.as_raw().cast::<c_void>());
    let mut d = Datos::default();
    // SAFETY: los dos punteros los acaba de entregar Android para esta llamada.
    if unsafe { AndroidBitmap_getInfo(env, destino, &mut d) } != 0
        || (d.ancho as usize, d.alto as usize, d.formato) != (ancho, alto, RGBA_8888)
        || (d.fila as usize) < ancho * 4
        || pixeles.len() < ancho * alto * 4
        || pixeles.is_empty()
    {
        return false;
    }
    let mut p = std::ptr::null_mut();
    if unsafe { AndroidBitmap_lockPixels(env, destino, &mut p) } != 0 || p.is_null() {
        return false;
    }
    for (y, de) in pixeles.chunks_exact(ancho * 4).take(alto).enumerate() {
        // SAFETY: el mapa mide `alto` filas de `fila` bytes, y está quieto hasta que se lo suelte.
        let a = unsafe {
            std::slice::from_raw_parts_mut(p.cast::<u8>().add(y * d.fila as usize), ancho * 4)
        };
        for (a, de) in a.as_chunks_mut::<4>().0.iter_mut().zip(de.as_chunks::<4>().0) {
            *a = [de[2], de[1], de[0], 0xFF];
        }
    }
    unsafe { AndroidBitmap_unlockPixels(env, destino) };
    true
}

pub fn copiar_mapa(env: &Env, destino: &JObject, m: &Mapa) -> bool {
    copiar(env, destino, m.ancho, m.alto, &m.pixeles)
}
