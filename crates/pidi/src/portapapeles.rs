//! Dejar texto en el portapapeles.

use std::time::Duration;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::core::{Error, Result};

const CF_UNICODETEXT: u32 = 13;

pub fn poner(hwnd: HWND, texto: &str) -> Result<()> {
    let letras: Vec<u16> = texto.encode_utf16().filter(|c| *c != 0).chain([0]).collect();
    // Otro programa puede tenerlo abierto un instante.
    let mut intentos = 0;
    while let Err(e) = unsafe { OpenClipboard(Some(hwnd)) } {
        intentos += 1;
        if intentos == 15 {
            return Err(e);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let r = unsafe { entregar(&letras) };
    unsafe { _ = CloseClipboard() };
    r
}

/// # Safety
/// El portapapeles tiene que estar abierto.
unsafe fn entregar(letras: &[u16]) -> Result<()> {
    unsafe {
        EmptyClipboard()?;
        let m = GlobalAlloc(GMEM_MOVEABLE, size_of_val(letras))?;
        let destino = GlobalLock(m).cast::<u16>();
        if destino.is_null() {
            _ = GlobalFree(Some(m));
            return Err(Error::from_thread());
        }
        // SAFETY: `m` mide justo eso.
        destino.copy_from_nonoverlapping(letras.as_ptr(), letras.len());
        _ = GlobalUnlock(m);
        if let Err(e) = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(m.0))) {
            // Si lo hubiera aceptado, la memoria sería de Windows.
            _ = GlobalFree(Some(m));
            return Err(e);
        }
        Ok(())
    }
}
