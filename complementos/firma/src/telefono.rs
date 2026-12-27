//! Firmar con el teléfono. El Agente GAUDI, del Banco Central, firma archivos: se le entrega una copia
//! con el aviso ya dibujado, la persona aprueba en su teléfono, y lo que devuelve se comprueba antes de
//! guardarlo.

use crate::firma::{DISENO, Documento, Fallo, a_salvo, se_puede_guardar};
use crate::mundo;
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

/// Lo que escribió la persona, ordenado. `None` si falta algo o el número no puede ser.
pub fn persona(nombre: &str, tipo: &str, numero: &str) -> Option<Persona> {
    let nombre = nombre.split_whitespace().collect::<Vec<_>>().join(" ");
    let tipo = TIPOS.into_iter().find(|t| *t == tipo)?;
    if numero.chars().any(|c| !c.is_ascii_digit() && c != '-' && !c.is_whitespace()) {
        return None;
    }
    let mut n: String = numero.chars().filter(char::is_ascii_digit).collect();
    let bien = if tipo == "Cédula" {
        // En el certificado lleva un cero de más: 01-0123-0456.
        if n.len() == 10 && n.starts_with('0') {
            n.remove(0);
        }
        n.len() == 9 && !n.starts_with('0')
    } else {
        (10..=12).contains(&n.len())
    };
    if !bien || !nombre.contains(' ') || nombre.chars().any(char::is_control) {
        return None;
    }
    if tipo == "Cédula" {
        n = format!("{}-{}-{}", &n[..1], &n[1..5], &n[5..]);
    }
    Some(Persona { nombre, identificacion: n, tipo: tipo.into() })
}

/// El aviso cambiaría lo que ya está firmado: con el teléfono no se puede agregar otra firma.
pub fn admite(d: &Documento) -> Result<(), Fallo> {
    a_salvo(|| match Pdf::abrir(d.contenido.clone()) {
        Ok(pdf) if esign_motor::firmar::tiene_firmas(&pdf) => Err(Fallo::YaFirmado),
        Ok(_) => Ok(()),
        Err(e) => Err(Fallo::de(&*e)),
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
    s: Sitio,
    destino: &Path,
) -> Result<Solicitud, Fallo> {
    se_puede_guardar(destino)?;
    let preparar = || -> R<Solicitud> {
        let pdf = Pdf::abrir(d.contenido.clone())?;
        let medidas = Pagina::leer(&pdf, s.pagina)?.medidas();
        let recuadro =
            Recuadro::ubicar(DISENO.formato, s.x.into(), s.y.into(), s.escala.into(), medidas);
        let pedido = Pedido {
            pagina: s.pagina,
            recuadro,
            diseno: &DISENO,
            persona,
            // GAUDI toca las etiquetas de accesibilidad después de firmar, y Acrobat lo toma como un
            // cambio en el documento.
            sin_etiquetas: pdf.doc.catalog()?.has(b"StructTreeRoot"),
            instante: ahora(),
        };
        let preparado = gaudi::preparar(&d.contenido, &pedido)?;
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

    /// Busca la copia firmada, y si está bien la guarda en `destino`. `false` si todavía no llega.
    /// `elegido` es el archivo que señaló la persona, si el agente lo dejó en otra carpeta.
    pub fn revisar(&self, elegido: Option<&Path>, destino: &Path) -> Result<bool, Fallo> {
        if let Some(ruta) = elegido {
            let contenido = std::fs::read(ruta).map_err(|_| Fallo::NoSeLee)?;
            return match self.comprobar(&contenido, destino)? {
                true => Ok(true),
                false => Err(Fallo::SinFirma),
            };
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
                Ok(true) => return Ok(true),
                Ok(false) => {}
                Err(f) => fallo = fallo.or(Some(f)),
            }
        }
        fallo.map_or(Ok(false), Err)
    }

    fn comprobar(&self, contenido: &[u8], destino: &Path) -> Result<bool, Fallo> {
        a_salvo(|| {
            let raices = mundo::raices().map_err(|e| Fallo::de(&*e))?;
            match gaudi::verificar(&self.preparado, contenido, &self.persona, &raices) {
                Ok(Respuesta::Pendiente(_)) => return Ok(false),
                Ok(Respuesta::Firmada(_)) => {}
                Err(e) => return Err(Fallo::de_gaudi(&*e)),
            }
            self.copia.publicar(contenido, destino).map_err(|e| match Fallo::de(&*e) {
                Fallo::YaExiste => Fallo::YaExiste,
                _ => Fallo::NoSeGuarda,
            })?;
            Ok(true)
        })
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
