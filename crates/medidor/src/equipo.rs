//! En qué equipo se midió y con qué versión de cada lector.

use std::fmt::Write as _;
use std::path::Path;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::core::{HSTRING, w};

fn del_registro(clave: &str, valor: &str) -> String {
    let (mut dato, mut bytes) = ([0u16; 256], 512u32);
    unsafe {
        _ = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &HSTRING::from(clave),
            &HSTRING::from(valor),
            RRF_RT_REG_SZ,
            None,
            Some(dato.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
    }
    let fin = dato.iter().position(|&c| c == 0).unwrap_or(0);
    String::from_utf16_lossy(&dato[..fin]).trim().to_string()
}

pub fn version(exe: &Path) -> Option<String> {
    let ruta = HSTRING::from(exe.as_os_str());
    unsafe {
        let largo = GetFileVersionInfoSizeW(&ruta, None);
        let mut b = vec![0u8; largo as usize];
        GetFileVersionInfoW(&ruta, None, largo, b.as_mut_ptr().cast()).ok()?;
        let (mut p, mut n) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(b.as_ptr().cast(), w!("\\"), &mut p, &mut n).as_bool() || p.is_null() {
            return None;
        }
        // SAFETY: la raíz del recurso es un VS_FIXEDFILEINFO, dentro de `b`.
        let i = p.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        let (a, b) = (i.dwFileVersionMS, i.dwFileVersionLS);
        Some(format!("{}.{}.{}.{}", a >> 16, a & 0xFFFF, b >> 16, b & 0xFFFF))
    }
}

pub fn describir() -> String {
    let mut modo = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    unsafe { _ = EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut modo) };
    let mut t = String::new();
    _ = writeln!(
        t,
        "- Procesador: {} ({} hilos)\n- Pantalla: {}×{} a {} Hz, escala {} %\n- Windows: compilación {}",
        del_registro("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0", "ProcessorNameString"),
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        modo.dmPelsWidth,
        modo.dmPelsHeight,
        modo.dmDisplayFrequency,
        unsafe { GetDpiForSystem() } * 100 / 96,
        del_registro("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", "CurrentBuild"),
    );
    t
}
