//! Dejar texto en el portapapeles.

use pidi_nucleo::formato::{Copiado, para_windows};
use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::core::{Error, Result, w};

const CF_UNICODETEXT: u32 = 13;

pub fn poner(hwnd: HWND, c: &Copiado) -> Result<()> {
    let letras = c.texto.encode_utf16().filter(|c| *c != 0).chain([0]);
    let letras: Vec<u8> = letras.flat_map(u16::to_le_bytes).collect();
    // Otro programa puede tenerlo abierto un instante.
    let mut intentos = 0;
    while let Err(e) = unsafe { OpenClipboard(Some(hwnd)) } {
        intentos += 1;
        if intentos == 15 {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let r = unsafe {
        EmptyClipboard().and_then(|()| {
            // Quien pega elige lo primero que entiende: con formato, y si no, el texto.
            let html = RegisterClipboardFormatW(w!("HTML Format"));
            if !c.html.is_empty() && html != 0 {
                // El texto solo ya sirve: sin el formato se copia igual.
                _ = entregar(html, &[&para_windows(&c.html)[..], &[0]].concat());
            }
            entregar(CF_UNICODETEXT, &letras)
        })
    };
    unsafe { _ = CloseClipboard() };
    r
}

/// # Safety
/// El portapapeles tiene que estar abierto.
unsafe fn entregar(formato: u32, bytes: &[u8]) -> Result<()> {
    unsafe {
        let m = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let destino = GlobalLock(m).cast::<u8>();
        if destino.is_null() {
            _ = GlobalFree(Some(m));
            return Err(Error::from_thread());
        }
        // SAFETY: `m` mide justo eso.
        destino.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
        _ = GlobalUnlock(m);
        if let Err(e) = SetClipboardData(formato, Some(HANDLE(m.0))) {
            // Si lo hubiera aceptado, la memoria sería de Windows.
            _ = GlobalFree(Some(m));
            return Err(e);
        }
        Ok(())
    }
}
