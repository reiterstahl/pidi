//! Todo lo que Pidi dice, en español y en inglés. Cada ventana averigua el idioma de su sistema.

use crate::Fallo;
use crate::complemento::Medio;
use crate::firmas::{Dictamen, Estado, Vigencia};
use std::sync::atomic::{AtomicBool, Ordering};

static EN_INGLES: AtomicBool = AtomicBool::new(false);

pub fn elegir_idioma(ingles: bool) {
    EN_INGLES.store(ingles, Ordering::Relaxed);
}

/// El que corresponda al idioma elegido.
pub fn segun<T>(es: T, en: T) -> T {
    if EN_INGLES.load(Ordering::Relaxed) { en } else { es }
}

macro_rules! frases {
    ($($nombre:ident: $es:literal, $en:literal;)*) => {
        $(pub fn $nombre() -> &'static str { segun($es, $en) })*
    };
}

frases! {
    filtro: "Documentos PDF\0*.pdf\0Todos los archivos\0*.*\0\0",
        "PDF documents\0*.pdf\0All files\0*.*\0\0";
    sin_ventana: "Windows no pudo crear la ventana de Pidi.",
        "Windows could not create the Pidi window.";

    menu_abrir: "Abrir…\tCtrl+O", "Open…\tCtrl+O";
    menu_guardar: "Guardar como…\tCtrl+S", "Save as…\tCtrl+S";
    menu_imprimir: "Imprimir…\tP", "Print…\tP";
    menu_buscar: "Buscar…\tB", "Find…\tF";
    menu_marcadores: "Marcadores\tM", "Bookmarks\tB";
    marcadores: "Marcadores", "Bookmarks";
    sin_titulo: "(sin título)", "(untitled)";
    menu_firmar: "Firmar…\tF", "Sign…\tS";
    menu_copiar: "Copiar\tCtrl+C", "Copy\tCtrl+C";
    menu_todo: "Seleccionar todo\tCtrl+A", "Select all\tCtrl+A";
    menu_suave: "Desplazamiento suave", "Smooth scrolling";
    menu_efecto: "Efecto de apertura", "Opening effect";
    menu_firma_digital: "Firma digital de Costa Rica", "Costa Rica digital signature";
    menu_predeterminado: "Abrir siempre los PDF con Pidi…", "Always open PDFs with Pidi…";
    menu_cerrar: "Cerrar\tCtrl+W", "Close\tCtrl+W";
    sin_tienda: "No se pudo abrir la Microsoft Store.", "Could not open the Microsoft Store.";
    ver_si_hay_nueva: "Ver si hay una nueva", "Check for a newer one";
    no_se_abrio: "No se pudo abrir el enlace.", "Could not open the link.";
    ver_la_firma: "Ver la firma", "View the signature";
    sena_sin_firma: "Esta seña es solo un dibujo. El documento no tiene ninguna firma digital.",
        "This is only a drawing. The document has no digital signature.";
    sin_navegador: "No se pudo abrir el navegador.", "Could not open the browser.";

    no_imprimible: "Quien hizo este documento no permite imprimirlo.",
        "The author of this document does not allow printing.";
    no_se_imprimio: "No se pudo imprimir. Revisá que la impresora esté encendida y volvé a intentarlo.",
        "Printing failed. Check that the printer is on and try again.";
    cambio_al_imprimir: "El archivo cambió desde que lo abriste, así que no se imprimió. Volvé a abrirlo para ver cómo quedó.",
        "The file changed since you opened it, so it was not printed. Open it again to see how it looks now.";
    guardar_como: "Guardar una copia", "Save a copy";
    ya_existe: "Ya existe un archivo con ese nombre. Elegí otro nombre u otra carpeta.",
        "A file with that name already exists. Choose another name or another folder.";
    cambio_al_guardar: "El archivo cambió desde que lo abriste, así que no se guardó la copia. Volvé a abrirlo para ver cómo quedó.",
        "The file changed since you opened it, so the copy was not saved. Open it again to see how it looks now.";
    no_se_guardo: "No se pudo guardar la copia. Revisá que haya espacio y que la carpeta permita guardar, o elegí otra.",
        "The copy could not be saved. Check that there is enough space and that the folder allows saving, or choose another one.";
    no_copiable: "Quien hizo este documento no permite copiar su texto.",
        "The author of this document does not allow copying its text.";
    demasiado_para_copiar: "Es demasiado texto para copiarlo de una vez. Elegí una parte.",
        "That is too much text to copy at once. Select a part of it.";
    no_se_copio: "No se pudo copiar: otro programa está usando el portapapeles.",
        "Copying failed: another program is using the clipboard.";

    firmar: "Firmar", "Sign";
    sin_firmador: "El complemento que firma se cerró. Probá de nuevo.",
        "The signing add-on closed. Try again.";
    firmar_aqui: "Firmar aquí", "Sign here";
    mas_opciones: "Más opciones…", "More options…";
    elegido: "elegido", "selected";
    tu_firma: "Tu firma de puño y letra", "Your own handwriting";
    como_se_carga: "Dibujala, subí una imagen o escribila.", "Draw it, upload an image or type it.";
    crear_firma: "Crear mi firma…", "Create my signature…";
    cambiar_firma: "Cambiarla…", "Change it…";
    reintentar: "Reintentar", "Try again";
    cancelar: "Cancelar", "Cancel";
    cerrar: "Cerrar", "Close";

    comprobando: "Comprobando la firma…", "Checking the signature…";
    entrar: "Abrir", "Open";
    buscando: "Buscando…", "Searching…";
    sin_resultados: "Sin resultados", "No results";
    sin_texto: "Sin texto", "No text";
    el_archivo: "el archivo", "the file";
}

/// Las letras que cambian con el idioma: cada una es la inicial de lo que hace.
pub struct Letras {
    pub buscar: u8,
    pub marcadores: u8,
    pub firmar: u8,
}

pub fn letras() -> Letras {
    segun(
        Letras { buscar: b'B', marcadores: b'M', firmar: b'F' },
        Letras { buscar: b'F', marcadores: b'B', firmar: b'S' },
    )
}

/// Lo que se le pasa al complemento con `--idioma`.
pub fn idioma() -> &'static str {
    segun("es", "en")
}

/// La página que dice si hay una versión nueva. La de Pidi va después del «#»: el navegador no se la
/// manda a nadie.
pub fn pagina_version() -> &'static str {
    segun(
        concat!("https://pidi.centeran.com/es/version/#", env!("CARGO_PKG_VERSION")),
        concat!("https://pidi.centeran.com/version/#", env!("CARGO_PKG_VERSION")),
    )
}

/// Va debajo del logo. La misma frase que Zas.
pub fn bienvenida() -> &'static str {
    segun("Soltá un PDF acá, o hacé clic para elegirlo", "Drop a PDF here, or click to choose one")
}

/// En el orden del menú.
pub fn presentaciones() -> [&'static str; 4] {
    segun(
        ["Hoja a hoja", "Hojas continuas", "Dos hojas", "Dos hojas continuas"],
        ["Page by page", "Continuous pages", "Two pages", "Two continuous pages"],
    )
}

pub fn de_cuantas(paginas: usize) -> String {
    format!("{} {paginas}", segun("de", "of"))
}

/// Por cuál va una búsqueda, contando desde uno. Si se dejó de contar, hay más.
pub fn hallazgo(cual: usize, total: usize, mas: bool) -> String {
    let mas = if mas { "+" } else { "" };
    format!("{cual} {} {total}{mas}", segun("de", "of"))
}

/// A dónde lleva un enlace de adentro del documento.
pub fn ir_a_pagina(numero: usize) -> String {
    format!("{} {numero}", segun("Ir a la página", "Go to page"))
}

/// Lo que pide la contraseña. `mala` si la que se dio no abrió el documento.
pub fn pedir_clave(mala: bool) -> (&'static str, &'static str) {
    let titulo = segun("Este documento tiene contraseña", "This document has a password");
    let detalle = if mala {
        segun("Esa no es. Probá de nuevo.", "That is not the right one. Try again.")
    } else {
        segun("Escribila para abrirlo.", "Type it to open the document.")
    };
    (titulo, detalle)
}

/// Mientras el complemento averigua quién firma.
pub fn averiguando(m: Medio) -> &'static str {
    match m {
        Medio::Tarjeta => segun("Buscando la tarjeta…", "Looking for the card…"),
        Medio::Telefono => segun("Preparando el aviso…", "Preparing the stamp…"),
    }
}

/// Lo que dice la franja mientras se elige dónde va la firma: lo principal y un detalle.
pub fn coloca_tu_firma() -> (&'static str, &'static str) {
    segun(
        ("Colocá tu firma", "Arrastrala a su lugar."),
        ("Place your signature", "Drag it where it goes."),
    )
}

/// Y mientras falta lo que hace la persona en otro lado.
pub fn esperando(m: Medio) -> (&'static str, &'static str) {
    match m {
        Medio::Tarjeta => segun(
            ("Escribí el PIN de tu tarjeta", "En la otra ventana."),
            ("Type the PIN of your card", "In the other window."),
        ),
        // Con la tarjeta puesta, el agente la usa en vez del teléfono.
        Medio::Telefono => segun(
            (
                "Aprobá la firma en tu teléfono",
                "Pidi sigue solo cuando GAUDI termine. Si tu tarjeta está conectada, sacala.",
            ),
            (
                "Approve the signature on your phone",
                "Pidi continues when GAUDI finishes. If your card is connected, remove it.",
            ),
        ),
    }
}

/// Con qué se puede firmar.
pub fn medio(m: Medio) -> &'static str {
    match m {
        Medio::Tarjeta => segun("Tarjeta", "Card"),
        Medio::Telefono => segun("Teléfono", "Phone"),
    }
}

pub fn diseno(nombre: &str) -> String {
    segun("Diseño {}", "{} style").replace("{}", nombre)
}

/// En el menú, cuando firmaron varios.
pub fn certificado_de(quien: &str) -> String {
    let quien =
        if quien.is_empty() { segun("alguien sin nombre", "someone unnamed") } else { quien };
    segun(format!("Certificado de {quien}"), format!("Certificate of {quien}"))
}

/// En el menú, cuando faltan. Dice adónde lleva.
pub fn instalar_certificados() -> &'static str {
    segun(
        "Cómo instalar los certificados de Costa Rica (soportefirmadigital.com)",
        "How to install Costa Rica's certificates (soportefirmadigital.com)",
    )
}

/// La página oficial de soporte de la firma digital de Costa Rica.
pub fn pagina_certificados() -> &'static str {
    segun("https://www.soportefirmadigital.com/", "https://www.soportefirmadigital.com/en")
}

/// Lo que dice la franja: lo principal y un detalle. Solo afirma lo que Pidi comprobó.
pub fn firma(d: &Dictamen, consultando: bool) -> (String, String) {
    let y = segun("y", "and");
    let quienes = match d.quienes.as_slice() {
        [] => segun("alguien", "someone").into(),
        [uno] => uno.clone(),
        [antes @ .., otro] if antes.len() < 3 => format!("{} {y} {otro}", antes.join(", ")),
        todos => format!("{} {}", todos.len(), segun("personas", "people")),
    };
    let por = format!("{} {quienes}", segun("Firmado por", "Signed by"));
    let dice = format!("{} {quienes}", segun("Dice estar firmado por", "Claims to be signed by"));
    let suelto = |es: &str, en: &str| segun(es, en).to_string();
    match d.estado {
        Estado::Valida if consultando => (
            por,
            suelto(
                "Confirmando que el certificado siga vigente…",
                "Confirming that the certificate is still valid…",
            ),
        ),
        Estado::Valida => {
            let (sin_cambios, varios) = match d.quienes.as_slice() {
                [_, .., ultimo] => {
                    let desde = segun("Sin cambios desde la firma de", "Unchanged since signed by");
                    (format!("{desde} {ultimo}"), true)
                }
                _ => (suelto("Sin cambios", "Unchanged"), false),
            };
            let certificado = match (d.vigencia, varios) {
                (Vigencia::Confirmada, false) => segun("Certificado vigente", "Valid certificate"),
                (Vigencia::Confirmada, true) => {
                    segun("Certificados vigentes", "Valid certificates")
                }
                (Vigencia::AlFirmar, false) => {
                    segun("Certificado vigente al firmar", "Certificate valid when signed")
                }
                (Vigencia::AlFirmar, true) => {
                    segun("Certificados vigentes al firmar", "Certificates valid when signed")
                }
                (Vigencia::SinConfirmar, _) => {
                    segun("No se pudo confirmar en línea", "Could not be confirmed online")
                }
            };
            (por, format!("{sin_cambios} · {certificado}"))
        }
        Estado::Agregados => (
            por,
            suelto(
                "Después se le agregó algo al archivo",
                "Something was added to the file afterwards",
            ),
        ),
        Estado::Vencida => (por, suelto("El certificado ya venció", "The certificate has expired")),
        Estado::FaltaAutoridad => (
            dice,
            suelto(
                "Faltan los certificados de Costa Rica en esta computadora",
                "Costa Rica's certificates are missing on this computer",
            ),
        ),
        Estado::SinConfianza => {
            (dice, suelto("Windows no puede confirmarlo", "Windows cannot confirm it"))
        }
        Estado::NoComprobable => (
            suelto(
                "Tiene una firma que Pidi no puede comprobar",
                "It has a signature that Pidi cannot check",
            ),
            String::new(),
        ),
        Estado::Revocada => (
            segun(
                format!("El certificado de {quienes} fue anulado"),
                format!("The certificate of {quienes} was revoked"),
            ),
            suelto("No confíes en esta firma", "Do not trust this signature"),
        ),
        Estado::Alterada => (
            suelto(
                "El documento cambió después de firmarse",
                "The document was changed after signing",
            ),
            segun(
                format!("La firma de {quienes} ya no es válida"),
                format!("The signature of {quienes} is no longer valid"),
            ),
        ),
    }
}

/// `n` se cuenta desde cero.
pub fn pagina_mala(n: usize) -> String {
    let n = n + 1;
    segun(format!("No se pudo mostrar la página {n}"), format!("Page {n} could not be shown"))
}

/// Título y explicación de un problema.
pub fn fallo(f: &Fallo, nombre: &str) -> (String, String) {
    let titulo = match f {
        Fallo::Pagina(n) => pagina_mala(*n),
        Fallo::Motor(_) => segun("Pidi no está completo", "Pidi is incomplete").into(),
        _ => segun(format!("No se pudo abrir {nombre}"), format!("Could not open {nombre}")),
    };
    let detalle = match f {
        Fallo::NoExiste => segun(
            "El archivo no existe o cambió de lugar.",
            "The file does not exist or was moved.",
        ),
        Fallo::SinPermiso => {
            if cfg!(target_os = "macos") {
                segun("macOS no dio permiso para leerlo.", "macOS did not allow reading it.")
            } else {
                segun("Windows no dio permiso para leerlo.", "Windows did not allow reading it.")
            }
        }
        Fallo::Lectura(e) => {
            let que = if cfg!(target_os = "macos") {
                segun("macOS no pudo leerlo", "Read error")
            } else {
                segun("Windows no pudo leerlo", "Read error")
            };
            return (titulo, format!("{que}: {e}"));
        }
        Fallo::Vacio => segun("El archivo está vacío.", "The file is empty."),
        Fallo::Protegido => pedir_clave(false).0,
        Fallo::CifradoDesconocido => segun(
            "Usa un tipo de protección que Pidi no conoce.",
            "It uses a kind of protection that Pidi does not know.",
        ),
        Fallo::Danado => {
            segun("El archivo está dañado o no es un PDF.", "The file is damaged or is not a PDF.")
        }
        Fallo::DemasiadoGrande => segun(
            "Pesa más de 4 GB, y Pidi no puede leerlo.",
            "It is larger than 4 GB, and Pidi cannot read it.",
        ),
        Fallo::Pagina(_) => segun(
            "Está dañada. Podés seguir con las demás.",
            "It is damaged. You can continue with the others.",
        ),
        Fallo::Motor(e) => {
            let que = if cfg!(target_os = "macos") {
                segun(
                    "Le falta una parte. Volvé a bajar Pidi y copialo entero a Aplicaciones.",
                    "A part is missing. Download Pidi again and copy all of it to Applications.",
                )
            } else {
                segun(
                    "No se pudo cargar pdfium.dll, que va en la misma carpeta que pidi.exe.",
                    "Could not load pdfium.dll, which belongs in the same folder as pidi.exe.",
                )
            };
            return (titulo, format!("{que}\n\n{e}"));
        }
    };
    (titulo, detalle.into())
}

/// Lo que leen los lectores de pantalla y lo que se ve en cada botón.
pub fn botones() -> Botones {
    segun(
        Botones {
            abrir: ("Abrir PDF", "Abrir"),
            guardar: ("Guardar una copia", "Guardar"),
            buscar: ("Buscar en el documento", "Buscar"),
            anterior: "Página anterior",
            siguiente: "Página siguiente",
            alejar: "Alejar",
            acercar: "Acercar",
            ancho: ("Ajustar al ancho", "Ancho"),
            pagina: ("Ver la página entera", "Página"),
            resultado_anterior: "Resultado anterior",
            resultado_siguiente: "Resultado siguiente",
            cerrar_busqueda: "Cerrar la búsqueda",
            marcadores: ("Marcadores del documento", "Marcadores"),
            cerrar_marcadores: "Cerrar los marcadores",
        },
        Botones {
            abrir: ("Open PDF", "Open"),
            guardar: ("Save a copy", "Save"),
            buscar: ("Find in document", "Find"),
            anterior: "Previous page",
            siguiente: "Next page",
            alejar: "Zoom out",
            acercar: "Zoom in",
            ancho: ("Fit to width", "Width"),
            pagina: ("Show the whole page", "Page"),
            resultado_anterior: "Previous result",
            resultado_siguiente: "Next result",
            cerrar_busqueda: "Close find",
            marcadores: ("Document bookmarks", "Bookmarks"),
            cerrar_marcadores: "Close bookmarks",
        },
    )
}

pub struct Botones {
    pub abrir: (&'static str, &'static str),
    pub guardar: (&'static str, &'static str),
    pub buscar: (&'static str, &'static str),
    pub anterior: &'static str,
    pub siguiente: &'static str,
    pub alejar: &'static str,
    pub acercar: &'static str,
    pub ancho: (&'static str, &'static str),
    pub pagina: (&'static str, &'static str),
    pub resultado_anterior: &'static str,
    pub resultado_siguiente: &'static str,
    pub cerrar_busqueda: &'static str,
    pub marcadores: (&'static str, &'static str),
    pub cerrar_marcadores: &'static str,
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_menu_dice_la_letra_que_vale() {
        for (idioma, ingles) in [("es", false), ("en", true)] {
            elegir_idioma(ingles);
            let l = letras();
            for (texto, letra) in [
                (menu_buscar(), l.buscar),
                (menu_marcadores(), l.marcadores),
                (menu_firmar(), l.firmar),
            ] {
                assert_eq!(texto.split_once('\t').unwrap().1.as_bytes(), [letra], "{texto}");
                assert_eq!(texto.as_bytes()[0], letra, "{texto}: no es su inicial");
            }
            // La P es de imprimir en los dos.
            let mut todas = vec![l.buscar, l.marcadores, l.firmar, b'P'];
            todas.sort();
            todas.dedup();
            assert_eq!(todas.len(), 4, "{idioma}: dos cosas con la misma letra");
        }
        elegir_idioma(false);
    }
}
