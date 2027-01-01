//! Funciones de Windows que se cargan recién al usarlas, para no demorar la primera página.

use crate::textos;
use std::ffi::{OsString, c_void};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::core::{BOOL, Error, HSTRING, PCSTR, PCWSTR, PWSTR, Result, s, w};

pub type Funcion = unsafe extern "system" fn() -> isize;

pub fn funcion(dll: PCWSTR, nombre: PCSTR) -> Result<Funcion> {
    unsafe {
        // Solo desde System32: una DLL plantada junto a los documentos no se carga nunca.
        let dll = LoadLibraryExW(dll, None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        GetProcAddress(dll, nombre).ok_or_else(Error::from_thread)
    }
}

/// Se la pasa a Windows, que la abre con el programa que corresponda.
pub fn abrir_direccion(hwnd: HWND, direccion: &str) -> Result<()> {
    type F = unsafe extern "system" fn(HWND, PCWSTR, PCWSTR, PCWSTR, PCWSTR, i32) -> isize;
    const MOSTRAR: i32 = 1; // SW_SHOWNORMAL
    let (nada, direccion) = (PCWSTR::null(), HSTRING::from(direccion));
    let resultado = unsafe {
        let f = funcion(w!("shell32.dll"), s!("ShellExecuteW"))?;
        let f = std::mem::transmute::<Funcion, F>(f);
        f(hwnd, w!("open"), PCWSTR(direccion.as_ptr()), nada, nada, MOSTRAR)
    };
    // Hasta 32 es un error; desde ahí, solo significa que salió bien.
    if resultado > 32 { Ok(()) } else { Err(Error::from_thread()) }
}

/// Con qué estilo dibuja Windows las barras de desplazamiento de un control.
pub fn vestir(hwnd: HWND, oscuro: bool) {
    type F = unsafe extern "system" fn(HWND, PCWSTR, PCWSTR) -> i32;
    let estilo = if oscuro { w!("DarkMode_Explorer") } else { w!("Explorer") };
    if let Ok(f) = funcion(w!("uxtheme.dll"), s!("SetWindowTheme")) {
        unsafe { std::mem::transmute::<Funcion, F>(f)(hwnd, estilo, PCWSTR::null()) };
    }
}

pub fn aceptar_arrastre(hwnd: HWND) {
    type F = unsafe extern "system" fn(HWND, BOOL);
    if let Ok(f) = funcion(w!("shell32.dll"), s!("DragAcceptFiles")) {
        unsafe { std::mem::transmute::<Funcion, F>(f)(hwnd, true.into()) }
    }
}

/// Primera ruta de lo que se soltó sobre la ventana.
pub fn archivo_soltado(hdrop: *mut c_void) -> Option<PathBuf> {
    type Consultar = unsafe extern "system" fn(*mut c_void, u32, *mut u16, u32) -> u32;
    type Terminar = unsafe extern "system" fn(*mut c_void);
    unsafe {
        let consultar: Consultar =
            std::mem::transmute(funcion(w!("shell32.dll"), s!("DragQueryFileW")).ok()?);
        let terminar: Terminar =
            std::mem::transmute(funcion(w!("shell32.dll"), s!("DragFinish")).ok()?);
        let largo = consultar(hdrop, 0, std::ptr::null_mut(), 0);
        let mut ruta = vec![0u16; largo as usize + 1];
        let n = consultar(hdrop, 0, ruta.as_mut_ptr(), ruta.len() as u32) as usize;
        terminar(hdrop);
        (n > 0).then(|| OsString::from_wide(&ruta[..n]).into())
    }
}

/// Diálogo de Windows para elegir un documento. `None` si se cancela.
pub fn elegir_archivo(hwnd: HWND) -> Option<PathBuf> {
    preguntar(hwnd, s!("GetOpenFileNameW"), OFN_FILEMUSTEXIST, "", PCWSTR::null())
}

/// Dónde guardar una copia, con ese nombre para empezar. La carpeta es la última que se usó.
pub fn elegir_destino(hwnd: HWND, nombre: &str) -> Option<PathBuf> {
    let titulo = HSTRING::from(textos::guardar_como());
    preguntar(hwnd, s!("GetSaveFileNameW"), OFN_NOREADONLYRETURN, nombre, PCWSTR(titulo.as_ptr()))
}

fn preguntar(
    hwnd: HWND,
    cual: PCSTR,
    modo: OPEN_FILENAME_FLAGS,
    nombre: &str,
    titulo: PCWSTR,
) -> Option<PathBuf> {
    type F = unsafe extern "system" fn(*mut OPENFILENAMEW) -> BOOL;
    let filtro: Vec<u16> = textos::filtro().encode_utf16().collect();
    let mut ruta: Vec<u16> = nombre.encode_utf16().collect();
    ruta.resize(32 * 1024, 0);
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        lpstrTitle: titulo,
        lpstrDefExt: w!("pdf"),
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | modo,
        ..Default::default()
    };
    unsafe {
        let f: F = std::mem::transmute(funcion(w!("comdlg32.dll"), cual).ok()?);
        if !f(&mut o).as_bool() {
            return None;
        }
    }
    let n = ruta.iter().position(|&c| c == 0)?;
    Some(OsString::from_wide(&ruta[..n]).into())
}
