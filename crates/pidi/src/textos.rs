//! Todo lo que Pidi dice.

use pidi_nucleo::Fallo;

pub const BIENVENIDA: (&str, &str) = ("Pidi", "Abre un PDF con Ctrl+O o arrástralo hasta aquí.");
pub const FILTRO: &str = "Documentos PDF\0*.pdf\0Todos los archivos\0*.*\0\0";
pub const SIN_VENTANA: &str = "Windows no pudo crear la ventana de Pidi.";

/// Título y explicación de un problema.
pub fn fallo(f: &Fallo, nombre: &str) -> (String, String) {
    let titulo = match f {
        Fallo::Pagina(n) => format!("No se pudo mostrar la página {}", n + 1),
        Fallo::Motor(_) => "Pidi no está completo".into(),
        _ => format!("No se pudo abrir {nombre}"),
    };
    let detalle = match f {
        Fallo::NoExiste => "El archivo no existe o cambió de lugar.".into(),
        Fallo::SinPermiso => "Windows no dio permiso para leerlo.".into(),
        Fallo::Lectura(e) => format!("Windows no pudo leerlo: {e}"),
        Fallo::Vacio => "El archivo está vacío.".into(),
        Fallo::Protegido => {
            "Está protegido con contraseña. Esta versión de Pidi todavía no puede pedirla.".into()
        }
        Fallo::CifradoDesconocido => "Usa un tipo de protección que Pidi no conoce.".into(),
        Fallo::Danado => "El archivo está dañado o no es un PDF.".into(),
        Fallo::DemasiadoGrande => "Pesa más de 4 GB, y Pidi no puede leerlo.".into(),
        Fallo::Pagina(_) => "Está dañada. Puedes seguir con las demás.".into(),
        Fallo::Motor(e) => {
            format!("No se pudo cargar pdfium.dll, que va en la misma carpeta que pidi.exe.\n\n{e}")
        }
    };
    (titulo, detalle)
}
