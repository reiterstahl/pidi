//! Lo que Pidi recuerda entre una vez y otra, en `HKCU\\Software\\Pidi`.

use pidi_nucleo::vista::Presentacion;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

const CLAVE: PCWSTR = w!("Software\\Pidi");
const PRESENTACION: PCWSTR = w!("Presentacion");

pub fn presentacion() -> Presentacion {
    let (mut v, mut largo) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            CLAVE,
            PRESENTACION,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut largo),
        )
    };
    let v = if r.is_ok() { v } else { 0 };
    Presentacion { continua: v & 1 != 0, doble: v & 2 != 0 }
}

pub fn guardar_presentacion(p: Presentacion) {
    let v = p.continua as u32 | (p.doble as u32) << 1;
    unsafe {
        _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            CLAVE,
            PRESENTACION,
            REG_DWORD.0,
            Some((&raw const v).cast()),
            4,
        );
    }
}
