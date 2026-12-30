//! Si los PDF se abren con Pidi. Windows no deja que un programa se elija a sí mismo: lo más que se
//! puede es llevar a la persona a donde se elige.

use crate::dinamico::{abrir_direccion, funcion};
use pidi_nucleo::tienda;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::*;
use windows::core::{HRESULT, PCWSTR, PWSTR, s, w};

/// Si hay algo por ofrecer: Pidi está instalado y los PDF se abren con otro.
pub fn falta() -> bool {
    match tienda::aplicacion() {
        // El nombre de la clase lo inventa Windows: se compara el del programa.
        Some(pidi) => lector(ASSOCSTR_APPID).is_none_or(|l| l != pidi),
        None => instalado() && lector(ASSOCSTR_PROGID).is_some_and(|l| l != "Pidi.PDF"),
    }
}

/// La versión portable no está en la lista de Windows.
fn instalado() -> bool {
    let lista = w!("Software\\RegisteredApplications");
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, lista, w!("Pidi"), RRF_RT_REG_SZ, None, None, None)
    };
    r.is_ok()
}

const ASSOCSTR_PROGID: i32 = 20;
const ASSOCSTR_APPID: i32 = 21;

/// Con qué se abren hoy los PDF.
fn lector(dato: i32) -> Option<String> {
    type F = unsafe extern "system" fn(u32, i32, PCWSTR, PCWSTR, PWSTR, *mut u32) -> HRESULT;
    let (mut b, mut n) = ([0u16; 260], 260u32);
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("shlwapi.dll"), s!("AssocQueryStringW")).ok()?);
        f(0, dato, w!(".pdf"), PCWSTR::null(), PWSTR(b.as_mut_ptr()), &mut n).ok().ok()?;
    }
    let largo = b.iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&b[..largo]))
}

/// Abre la Configuración de Windows. La 11 tiene una página para cada programa; la 10 muestra la
/// lista general.
pub fn elegir(hwnd: HWND) {
    let pagina = match tienda::aplicacion() {
        Some(pidi) => format!("registeredAUMID={}", pidi.replace('!', "%21")),
        None => "registeredAppUser=Pidi".into(),
    };
    _ = abrir_direccion(hwnd, &format!("ms-settings:defaultapps?{pagina}"));
}
