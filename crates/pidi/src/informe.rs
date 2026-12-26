//! Escribe las marcas de `--tiempos`. Nunca incluye la ruta ni el contenido del documento.

use pidi_nucleo::tiempos;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// Cuándo creó Windows este proceso, en el reloj monotónico.
fn creacion() -> Instant {
    let [mut creado, mut x, mut y, mut z] = [FILETIME::default(); 4];
    let entero = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    unsafe {
        _ = GetProcessTimes(GetCurrentProcess(), &mut creado, &mut x, &mut y, &mut z);
        let pasado = entero(GetSystemTimePreciseAsFileTime()).saturating_sub(entero(creado));
        let ahora = Instant::now();
        ahora.checked_sub(Duration::from_nanos(pasado * 100)).unwrap_or(ahora)
    }
}

/// Agrega una línea JSON.
pub fn anotar(archivo: &Path, (ancho, alto): (i32, i32), ppp: u32) -> std::io::Result<()> {
    let marcas: Vec<String> =
        tiempos::desde(creacion()).iter().map(|(n, ms)| format!("\"{n}\":{ms:.2}")).collect();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(archivo)?;
    writeln!(
        f,
        "{{\"pidi\":\"{}\",\"pagina_px\":[{ancho},{alto}],\"ppp\":{ppp},\"marcas_ms\":{{{}}}}}",
        env!("CARGO_PKG_VERSION"),
        marcas.join(",")
    )
}
