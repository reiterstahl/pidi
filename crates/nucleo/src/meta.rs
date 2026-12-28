//! PDFium sabe imprimir en Windows, y un metarchivo es para él una impresora: queda anotado, en
//! memoria, todo lo que le habría mandado.

use crate::pdfium::{Api, DIBUJAR_ANOTACIONES, DIBUJAR_PARA_IMPRIMIR, Puntero};
use std::ffi::{c_int, c_void};

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateEnhMetaFileW(
        como: Puntero,
        archivo: *const u16,
        marco: *const c_void,
        titulo: *const u16,
    ) -> Puntero;
    fn CloseEnhMetaFile(dc: Puntero) -> Puntero;
    fn GetEnhMetaFileBits(meta: Puntero, largo: u32, datos: *mut u8) -> u32;
    fn DeleteEnhMetaFile(meta: Puntero) -> c_int;
    fn GetDeviceCaps(dc: Puntero, que: c_int) -> c_int;
    fn SetGraphicsMode(dc: Puntero, modo: c_int) -> c_int;
    fn SetWorldTransform(dc: Puntero, como: *const [f32; 6]) -> c_int;
}

/// # Safety
/// `pagina` tiene que estar abierta.
pub unsafe fn dibujar(
    api: &Api,
    pagina: Puntero,
    (ancho, alto): (i32, i32),
    giro: c_int,
) -> Option<Vec<u8>> {
    let nada = std::ptr::null_mut();
    unsafe {
        let dc = CreateEnhMetaFileW(nada, nada.cast(), nada, nada.cast());
        if dc.is_null() {
            return None;
        }
        // Toma sus medidas de la pantalla, y PDFium no dibuja lo que queda afuera de ella. Con esta
        // escala entra todo; lo anotado conserva las medidas del papel.
        const ANCHO: c_int = 8;
        const ALTO: c_int = 10;
        const AVANZADO: c_int = 2;
        let entra = |que, lado| GetDeviceCaps(dc, que).max(1) as f32 / (lado as f32 + 2.0);
        let k = entra(ANCHO, ancho).min(entra(ALTO, alto)).min(1.0);
        SetGraphicsMode(dc, AVANZADO);
        SetWorldTransform(dc, &[k, 0.0, 0.0, k, 0.0, 0.0]);
        let modo = DIBUJAR_ANOTACIONES | DIBUJAR_PARA_IMPRIMIR;
        let bien = (api.FPDF_RenderPage)(dc, pagina, 0, 0, ancho, alto, giro, modo) != 0;
        let meta = CloseEnhMetaFile(dc);
        if meta.is_null() {
            return None;
        }
        let largo = if bien { GetEnhMetaFileBits(meta, 0, std::ptr::null_mut()) } else { 0 };
        let mut b = vec![0u8; largo as usize];
        let listo = largo > 0 && GetEnhMetaFileBits(meta, largo, b.as_mut_ptr()) == largo;
        DeleteEnhMetaFile(meta);
        listo.then_some(b)
    }
}
