//! Lee el PDF por partes, según lo pide PDFium: un archivo enorme no se carga entero en memoria.

use crate::complemento::Edicion;
use std::collections::VecDeque;
use std::ffi::{c_int, c_ulong, c_void};
use std::fs::File;
use std::io;

const BLOQUE: usize = 64 * 1024;
/// 4 MB como máximo. PDFium pide de a 512 bytes: sin esto, cada pedido iría al disco.
const BLOQUES: usize = 64;

pub struct Lector {
    pub archivo: File,
    pub largo: u64,
    pub edicion: Edicion,
    /// Número de bloque y contenido; el usado más recientemente va al final.
    guardados: VecDeque<(u64, Vec<u8>)>,
}

impl Lector {
    pub fn nuevo(archivo: File) -> io::Result<Self> {
        let datos = archivo.metadata()?;
        // En Unix una carpeta se abre como si fuera un archivo, y un dispositivo no tiene final.
        if !datos.is_file() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let edicion = Edicion::de(&datos);
        Ok(Self { archivo, largo: edicion.largo(), edicion, guardados: VecDeque::new() })
    }

    pub fn leer(&mut self, desde: u64, destino: &mut [u8]) -> io::Result<()> {
        if desde.checked_add(destino.len() as u64).is_none_or(|fin| fin > self.largo) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        // Una imagen grande va directo a su lugar.
        if destino.len() >= BLOQUE {
            return leer_en(&self.archivo, desde, destino);
        }
        let mut hecho = 0;
        while hecho < destino.len() {
            let pos = desde + hecho as u64;
            let bloque = self.bloque(pos / BLOQUE as u64)?;
            let resto = bloque.get((pos % BLOQUE as u64) as usize..).unwrap_or_default();
            if resto.is_empty() {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let n = resto.len().min(destino.len() - hecho);
            destino[hecho..hecho + n].copy_from_slice(&resto[..n]);
            hecho += n;
        }
        Ok(())
    }

    fn bloque(&mut self, numero: u64) -> io::Result<&[u8]> {
        // Lo más probable es que sirva el último.
        if self.guardados.back().is_none_or(|b| b.0 != numero) {
            let entrada = match self.guardados.iter().position(|b| b.0 == numero) {
                Some(i) => self.guardados.remove(i).unwrap(),
                None => {
                    let desde = numero * BLOQUE as u64;
                    let n = self.largo.saturating_sub(desde).min(BLOQUE as u64) as usize;
                    let mut b = match self.guardados.len() {
                        BLOQUES.. => self.guardados.pop_front().unwrap().1,
                        _ => Vec::new(),
                    };
                    b.resize(n, 0);
                    leer_en(&self.archivo, desde, &mut b)?;
                    (numero, b)
                }
            };
            self.guardados.push_back(entrada);
        }
        Ok(&self.guardados.back().unwrap().1)
    }
}

#[cfg(windows)]
pub fn leer_en(f: &File, mut desde: u64, mut destino: &mut [u8]) -> io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !destino.is_empty() {
        match f.seek_read(destino, desde)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => {
                destino = &mut destino[n..];
                desde += n as u64;
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
pub fn leer_en(f: &File, desde: u64, destino: &mut [u8]) -> io::Result<()> {
    std::os::unix::fs::FileExt::read_exact_at(f, destino, desde)
}

/// Lo que PDFium llama. `quien` es el `Lector` que se le dio al abrir.
pub extern "C" fn pedir(quien: *mut c_void, desde: c_ulong, destino: *mut u8, n: c_ulong) -> c_int {
    if destino.is_null() {
        return 0;
    }
    // SAFETY: PDFium devuelve el puntero que recibió, que vive más que el documento, y solo desde
    // el hilo que lo usa. `destino` tiene lugar para `n` bytes.
    let (lector, destino) = unsafe {
        (&mut *quien.cast::<Lector>(), std::slice::from_raw_parts_mut(destino, n as usize))
    };
    #[allow(clippy::unnecessary_cast)] // en Windows, c_ulong tiene 32 bits
    lector.leer(desde as u64, destino).is_ok().into()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn lee_igual_por_partes_que_entero() {
        let ruta = std::env::temp_dir().join(format!("pidi-lector-{}", std::process::id()));
        let datos: Vec<u8> = (0..5_000_000u32).map(|i| (i * 7 + i / 251) as u8).collect();
        std::fs::write(&ruta, &datos).unwrap();
        let mut l = Lector::nuevo(File::open(&ruta).unwrap()).unwrap();
        for (desde, n) in [(0, 512), (65_000, 1_500), (4_999_000, 1_000), (100, 300_000), (0, 9)] {
            let mut b = vec![0; n];
            l.leer(desde as u64, &mut b).unwrap();
            assert_eq!(b, datos[desde..desde + n]);
        }
        for i in 0..5_000_000 / BLOQUE {
            l.leer((i * BLOQUE) as u64, &mut [0; 8]).unwrap();
        }
        assert!(l.guardados.len() <= BLOQUES);
        assert!(l.leer(4_999_990, &mut [0; 20]).is_err());
        assert!(l.leer(u64::MAX, &mut [0; 20]).is_err());
        assert_eq!(pedir((&raw mut l).cast(), 0, std::ptr::null_mut(), 9), 0);
        std::fs::remove_file(ruta).unwrap();
    }
}
