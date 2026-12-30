//! Con qué servicios se trabaja. El programa que se publica usa siempre los oficiales; solo la
//! compilación de pruebas, con `--features pruebas`, puede apuntar a una autoridad y una tarjeta de
//! mentira.

use esign_motor::pki::Cert;
use esign_motor::red::Red;
use esign_motor::{R, RAIZ_NACIONAL, TSA_SINPE};
use std::path::{Path, PathBuf};

#[cfg(feature = "pruebas")]
fn de_prueba(nombre: &str) -> Option<String> {
    std::env::var(format!("PIDI_PRUEBA_{nombre}")).ok()
}

#[cfg(not(feature = "pruebas"))]
fn de_prueba(_: &str) -> Option<String> {
    None
}

pub fn modulo() -> Option<PathBuf> {
    de_prueba("MODULO").map(PathBuf::from)
}

pub fn tsa() -> String {
    de_prueba("TSA").unwrap_or_else(|| TSA_SINPE.into())
}

/// Lo que Pidi guarda en este equipo, y no viaja a otros con la cuenta de Windows.
fn carpeta() -> PathBuf {
    let casa = || std::env::home_dir().unwrap_or_default().join("AppData").join("Local");
    let appdata = std::env::var_os("LOCALAPPDATA").map_or_else(casa, PathBuf::from);
    #[cfg(windows)]
    if let Some(c) = pidi_nucleo::tienda::carpeta(&appdata) {
        return c;
    }
    appdata.join("Pidi")
}

/// Donde quedan las copias mientras se aprueban en el teléfono.
pub fn carpeta_gaudi() -> PathBuf {
    de_prueba("GAUDI").map_or_else(|| carpeta().join("GAUDI"), PathBuf::from)
}

/// Donde queda la firma manuscrita.
pub fn carpeta_firma() -> PathBuf {
    carpeta().join("Firma")
}

/// Le entrega el archivo al Agente GAUDI. El de mentira mira la carpeta por su cuenta.
pub fn iniciar_gaudi(archivo: &Path) -> bool {
    match de_prueba("GAUDI") {
        Some(carpeta) => !Path::new(&carpeta).join("cerrado").exists(),
        None => esign_motor::sistema::iniciar_gaudi(archivo),
    }
}

pub fn red() -> Red {
    Red::nueva(de_prueba("TSA").is_some())
}

pub fn raices() -> R<Vec<Cert>> {
    Ok(vec![match de_prueba("RAIZ") {
        Some(ruta) => Cert::leer(&std::fs::read(ruta)?)?,
        None => Cert::leer(RAIZ_NACIONAL)?,
    }])
}
