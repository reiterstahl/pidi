//! Lo que el complemento recuerda entre una vez y otra, en `HKCU\Software\Pidi\Firma`. El PIN, nunca.

use esign_motor::persona::Persona;
use pidi_firma::{disenos, telefono};
use pidi_nucleo::complemento::Medio;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

const CLAVE: PCWSTR = w!("Software\\Pidi\\Firma");

pub fn medio() -> Medio {
    texto(w!("Medio")).and_then(|m| m.parse().ok()).unwrap_or_default()
}

pub fn guardar_medio(m: Medio) {
    anotar(w!("Medio"), m.nombre());
}

/// El último diseño que se eligió.
pub fn diseno() -> usize {
    texto(w!("Diseno")).and_then(|d| disenos::de_clave(&d)).unwrap_or_default()
}

pub fn guardar_diseno(n: usize) {
    anotar(w!("Diseno"), disenos::clave(n));
}

/// Quien firma con el teléfono.
pub fn persona() -> Option<Persona> {
    let numero = texto(w!("Identificacion"))?;
    telefono::persona(&texto(w!("Nombre"))?, &texto(w!("Tipo"))?, &numero)
}

pub fn guardar_persona(p: &Persona) {
    anotar(w!("Nombre"), &p.nombre);
    anotar(w!("Tipo"), &p.tipo);
    anotar(w!("Identificacion"), &p.identificacion);
}

fn texto(nombre: PCWSTR) -> Option<String> {
    let mut b = [0u16; 512];
    let mut largo = size_of_val(&b) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            CLAVE,
            nombre,
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut largo),
        )
    };
    let n = b.iter().position(|&c| c == 0)?;
    r.is_ok().then(|| String::from_utf16_lossy(&b[..n]))
}

fn anotar(nombre: PCWSTR, valor: &str) {
    let v = HSTRING::from(valor);
    // Con el cero del final.
    let largo = (v.len() as u32 + 1) * 2;
    unsafe {
        let dato = Some(v.as_ptr().cast());
        _ = RegSetKeyValueW(HKEY_CURRENT_USER, CLAVE, nombre, REG_SZ.0, dato, largo);
    }
}
