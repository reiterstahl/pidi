//! Todo lo que Pidi dice.

use pidi_nucleo::Fallo;
use pidi_nucleo::firmas::{Dictamen, Estado, Vigencia};

pub const BIENVENIDA: (&str, &str) = ("Pidi", "Abre un PDF con Ctrl+O o arrástralo hasta aquí.");
pub const FILTRO: &str = "Documentos PDF\0*.pdf\0Todos los archivos\0*.*\0\0";
pub const SIN_VENTANA: &str = "Windows no pudo crear la ventana de Pidi.";

pub const MENU_ABRIR: &str = "Abrir…\tCtrl+O";
pub const MENU_IMPRIMIR: &str = "Imprimir…\tP";
pub const MENU_CERRAR: &str = "Cerrar\tCtrl+W";
pub const PRESENTACIONES: [&str; 4] =
    ["Hoja a hoja", "Hojas continuas", "Dos hojas", "Dos hojas continuas"];

pub const MENU_SUAVE: &str = "Desplazamiento suave";
pub const MENU_EFECTO: &str = "Efecto de apertura";

pub const NO_IMPRIMIBLE: &str = "Quien hizo este documento no permite imprimirlo.";
pub const NO_SE_IMPRIMIO: &str =
    "No se pudo imprimir. Revisa que la impresora esté encendida y vuelve a intentarlo.";

pub const COMPROBANDO: &str = "Comprobando la firma…";

/// En el menú, cuando firmaron varios.
pub fn certificado_de(quien: &str) -> String {
    format!("Certificado de {}", if quien.is_empty() { "alguien sin nombre" } else { quien })
}

/// Lo que dice la franja: lo principal y un detalle. Solo afirma lo que Pidi comprobó.
pub fn firma(d: &Dictamen, consultando: bool) -> (String, String) {
    let quienes = match d.quienes.as_slice() {
        [] => "alguien".into(),
        [uno] => uno.clone(),
        [antes @ .., otro] if antes.len() < 3 => format!("{} y {otro}", antes.join(", ")),
        todos => format!("{} personas", todos.len()),
    };
    let por = format!("Firmado por {quienes}");
    match d.estado {
        Estado::Valida if consultando => {
            (por, "Confirmando que el certificado siga vigente…".into())
        }
        Estado::Valida => {
            let (sin_cambios, varios) = match d.quienes.as_slice() {
                [_, .., ultimo] => (format!("Sin cambios desde la firma de {ultimo}"), true),
                _ => ("Sin cambios".into(), false),
            };
            let certificado = match (d.vigencia, varios) {
                (Vigencia::Confirmada, false) => "Certificado vigente",
                (Vigencia::Confirmada, true) => "Certificados vigentes",
                (Vigencia::AlFirmar, false) => "Certificado vigente al firmar",
                (Vigencia::AlFirmar, true) => "Certificados vigentes al firmar",
                (Vigencia::SinConfirmar, _) => "No se pudo confirmar en línea",
            };
            (por, format!("{sin_cambios} · {certificado}"))
        }
        Estado::Agregados => (por, "Después se le agregó algo al archivo".into()),
        Estado::Vencida => (por, "El certificado ya venció".into()),
        Estado::SinConfianza => {
            (format!("Dice estar firmado por {quienes}"), "Windows no puede confirmarlo".into())
        }
        Estado::NoComprobable => {
            ("Tiene una firma que Pidi no puede comprobar".into(), String::new())
        }
        Estado::Revocada => {
            (format!("El certificado de {quienes} fue anulado"), "No confíes en esta firma".into())
        }
        Estado::Alterada => (
            "El documento cambió después de firmarse".into(),
            format!("La firma de {quienes} ya no es válida"),
        ),
    }
}

/// `n` se cuenta desde cero.
pub fn pagina_mala(n: usize) -> String {
    format!("No se pudo mostrar la página {}", n + 1)
}

/// Título y explicación de un problema.
pub fn fallo(f: &Fallo, nombre: &str) -> (String, String) {
    let titulo = match f {
        Fallo::Pagina(n) => pagina_mala(*n),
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
