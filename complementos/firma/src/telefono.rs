//! Firmar con el teléfono. El Agente GAUDI, del Banco Central, firma archivos: se le entrega una copia
//! con el aviso ya dibujado, la persona aprueba en su teléfono, y lo que devuelve se comprueba antes de
//! guardarlo.

use crate::firma::{Documento, Fallo, a_salvo, se_puede_guardar};
use crate::{mundo, nombres};
use esign_motor::aviso::Diseno;
use esign_motor::gaudi::{self, Pedido, Respuesta};
use esign_motor::pagina::{Pagina, Recuadro};
use esign_motor::pdf::Pdf;
use esign_motor::persona::Persona;
use esign_motor::sistema::{self, Copia};
use esign_motor::{R, ahora};
use pidi_nucleo::complemento::Sitio;
use std::path::{Path, PathBuf};

/// Los documentos con que se identifica quien tiene firma digital.
pub const TIPOS: [&str; 3] = ["Cédula", "DIMEX", "DIDI"];

pub const CEDULA: &str = TIPOS[0];

fn digitos(texto: &str) -> String {
    texto.chars().filter(char::is_ascii_digit).collect()
}

/// En el certificado, la cédula lleva un cero de más: 01-0123-0456.
fn sobra_un_cero(digitos: &str) -> bool {
    digitos.len() > 9 && digitos.starts_with('0')
}

/// Un número a medio escribir, con la forma de su documento: la cédula, siempre 1-2345-6789.
pub fn con_forma(tipo: &str, texto: &str) -> String {
    let mut n = digitos(texto);
    if tipo != CEDULA {
        n.truncate(12);
        return n;
    }
    if sobra_un_cero(&n) {
        n.remove(0);
    }
    n.truncate(9);
    for guion in [5, 1] {
        if n.len() > guion {
            n.insert(guion, '-');
        }
    }
    n
}

/// Dónde queda el cursor después de darle forma: detrás de los mismos dígitos que tenía antes.
pub fn cursor(tipo: &str, antes: &str, posicion: usize) -> usize {
    let despues = con_forma(tipo, antes);
    let previos = digitos(&antes.chars().take(posicion).collect::<String>()).len();
    let quita = tipo == CEDULA && sobra_un_cero(&digitos(antes));
    let Some(ultimo) = previos.saturating_sub(quita.into()).checked_sub(1) else { return 0 };
    let mut cifras = despues.bytes().enumerate().filter(|(_, b)| b.is_ascii_digit());
    cifras.nth(ultimo).map_or(despues.len(), |(i, _)| i + 1)
}

/// El número tal como va en el aviso. `None` si no puede ser.
pub fn identificacion(tipo: &str, numero: &str) -> Option<String> {
    if numero.chars().any(|c| !c.is_ascii_digit() && c != '-' && !c.is_whitespace()) {
        return None;
    }
    let d = digitos(numero);
    if tipo != CEDULA {
        return (10..=12).contains(&d.len()).then_some(d);
    }
    let n = con_forma(tipo, &d);
    let entera = d.len() - usize::from(sobra_un_cero(&d)) == 9;
    (entera && !n.starts_with('0')).then_some(n)
}

/// Lo que escribió la persona, ordenado. `None` si falta algo o el número no puede ser.
pub fn persona(nombre: &str, tipo: &str, numero: &str) -> Option<Persona> {
    let nombre = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    let tipo = TIPOS.into_iter().find(|t| *t == tipo)?;
    let identificacion = identificacion(tipo, numero)?;
    let bien = nombre.contains(' ') && !nombre.chars().any(char::is_control);
    bien.then(|| Persona { nombre, identificacion, tipo: tipo.into() })
}

/// El aviso cambiaría lo que ya está firmado: con el teléfono no se puede agregar otra firma. Tampoco
/// firmar uno con contraseña, porque la copia se le entrega al agente, que tendría que abrirla.
pub fn admite(d: &Documento) -> Result<(), Fallo> {
    a_salvo(|| match d.pdf() {
        Ok(pdf) if pdf.esta_cifrado() => Err(Fallo::ConClave),
        Ok(pdf) if esign_motor::firmar::tiene_firmas(&pdf) => Err(Fallo::YaFirmado),
        Ok(_) => Ok(()),
        Err(e) => Err(Fallo::de(&*e)),
    })
}

/// Lo que mide cada página, en puntos, como se la ve.
pub fn medidas(d: &Documento) -> Result<Vec<(f64, f64)>, Fallo> {
    let medir = || -> R<_> {
        let pdf = d.pdf()?;
        let cuantas = pdf.doc.page_iter().count();
        (0..cuantas).map(|n| Ok(Pagina::leer(&pdf, n)?.medidas())).collect()
    };
    a_salvo(|| medir().map_err(|e| Fallo::de(&*e)))
}

/// Lo que se le entrega a GAUDI: el documento con el aviso ya dibujado.
pub fn armar(d: &Documento, persona: &Persona, diseno: &Diseno, s: Sitio) -> R<Vec<u8>> {
    let pdf = Pdf::abrir(d.contenido.clone())?;
    let medidas = Pagina::leer(&pdf, s.pagina)?.medidas();
    let recuadro =
        Recuadro::ubicar(diseno.formato, s.x.into(), s.y.into(), s.escala.into(), medidas);
    let pedido = Pedido {
        pagina: s.pagina,
        recuadro,
        diseno,
        persona,
        // GAUDI toca las etiquetas de accesibilidad después de firmar, y Acrobat lo toma como un
        // cambio en el documento.
        sin_etiquetas: pdf.doc.catalog()?.has(b"StructTreeRoot"),
        instante: ahora(),
    };
    gaudi::preparar(&d.contenido, &pedido)
}

/// Comprueba lo que devolvió GAUDI. Contesta quién firmó, con el nombre que dice su certificado, y a qué
/// hora; o `None` si todavía no está firmado.
pub fn comprobar(
    preparado: &[u8],
    contenido: &[u8],
    persona: &Persona,
) -> Result<Option<(Persona, u64)>, Fallo> {
    a_salvo(|| {
        let oficial = || {
            let nombre = nombres::en_el_pdf(contenido, persona)?;
            Some(Persona { nombre, ..persona.clone() })
        };
        let raices = mundo::raices().map_err(|e| Fallo::de(&*e))?;
        match gaudi::verificar(preparado, contenido, persona, &raices) {
            Ok(Respuesta::Pendiente(_)) => Ok(None),
            Ok(Respuesta::Firmada(f)) => {
                Ok(Some((oficial().unwrap_or_else(|| persona.clone()), f.hora)))
            }
            Err(e) => Err(match (Fallo::de_gaudi(&*e), oficial()) {
                // Firmó quien tenía que firmar, pero se llama de otra manera.
                (Fallo::OtraPersona, Some(p)) => Fallo::OtroNombre(p.nombre),
                (f, _) => f,
            }),
        }
    })
}

/// Una copia que espera la aprobación.
pub struct Solicitud {
    preparado: Vec<u8>,
    copia: Copia,
    persona: Persona,
}

/// Prepara la copia, en una carpeta de Pidi. Si algo falla no queda nada.
pub fn preparar(
    d: &Documento,
    persona: &Persona,
    diseno: &Diseno,
    s: Sitio,
    destino: &Path,
) -> Result<Solicitud, Fallo> {
    se_puede_guardar(destino)?;
    let preparar = || -> R<Solicitud> {
        let preparado = armar(d, persona, diseno, s)?;
        let nombre = |id: &str| format!("para-gaudi-{id}.pdf");
        let copia = Copia::crear(&mundo::carpeta_gaudi(), &preparado, Some(&d.ruta), nombre)?;
        Ok(Solicitud { preparado, copia, persona: persona.clone() })
    };
    a_salvo(|| preparar().map_err(|e| Fallo::de(&*e)))
}

/// Las copias que quedaron de otras veces, si ya pasó un día.
pub fn limpiar() {
    sistema::limpiar_copias(&mundo::carpeta_gaudi());
}

impl Solicitud {
    /// Se la entrega al agente. Si no se pudo, la muestra en su carpeta y devuelve `false`.
    pub fn enviar(&self) -> bool {
        mundo::iniciar_gaudi(&self.copia.archivo)
    }

    pub fn archivo(&self) -> &Path {
        &self.copia.archivo
    }

    /// Busca la copia firmada, y si está bien la guarda en `destino`. Devuelve quién firmó, con el nombre
    /// que dice su certificado, o `None` si todavía no llega.
    /// `elegido` es el archivo que señaló la persona, si el agente lo dejó en otra carpeta.
    pub fn revisar(
        &self,
        elegido: Option<&Path>,
        destino: &Path,
    ) -> Result<Option<Persona>, Fallo> {
        if let Some(ruta) = elegido {
            let contenido = std::fs::read(ruta).map_err(|_| Fallo::NoSeLee)?;
            return self.comprobar(&contenido, destino)?.ok_or(Fallo::SinFirma).map(Some);
        }
        // El agente puede firmar la misma copia, o dejar otra al lado con otro nombre.
        let mut otros: Vec<PathBuf> = std::fs::read_dir(self.copia.carpeta())
            .map_err(|_| Fallo::NoSeLee)?
            .flatten()
            .map(|e| e.path())
            .filter(|r| r.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")))
            .filter(|r| *r != self.copia.archivo)
            .collect();
        otros.sort();
        let mut fallo = None;
        for ruta in std::iter::once(&self.copia.archivo).chain(&otros) {
            // Firmar siempre agrega: mientras no crezca no hay nada nuevo.
            let largo = std::fs::metadata(ruta).map_or(0, |m| m.len());
            if largo <= self.preparado.len() as u64 {
                continue;
            }
            // Si el agente todavía lo está escribiendo, la próxima vez.
            let Ok(Some(contenido)) = sistema::leer_estable(ruta) else { continue };
            match self.comprobar(&contenido, destino) {
                Ok(Some(p)) => return Ok(Some(p)),
                Ok(None) => {}
                Err(f) => fallo = fallo.or(Some(f)),
            }
        }
        fallo.map_or(Ok(None), Err)
    }

    fn comprobar(&self, contenido: &[u8], destino: &Path) -> Result<Option<Persona>, Fallo> {
        let Some((firmo, _)) = comprobar(&self.preparado, contenido, &self.persona)? else {
            return Ok(None);
        };
        self.copia.publicar(contenido, destino).map_err(|e| match Fallo::de(&*e) {
            Fallo::YaExiste => Fallo::YaExiste,
            _ => Fallo::NoSeGuarda,
        })?;
        Ok(Some(firmo))
    }

    /// Ya no hace falta: la firmada está guardada.
    pub fn borrar(self) {
        self.copia.borrar();
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_cedula_se_escribe_con_guiones() {
        let mut campo = String::new();
        let mut vistos = vec![];
        for c in "101230456789".chars() {
            campo = con_forma(CEDULA, &format!("{campo}{c}"));
            vistos.push(campo.clone());
        }
        let esperado =
            ["1", "1-0", "1-01", "1-012", "1-0123", "1-0123-0", "1-0123-04", "1-0123-045"];
        assert_eq!(vistos[..8], esperado);
        assert!(vistos[8..].iter().all(|v| v == "1-0123-0456"), "{vistos:?}");
        for (texto, queda) in [
            ("", ""),
            ("-", ""),
            ("1-", "1"),
            ("abc", ""),
            ("1 0123 0456", "1-0123-0456"),
            ("01-0123-0456", "1-0123-0456"),
            ("CPF-01-0123-0456", "1-0123-0456"),
        ] {
            assert_eq!(con_forma(CEDULA, texto), queda, "{texto}");
        }
        assert_eq!(con_forma("DIMEX", "1558-1234 56789"), "155812345678");
        // Al final, en el medio, con un dígito de más, con el cero de más y al borrar.
        for (antes, posicion, queda) in [
            ("10", 2, 3),
            ("1-90123-045", 3, 3),
            ("1-90123-0456", 3, 3),
            ("1-0123-0456", 11, 11),
            ("01-0123-0456", 12, 11),
            ("-0123-0456", 0, 0),
            ("x", 1, 0),
        ] {
            assert_eq!(cursor(CEDULA, antes, posicion), queda, "{antes} {posicion}");
        }
    }

    #[test]
    fn ordena_lo_que_se_escribe() {
        let p = persona("  Andrea   Muñoz Vega ", "Cédula", "101230456").unwrap();
        assert_eq!((&*p.nombre, &*p.identificacion), ("Andrea Muñoz Vega", "1-0123-0456"));
        for numero in ["1-0123-0456", "01-0123-0456", "0101230456", " 1 0123 0456 "] {
            assert_eq!(persona("Andrea Muñoz Vega", "Cédula", numero), Some(p.clone()), "{numero}");
        }
        let d = persona("Ana Paz", "DIMEX", "155812345678").unwrap();
        assert_eq!((&*d.identificacion, &*d.tipo), ("155812345678", "DIMEX"));
        for (nombre, tipo, numero) in [
            ("", "Cédula", "1-0123-0456"),
            ("Andrea", "Cédula", "1-0123-0456"),
            ("Andrea Muñoz", "Cédula", ""),
            ("Andrea Muñoz", "Cédula", "1-0123-045"),
            ("Andrea Muñoz", "Cédula", "0-0123-0456"),
            ("Andrea Muñoz", "Cédula", "1-0123-0456x"),
            ("Andrea Muñoz", "DIMEX", "1-0123-0456"),
            ("Andrea Muñoz", "Pasaporte", "1-0123-0456"),
        ] {
            assert_eq!(persona(nombre, tipo, numero), None, "{nombre} {tipo} {numero}");
        }
    }
}
