//! Si Pidi vino de la Microsoft Store. Ahí vive en un paquete: Windows lo actualiza, lo que anota en
//! el registro es solo suyo, y al desinstalarlo se borra todo lo que guardó.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// El nombre de familia del paquete. `None` con el instalador o la versión portable.
pub fn familia() -> Option<&'static str> {
    static FAMILIA: OnceLock<Option<String>> = OnceLock::new();
    FAMILIA.get_or_init(leer).as_deref()
}

fn leer() -> Option<String> {
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn GetCurrentPackageFamilyName(largo: *mut u32, nombre: *mut u16) -> i32;
    }
    // PACKAGE_FAMILY_NAME_MAX_LENGTH es 64, más el cero del final.
    let (mut b, mut largo) = ([0u16; 65], 65u32);
    // SAFETY: `largo` dice cuánto entra en `b`, y vuelve con lo que se escribió, contando el cero.
    let r = unsafe { GetCurrentPackageFamilyName(&mut largo, b.as_mut_ptr()) };
    let nombre = b.get(..(largo as usize).checked_sub(1)?)?;
    (r == 0).then(|| String::from_utf16_lossy(nombre))
}

/// Con qué nombre conoce Windows a Pidi. «Pidi» es el `Id` que dice `tienda/AppxManifest.xml`.
pub fn aplicacion() -> Option<String> {
    familia().map(|f| format!("{f}!Pidi"))
}

/// Donde guardar lo que tenga que ver otro programa, como el Agente GAUDI. Si se escribe en el resto de
/// AppData, Windows lo desvía a un lugar que los demás no miran.
pub fn carpeta(appdata: &Path) -> Option<PathBuf> {
    familia().map(|f| appdata.join("Packages").join(f).join("LocalState"))
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn sin_paquete() {
        assert_eq!(super::familia(), None);
        assert_eq!(super::carpeta("x".as_ref()), None);
    }
}
