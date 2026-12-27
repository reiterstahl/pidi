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

/// Donde quedan las copias mientras se aprueban en el teléfono.
pub fn carpeta_gaudi() -> PathBuf {
    de_prueba("GAUDI").map_or_else(
        || {
            let casa = || std::env::home_dir().unwrap_or_default().join("AppData").join("Local");
            let datos = std::env::var_os("LOCALAPPDATA").map_or_else(casa, PathBuf::from);
            datos.join("Pidi").join("GAUDI")
        },
        PathBuf::from,
    )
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
