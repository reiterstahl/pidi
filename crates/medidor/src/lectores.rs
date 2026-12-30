//! Qué lectores hay en este equipo y cómo se abre cada uno.

use std::path::{Path, PathBuf};
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::*;

#[derive(Clone)]
pub struct Lector {
    pub nombre: String,
    pub exe: PathBuf,
    /// Tal como van en la línea de comandos, con sus comillas.
    pub args: String,
    /// Arranca aparte aunque ya haya otra ventana suya abierta.
    pub aparte: bool,
}

/// Una página entera por vez, como abre Pidi.
const SUMATRA: &str = "-view \"single page\" -zoom \"fit page\"";

/// Carpetas de instalación habituales, relativas a Archivos de programa o a AppData\Local.
const CONOCIDOS: [(&str, &[&str], &str); 5] = [
    ("SumatraPDF", &["SumatraPDF\\SumatraPDF.exe"], SUMATRA),
    (
        "Adobe Acrobat",
        &[
            "Adobe\\Acrobat DC\\Acrobat\\Acrobat.exe",
            "Adobe\\Acrobat Reader DC\\Reader\\AcroRd32.exe",
        ],
        "",
    ),
    (
        "Foxit",
        &[
            "Foxit Software\\Foxit PDF Reader\\FoxitPDFReader.exe",
            "Foxit Software\\Foxit Reader\\FoxitReader.exe",
        ],
        "",
    ),
    ("PDF-XChange", &["Tracker Software\\PDF Editor\\PDFXEdit.exe"], ""),
    ("Edge", &["Microsoft\\Edge\\Application\\msedge.exe"], ""),
];

pub fn encontrar(carpeta: &Path) -> Vec<Lector> {
    let nuevo = |nombre: &str, exe: PathBuf, args: &str| Lector {
        nombre: nombre.into(),
        exe,
        args: args.into(),
        aparte: false,
    };
    let mut lista = Vec::new();
    let pidi = carpeta.join("pidi.exe");
    if pidi.exists() {
        // Sin mirar las preferencias de quien usa el equipo.
        lista.push(nuevo("Pidi", pidi, "--de-fabrica"));
    }
    // Un SumatraPDF portable puesto en esta carpeta.
    let aca = std::fs::read_dir(carpeta).into_iter().flatten().flatten().map(|e| e.path());
    lista.extend(
        aca.filter(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.starts_with("sumatrapdf") && n.ends_with(".exe")
        })
        .map(|p| nuevo("SumatraPDF portable", p, SUMATRA)),
    );
    let raices: Vec<PathBuf> = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
        .collect();
    for (nombre, rutas, args) in CONOCIDOS {
        let hallado =
            raices.iter().flat_map(|r| rutas.iter().map(move |p| r.join(p))).find(|p| p.exists());
        if let Some(exe) = hallado {
            let mut l = nuevo(nombre, exe, args);
            if nombre == "Edge" {
                // Casi siempre está abierto: se mide con un perfil propio, sin tocar el del usuario.
                let perfil = std::env::temp_dir().join("pidi-medidor-edge");
                l.args = format!(
                    "--user-data-dir=\"{}\" --no-first-run --no-default-browser-check",
                    perfil.display()
                );
                l.aparte = true;
            }
            lista.push(l);
        }
    }
    lista
}

/// Un lector ya abierto recibiría el documento en su ventana y falsearía la medición.
pub fn ya_abierto(exe: &Path) -> bool {
    !procesos(exe).is_empty()
}

/// Los que están corriendo con ese nombre de archivo.
pub fn procesos(exe: &Path) -> Vec<u32> {
    let Some(nombre) = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()) else {
        return Vec::new();
    };
    let mut hallados = Vec::new();
    unsafe {
        let Ok(foto) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return hallados };
        let mut p =
            PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut sigue = Process32FirstW(foto, &mut p).is_ok();
        while sigue {
            let fin = p.szExeFile.iter().position(|&c| c == 0).unwrap_or(p.szExeFile.len());
            if String::from_utf16_lossy(&p.szExeFile[..fin]).to_lowercase() == nombre {
                hallados.push(p.th32ProcessID);
            }
            sigue = Process32NextW(foto, &mut p).is_ok();
        }
        _ = CloseHandle(foto);
    }
    hallados
}
