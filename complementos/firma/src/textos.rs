//! Todo lo que dice el complemento, en español y en inglés, como Pidi.

use crate::firma::{Fallo, Intentos};
use esign_motor::firmar::Avance;
use std::sync::atomic::{AtomicBool, Ordering};

static EN_INGLES: AtomicBool = AtomicBool::new(false);

pub fn elegir_idioma(ingles: bool) {
    EN_INGLES.store(ingles, Ordering::Relaxed);
}

fn segun<T>(es: T, en: T) -> T {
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
    cambiar: "Cambiar…", "Change…";
    cambiar_lugar: "Cambiar dónde se guarda", "Change where it is saved";
    falta_pin: "Escribe el PIN de la tarjeta.", "Type the PIN of your card.";
    suelto: "Este es el complemento con el que Pidi firma. Abre un PDF con Pidi y elige «Firmar…» con el clic derecho.",
        "This is the add-on that Pidi signs with. Open a PDF with Pidi and choose “Sign…” from the right-click menu.";
    filtro: "Documentos PDF\0*.pdf\0\0", "PDF documents\0*.pdf\0\0";
}

pub fn se_guarda(nombre: &str) -> String {
    format!("{} {nombre}", segun("Se guarda como", "Saved as"))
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
            "El archivo cambió desde que lo abriste. Ábrelo de nuevo antes de firmarlo.",
            "The file changed since you opened it. Open it again before signing.",
        ),
        Fallo::Protegido => segun(
            "Este PDF está protegido, y Pidi todavía no puede firmarlo.",
            "This PDF is protected, and Pidi cannot sign it yet.",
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
            "Falta el programa de la tarjeta. Instálalo desde soportefirmadigital.com.",
            "The card software is missing. Install it from soportefirmadigital.com.",
        ),
        Fallo::SinTarjeta => segun(
            "No se detectó la tarjeta. Revisa que esté en el lector.",
            "No card detected. Check that it is in the reader.",
        ),
        Fallo::VariasTarjetas => segun(
            "Hay más de una tarjeta. Deja solo la que quieres usar.",
            "There is more than one card. Leave only the one you want to use.",
        ),
        Fallo::Lector(d) => {
            return con(
                segun(
                    "No se pudo leer la tarjeta. Revisa el lector.",
                    "The card could not be read. Check the reader.",
                ),
                d,
            );
        }
        Fallo::OtraTarjeta => segun(
            "La tarjeta cambió. Cancela y vuelve a empezar.",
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
            "El certificado de la tarjeta venció. Si no, revisa la fecha del equipo.",
            "The card certificate has expired. If not, check the date of this computer.",
        ),
        Fallo::CertificadoAnulado => {
            segun("El certificado de la tarjeta fue anulado.", "The card certificate was revoked.")
        }
        Fallo::SinCadena => segun(
            "No se pudo comprobar el certificado. Revisa la conexión a Internet. Si sigue igual, \
             actualiza el programa de la tarjeta.",
            "The certificate could not be checked. Check your Internet connection. If it still \
             fails, update the card software.",
        ),
        Fallo::SinServicio(_) => segun(
            "Un servicio oficial de Firma Digital no respondió. Revisa la conexión a Internet y prueba \
             de nuevo. No se guardó nada.",
            "An official signature service did not answer. Check your Internet connection and try \
             again. Nothing was saved.",
        ),
        Fallo::NoSeGuarda => segun(
            "No se puede guardar en esa carpeta. Elige otra con «Cambiar…».",
            "It cannot be saved in that folder. Choose another one with “Change…”.",
        ),
        Fallo::YaExiste => segun(
            "Ya existe un archivo con ese nombre. Elige otro con «Cambiar…».",
            "A file with that name already exists. Choose another one with “Change…”.",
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
