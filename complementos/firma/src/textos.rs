//! Todo lo que dice el complemento, en español y en inglés, como Pidi.

use crate::firma::{Fallo, Intentos};
use esign_motor::firmar::Avance;
use std::sync::atomic::{AtomicBool, Ordering};

static EN_INGLES: AtomicBool = AtomicBool::new(false);

pub fn elegir_idioma(ingles: bool) {
    EN_INGLES.store(ingles, Ordering::Relaxed);
}

pub(crate) fn segun<T>(es: T, en: T) -> T {
    if EN_INGLES.load(Ordering::Relaxed) { en } else { es }
}

macro_rules! frases {
    ($($nombre:ident: $es:literal, $en:literal;)*) => {
        $(pub fn $nombre() -> &'static str { segun($es, $en) })*
    };
}

frases! {
    titulo: "Firmar", "Sign";
    pin: "PIN de la tarjeta", "Card PIN";
    firmar: "Firmar", "Sign";
    cancelar: "Cancelar", "Cancel";
    cambiar: "Guardar en…", "Save in…";
    cambiar_lugar: "Cambiar dónde se guarda", "Change where it is saved";
    numero: "Tu número de identificación", "Your ID number";
    quien_firma: "Tu nombre completo", "Your full name";
    con_el_numero: "Pidi toma tu nombre de la firma digital que haya en este equipo.",
        "Pidi takes your name from the digital signature found on this computer.";
    falta_nombre: "Este equipo no tiene tu firma digital. Escribí tu nombre como aparece en ella; solo hace falta esta vez.",
        "Your digital signature is not on this computer. Type your name as it appears in it; only needed this time.";
    revisa_numero: "Revisá el número de identificación.", "Check the ID number.";
    revisa_nombre: "Escribí tu nombre y tus apellidos.", "Type your first and last names.";
    otro_nombre: "Falta un paso: aprobala otra vez", "One more step: approve it again";
    continuar: "Continuar", "Continue";
    mis_datos: "Mis datos…", "My details…";
    aprueba: "Aprobá la firma en tu teléfono", "Approve the signature on your phone";
    preparando: "Preparando la copia…", "Preparing the copy…";
    esperando: "Pidi sigue solo cuando GAUDI termine. Si la tarjeta está conectada, sacala: GAUDI la usaría en vez del teléfono.",
        "Pidi continues on its own when GAUDI finishes. If your card is connected, remove it: GAUDI would use it instead of the phone.";
    abre_gaudi: "Abrí el Agente GAUDI", "Open the GAUDI Agent";
    no_guardada: "La copia no se guardó", "The copy was not saved";
    no_enviado: "No se pudo preparar la copia", "The copy could not be prepared";
    enviar_otra_vez: "Enviar otra vez", "Send again";
    elegir_copia: "Ya la firmé…", "Already signed…";
    elegir_copia_firmada: "Elegí la copia que firmó GAUDI", "Choose the copy signed by GAUDI";
    falta_pin: "Escribí el PIN de la tarjeta.", "Type the PIN of your card.";
    suelto: "Este es el complemento con el que Pidi firma. Abrí un PDF con Pidi y elegí «Firmar…» con el clic derecho.",
        "This is the add-on that Pidi signs with. Open a PDF with Pidi and choose “Sign…” from the right-click menu.";
    mi_firma: "Mi firma", "My signature";
    dibujarla: "Dibujar", "Draw";
    subirla: "Subir una imagen", "Upload an image";
    escribirla: "Escribir", "Type";
    firma_aca: "Firmá acá con el ratón, el lápiz o el dedo", "Sign here with the mouse, pen or finger";
    que_imagen: "Una foto o un escaneo de tu firma, en PNG o JPG, sobre papel blanco",
        "A photo or scan of your signature, PNG or JPG, on white paper";
    escribi_tu_nombre: "Escribí tu nombre abajo", "Type your name below";
    deshacer: "Deshacer", "Undo";
    borrar: "Borrar", "Clear";
    azul: "Azul", "Blue";
    negro: "Negro", "Black";
    elegir_imagen: "Elegir imagen…", "Choose image…";
    otra_letra: "Otra letra", "Other style";
    asi_queda: "Así va a quedar", "How it will look";
    lugar: "Dónde va", "Position";
    arriba: "Arriba", "Above";
    al_lado: "Al lado", "Beside";
    tamano: "Tamaño", "Size";
    quitarla: "Quitar mi firma", "Remove";
    guardar: "Guardar", "Save";
    solo_aca: "Queda solo en este equipo. Los datos del aviso los pone siempre tu firma digital.",
        "It stays on this computer only. The details always come from your digital signature.";
    no_se_guardo_firma: "No se pudo guardar tu firma.", "Your signature could not be saved.";
    no_se_quito_firma: "No se pudo quitar tu firma.", "Your signature could not be removed.";
    filtro_imagenes: "Imágenes\0*.png;*.jpg;*.jpeg\0\0", "Images\0*.png;*.jpg;*.jpeg\0\0";
    filtro: "Documentos PDF\0*.pdf\0\0", "PDF documents\0*.pdf\0\0";
}

/// Por qué no sirve una imagen. El motor lo dice en español.
pub fn imagen_mala(dice: &str) -> String {
    let en = match dice {
        _ if dice.contains("15 MB") => "The image is larger than 15 MB.",
        _ if dice.contains("megapíxeles") => {
            "The image is too large. Use one under 40 megapixels."
        }
        _ if dice.contains("nítida") => {
            "The image is too small. Use one of at least 800 × 200 px."
        }
        _ if dice.contains("No se encontró") => {
            "No signature was found in the image. Use a white or transparent background."
        }
        _ if dice.contains("muy poco") => "The signature is too small. Make it larger.",
        _ => "The image could not be read. Choose a PNG or JPG.",
    };
    segun(dice, en).into()
}

pub fn se_guarda(nombre: &str) -> String {
    format!("{} {nombre}", segun("Se guarda como", "Saved as"))
}

/// Con la ruta entera: si es una carpeta temporal, se nota a tiempo.
pub fn en_la_carpeta(carpeta: &str) -> String {
    format!("{} {carpeta}", segun("en", "in"))
}

/// Cuando no se pudo entregar la copia: hay que elegirla a mano.
pub fn sin_agente(copia: &str) -> String {
    let que = segun(
        "No se pudo abrir solo. Revisá que esté instalado, y elegí en él la copia que se muestra en la carpeta:",
        "It could not be opened. Check that it is installed, and choose in it the copy shown in the folder:",
    );
    format!("{que} {copia}")
}

pub fn intentos(i: Intentos) -> &'static str {
    match i {
        Intentos::Todos => "",
        Intentos::Menos => {
            segun("Ya hubo un PIN incorrecto antes.", "There was a wrong PIN before.")
        }
        Intentos::Uno => segun(
            "Queda un solo intento: si el PIN está mal, la tarjeta se bloquea.",
            "One attempt left: if the PIN is wrong, the card locks.",
        ),
    }
}

/// `None` mientras se usa la tarjeta.
pub fn avance(a: Option<Avance>) -> &'static str {
    match a {
        None => segun("Firmando. No saques la tarjeta…", "Signing. Do not remove the card…"),
        Some(Avance::Sello) => segun("Pidiendo el sello de tiempo…", "Requesting the timestamp…"),
        Some(Avance::Validacion) => segun(
            "Guardando los datos para comprobarla después…",
            "Saving the data to check it later…",
        ),
    }
}

/// Firmó, pero con el nombre de su certificado, que no es el que decía el aviso.
pub fn corregido(nombre: &str) -> String {
    segun(
        "En tu firma digital te llamás {}, y el aviso tiene que decir lo mismo. Pidi ya lo corrigió: \
         enviala otra vez y aprobala en tu teléfono.",
        "Your digital signature says {}, and the stamp has to match. Pidi already corrected it: send it \
         again and approve it on your phone.",
    )
    .replace("{}", nombre)
}

pub fn firmas_como(nombre: &str) -> String {
    segun("Vas a firmar como {}.", "You will sign as {}.").replace("{}", nombre)
}

pub fn fallo(f: &Fallo) -> String {
    let con = |que: &str, detalle: &str| match detalle {
        "" => que.to_string(),
        d => format!("{que} ({d})"),
    };
    let fijo = match f {
        Fallo::NoSeLee => segun(
            "No se pudo leer el archivo. Quizá cambió de lugar.",
            "The file could not be read. It may have been moved.",
        ),
        Fallo::Cambio => segun(
            "El archivo cambió desde que lo abriste. Abrilo de nuevo antes de firmarlo.",
            "The file changed since you opened it. Open it again before signing.",
        ),
        Fallo::Protegido => segun(
            "Este PDF está protegido de una forma que Pidi no puede firmar.",
            "This PDF is protected in a way that Pidi cannot sign.",
        ),
        Fallo::NoPermite => segun(
            "Quien protegió este PDF no permite firmarlo. Pedile una copia que sí lo permita.",
            "Whoever protected this PDF does not allow signing it. Ask them for a copy that does.",
        ),
        Fallo::ConClave => segun(
            "Este PDF tiene contraseña, y con el teléfono no se puede firmar. Usá la tarjeta.",
            "This PDF has a password, and it cannot be signed with the phone. Use the card.",
        ),
        Fallo::NoAdmite => segun(
            "Quien certificó este PDF no permite agregarle otra firma.",
            "Whoever certified this PDF does not allow another signature.",
        ),
        Fallo::PdfRaro(d) => {
            return con(
                segun(
                    "Este PDF tiene un problema interno y no se puede firmar.",
                    "This PDF has an internal problem and cannot be signed.",
                ),
                d,
            );
        }
        Fallo::SinControlador => segun(
            "Falta el programa de la tarjeta. Instalalo desde soportefirmadigital.com.",
            "The card software is missing. Install it from soportefirmadigital.com.",
        ),
        Fallo::SinTarjeta => segun(
            "No se detectó la tarjeta. Revisá que esté en el lector.",
            "No card detected. Check that it is in the reader.",
        ),
        Fallo::VariasTarjetas => segun(
            "Hay más de una tarjeta. Dejá solo la que querés usar.",
            "There is more than one card. Leave only the one you want to use.",
        ),
        Fallo::Lector(d) => {
            return con(
                segun(
                    "No se pudo leer la tarjeta. Revisá el lector.",
                    "The card could not be read. Check the reader.",
                ),
                d,
            );
        }
        Fallo::OtraTarjeta => segun(
            "La tarjeta cambió. Cancelá y volvé a empezar.",
            "The card changed. Cancel and start again.",
        ),
        Fallo::PinMal => segun("El PIN es incorrecto.", "The PIN is wrong."),
        Fallo::PinBloqueado => {
            segun("El PIN de la tarjeta está bloqueado.", "The PIN of this card is locked.")
        }
        Fallo::PinVencido => {
            segun("El PIN de la tarjeta venció.", "The PIN of this card has expired.")
        }
        Fallo::CertificadoVencido => segun(
            "Tu certificado de firma venció. Si no, revisá la fecha del equipo.",
            "Your signing certificate has expired. If not, check the date of this computer.",
        ),
        Fallo::CertificadoAnulado => {
            segun("Tu certificado de firma fue anulado.", "Your signing certificate was revoked.")
        }
        Fallo::YaFirmado => segun(
            "Este PDF ya está firmado, y con el teléfono no se le puede agregar otra firma. Usá la \
             tarjeta.",
            "This PDF is already signed, and the phone cannot add another signature. Use the card.",
        ),
        Fallo::OtraPersona => segun(
            "La firma es de otra persona, o tus datos no son iguales a los de tu firma digital. \
             Corregilos en «Mis datos…».",
            "Someone else signed, or your details do not match your digital signature. Fix them in \
             “My details…”.",
        ),
        Fallo::OtroNombre(nombre) => return corregido(nombre),
        Fallo::CopiaCambiada(d) => {
            return con(
                segun(
                    "Lo que devolvió GAUDI no es igual a lo que se le envió.",
                    "What GAUDI returned does not match what was sent.",
                ),
                d,
            );
        }
        Fallo::NoVale(d) => {
            return con(
                segun(
                    "No se pudo comprobar la firma que hizo GAUDI.",
                    "The signature made by GAUDI could not be checked.",
                ),
                d,
            );
        }
        Fallo::SinFirma => {
            segun("Ese archivo todavía no está firmado.", "That file is not signed yet.")
        }
        Fallo::SinCadena => segun(
            "No se pudo comprobar el certificado. Revisá la conexión a Internet. Si sigue igual, \
             actualizá el programa de la tarjeta.",
            "The certificate could not be checked. Check your Internet connection. If it still \
             fails, update the card software.",
        ),
        Fallo::SinServicio(_) => segun(
            "Un servicio oficial de Firma Digital no respondió. Revisá la conexión a Internet y probá \
             de nuevo. No se guardó nada.",
            "An official signature service did not answer. Check your Internet connection and try \
             again. Nothing was saved.",
        ),
        Fallo::NoSeGuarda => segun(
            "No se puede guardar en esa carpeta. Elegí otra con «Guardar en…».",
            "It cannot be saved in that folder. Choose another one with “Save in…”.",
        ),
        Fallo::YaExiste => segun(
            "Ya existe un archivo con ese nombre. Elegí otro con «Guardar en…».",
            "A file with that name already exists. Choose another one with “Save in…”.",
        ),
        Fallo::Otro(d) => {
            return con(
                segun(
                    "No se pudo firmar. No se guardó nada.",
                    "Signing failed. Nothing was saved.",
                ),
                d,
            );
        }
    };
    fijo.into()
}
