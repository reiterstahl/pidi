//! Qué se puede decir de un PDF firmado, con lo que trae adentro y la raíz nacional que va en el motor.

use esign_motor::pdf::Pdf;
use esign_motor::persona::Persona;
use lopdf::{Dictionary, Object};
use pidi_firma::firma::Fallo;
use pidi_firma::nombres;
use pidi_firma::telefono::comprobar;
use std::panic::{AssertUnwindSafe, catch_unwind};

/// Quien firmó, a qué hora y quién emitió su certificado.
#[derive(Clone, Debug, PartialEq)]
pub struct Firmante {
    pub persona: Persona,
    pub hora: u64,
    pub emisor: String,
}

/// Dónde empieza cada firma dentro del archivo, sin contar los sellos de tiempo del documento.
fn firmas(pdf: &Pdf) -> Vec<usize> {
    let una = |d: &Dictionary| {
        let sello =
            d.get(b"SubFilter").and_then(Object::as_name).is_ok_and(|n| n == b"ETSI.RFC3161");
        let rango = pdf.resolver(d.get(b"ByteRange").ok()?).ok()?.as_array().ok()?;
        usize::try_from(rango.get(1)?.as_i64().ok()?).ok().filter(|_| !sello)
    };
    let mut todas: Vec<usize> =
        pdf.doc.objects.values().filter_map(|o| una(o.as_dict().ok()?)).collect();
    todas.sort_unstable();
    todas.dedup();
    todas
}

/// Hasta dónde llegaba el archivo antes de que se le agregara lo que está en `donde`.
fn antes_de(contenido: &[u8], donde: usize) -> Option<usize> {
    const FIN: &[u8] = b"%%EOF";
    let previo = contenido.get(..donde)?;
    let fin = previo.windows(FIN.len()).rposition(|v| v == FIN)? + FIN.len();
    let renglon = previo[fin..].iter().take(2).take_while(|b| b"\r\n".contains(b)).count();
    Some(fin + renglon)
}

/// Comprueba todas las firmas de un documento cualquiera. Cada una se mira como si el documento fuera lo que
/// había antes de ella, así que además se sabe que nadie agregó otra cosa en el medio.
pub fn firmado_por(contenido: &[u8]) -> Result<Vec<Firmante>, Fallo> {
    let hacer = || {
        let raro = || Fallo::NoVale(String::new());
        let pdf = Pdf::abrir(contenido.to_vec()).map_err(|_| raro())?;
        let cortes = firmas(&pdf).into_iter().map(|a| antes_de(contenido, a).ok_or_else(raro));
        let mut cortes = cortes.collect::<Result<Vec<_>, _>>()?;
        cortes.push(contenido.len());
        let mut todos = vec![];
        for par in cortes.windows(2) {
            // Dos firmas en la misma revisión no se pueden separar.
            if par[0] == par[1] {
                return Err(raro());
            }
            todos.push(uno(&contenido[..par[0]], &contenido[..par[1]])?);
        }
        if todos.is_empty() { Err(Fallo::SinFirma) } else { Ok(todos) }
    };
    catch_unwind(AssertUnwindSafe(hacer)).unwrap_or_else(|_| Err(Fallo::NoVale(String::new())))
}

/// Quién firmó lo que hay entre `antes` y `firmado`. Los certificados dicen quién pudo ser; vale solo si la
/// firma es suya.
fn uno(antes: &[u8], firmado: &[u8]) -> Result<Firmante, Fallo> {
    let mut fallo = Fallo::NoVale(String::new());
    for (persona, emisor) in nombres::firmantes(firmado) {
        match comprobar(antes, firmado, &persona) {
            Ok(Some((persona, hora))) => return Ok(Firmante { persona, hora, emisor }),
            Ok(None) => return Err(Fallo::SinFirma),
            // Es de otro de los que aparecen.
            Err(Fallo::OtraPersona | Fallo::OtroNombre(_)) => {}
            Err(f) => fallo = f,
        }
    }
    Err(fallo)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn corta_en_la_revision_anterior() {
        let a = b"uno %%EOF\r\ndos %%EOF\ntres";
        assert_eq!(antes_de(a, 4), None);
        assert_eq!(antes_de(a, 13), Some(11));
        assert_eq!(antes_de(a, a.len()), Some(21));
        assert_eq!(antes_de(a, 99), None);
    }

    #[test]
    fn lo_que_no_se_puede_comprobar_no_vale() {
        let muestras = concat!(env!("CARGO_MANIFEST_DIR"), "/../../muestras/");
        let dice = |n: &str| firmado_por(&std::fs::read(format!("{muestras}{n}")).unwrap());
        assert_eq!(dice("factura.pdf"), Err(Fallo::SinFirma));
        // Sus certificados son inventados, y acá solo vale la raíz nacional.
        for n in ["valida", "alterada", "agregada", "falsificada", "largo-plazo", "dos-firmas"] {
            let r = dice(&format!("firmas/{n}.pdf"));
            assert!(r.is_err(), "{n}: {r:?}");
        }
        assert!(dice("danado.pdf").is_err());
        assert!(firmado_por(b"").is_err());
    }
}
