//! Firmas digitales: qué parte del archivo cubre cada una y qué se puede decir de todas juntas.
//!
//! La criptografía y la confianza en el certificado las resuelve cada sistema.

use crate::anexos;
pub use crate::anexos::certificados;
use crate::archivo::leer_en;
use std::fs::File;
use std::io;

/// Una firma, como está en el PDF. Nada de esto está comprobado.
#[derive(Clone, Debug, PartialEq)]
pub struct Firma {
    /// La firma en DER, con el relleno que haya dejado quien firmó.
    pub contenido: Vec<u8>,
    /// Pares de posición y largo: lo firmado.
    pub rango: Vec<i32>,
    pub formato: String,
}

/// Lo que resultó de comprobar una firma.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Estado {
    // De mejor a peor: el resultado del documento es el peor de sus firmas.
    Valida,
    /// La firma vale, pero después se agregó algo más que los datos para comprobarla.
    Agregados,
    /// El certificado ya venció y nada prueba que se usó antes.
    Vencida,
    /// El certificado dice ser de Costa Rica, y en esta computadora falta su autoridad nacional.
    FaltaAutoridad,
    /// El sistema no reconoce a quien emitió el certificado, o no sirve para firmar documentos.
    SinConfianza,
    NoComprobable,
    Revocada,
    /// Lo firmado no es lo que hay en el archivo.
    Alterada,
}

/// Lo que se supo del certificado de una firma válida.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Vigencia {
    // De mejor a peor, como `Estado`.
    Confirmada,
    /// Venció o se anuló después, y un sello de tiempo prueba que se firmó antes.
    AlFirmar,
    /// Nadie pudo decir si fue anulado.
    SinConfirmar,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Comprobada {
    pub estado: Estado,
    pub vigencia: Vigencia,
    pub quien: String,
}

impl Comprobada {
    pub fn imposible(quien: String) -> Self {
        Self { estado: Estado::NoComprobable, vigencia: Vigencia::SinConfirmar, quien }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dictamen {
    pub estado: Estado,
    pub vigencia: Vigencia,
    /// Quienes firmaron, en orden. Si hay un problema, solo aquellos a quienes les toca.
    pub quienes: Vec<String>,
}

impl Dictamen {
    pub fn imposible() -> Self {
        let (estado, vigencia) = (Estado::NoComprobable, Vigencia::SinConfirmar);
        Self { estado, vigencia, quienes: vec![] }
    }
}

impl Firma {
    /// Un sello de tiempo del documento: da una fecha, pero nadie responde por el contenido.
    fn es_sello(&self) -> bool {
        self.formato == "ETSI.RFC3161"
    }

    /// Hasta dónde llega lo firmado. `None` si deja afuera algo más que la propia firma: ahí se
    /// podría esconder un cambio.
    fn final_cubierto(&self, archivo: &File, largo: u64) -> Option<u64> {
        let &[inicio, a, b, c] = self.rango.as_slice() else { return None };
        let [a, b, c] = [a, b, c].map(|v| u64::try_from(v).ok());
        let (a, b, c) = (a?, b?, c?);
        let fin = b + c;
        // El hueco mide lo que la firma en hexadecimal, entre `<` y `>`.
        let hueco = b.checked_sub(a)?;
        if inicio != 0 || fin > largo || hueco != self.contenido.len() as u64 * 2 + 2 {
            return None;
        }
        let mut texto = vec![0; hueco as usize];
        leer_en(archivo, a, &mut texto).ok()?;
        let hexa = texto.strip_prefix(b"<")?.strip_suffix(b">")?;
        let digito = |c: u8| (c as char).to_digit(16);
        let igual =
            hexa.as_chunks::<2>().0.iter().zip(&self.contenido).all(|(h, &v)| {
                digito(h[0]).zip(digito(h[1])) == Some((v as u32 >> 4, v as u32 & 15))
            });
        igual.then_some(fin)
    }

    /// Entrega por partes lo que está firmado, y avisa cuál es la última.
    pub fn leer(&self, archivo: &File, mut cada: impl FnMut(&[u8], bool)) -> io::Result<()> {
        let mut b = vec![0; 1 << 20];
        let pares = self.rango.as_chunks::<2>().0;
        let mut falta: u64 = pares.iter().map(|p| p[1] as u64).sum();
        for par in pares {
            let (mut desde, mut resta) = (par[0] as u64, par[1] as usize);
            while resta > 0 {
                let n = resta.min(b.len());
                leer_en(archivo, desde, &mut b[..n])?;
                falta -= n as u64;
                cada(&b[..n], falta == 0);
                (desde, resta) = (desde + n as u64, resta - n);
            }
        }
        Ok(())
    }

    /// El contenido sin el relleno de ceros del final.
    pub fn der(&self) -> &[u8] {
        let c = &self.contenido[..];
        let largo = match *c {
            [0x30, n @ ..=0x7F, ..] => 2 + n as usize,
            [0x30, n @ 0x81..=0x84, ref resto @ ..] => {
                let n = (n - 0x80) as usize;
                let suma = resto.iter().take(n).fold(0, |s, &b| s << 8 | b as usize);
                2 + n + suma
            }
            _ => c.len(),
        };
        c.get(..largo).unwrap_or(c)
    }
}

/// Comprueba todas las firmas con `comprobar`, que es del sistema, y resume el resultado.
pub fn dictaminar(
    firmas: &[Firma],
    archivo: &File,
    contrasena: &str,
    mut comprobar: impl FnMut(&Firma) -> Comprobada,
) -> Dictamen {
    let largo = archivo.metadata().map_or(0, |m| m.len());
    let mut hechas: Vec<(u64, Comprobada)> = firmas
        .iter()
        .filter(|f| !f.es_sello())
        .map(|f| match f.final_cubierto(archivo, largo) {
            Some(fin) => (fin, comprobar(f)),
            None => (0, Comprobada::imposible(String::new())),
        })
        .collect();
    hechas.sort_by_key(|h| h.0);
    let Some((fin, _)) = hechas.last() else {
        return Dictamen::imposible();
    };
    let peor = hechas.iter().map(|h| h.1.estado).max().unwrap();
    let vigencia = hechas.iter().map(|h| h.1.vigencia).max().unwrap();
    let entero = || *fin == largo || anexos::solo_sellos(archivo, *fin, contrasena);
    let estado = if peor == Estado::Valida && !entero() { Estado::Agregados } else { peor };
    let mut quienes: Vec<String> = vec![];
    for (_, c) in hechas {
        if (c.estado == peor) && !c.quien.is_empty() {
            quienes.retain(|q| *q != c.quien); // quien firmó dos veces cuenta una, la última
            quienes.push(c.quien);
        }
    }
    Dictamen { estado, vigencia, quienes }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    fn archivo(datos: &[u8]) -> File {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let ruta = std::env::temp_dir().join(format!("pidi-firmas-{}-{n}", std::process::id()));
        std::fs::write(&ruta, datos).unwrap();
        File::open(ruta).unwrap()
    }

    fn firma(rango: &[i32]) -> Firma {
        Firma {
            contenido: vec![0xAB, 0x01],
            rango: rango.to_vec(),
            formato: "adbe.pkcs7.detached".into(),
        }
    }

    fn dice(estado: Estado, quien: &str) -> Comprobada {
        Comprobada { estado, vigencia: Vigencia::Confirmada, quien: quien.into() }
    }

    #[test]
    fn el_hueco_tiene_que_ser_solo_la_firma() {
        let a = archivo(b"hola<ab01>chau");
        let estado = |f: Firma| dictaminar(&[f], &a, "", |_| dice(Estado::Valida, "Ana")).estado;
        assert_eq!(estado(firma(&[0, 4, 10, 4])), Estado::Valida);
        assert_eq!(estado(firma(&[0, 4, 10, 2])), Estado::Agregados);
        for malo in [
            &[0, 3, 10, 4][..],
            &[0, 4, 11, 3],
            &[1, 3, 10, 4],
            &[0, 4, 10, 5],
            &[0, 4, 10, -4],
            &[0, 10, 4, 4],
            &[0, 4],
            &[],
            &[0, 4, 10, 4, 0, 0],
            &[0, 5, 11, 3],
        ] {
            assert_eq!(estado(firma(malo)), Estado::NoComprobable, "{malo:?}");
        }
        // Lo que hay en el hueco no es la firma que mostró el PDF.
        let otra = Firma { contenido: vec![0xAB, 0x02], ..firma(&[0, 4, 10, 4]) };
        assert_eq!(estado(otra), Estado::NoComprobable);
    }

    #[test]
    fn varias_firmas_se_resumen_en_la_peor() {
        let a = archivo(b"uno<ab01>dos<ab01>tres");
        let (f1, f2) = (firma(&[0, 3, 9, 3]), firma(&[0, 12, 18, 4]));
        let junta = |e1, e2| {
            // En el PDF pueden venir en cualquier orden.
            dictaminar(&[f2.clone(), f1.clone()], &a, "", |f| {
                if *f == f1 { dice(e1, "Ana") } else { dice(e2, "Luis") }
            })
        };
        use Estado::*;
        let d = junta(Valida, Valida);
        assert_eq!((d.estado, d.quienes), (Valida, vec!["Ana".to_string(), "Luis".into()]));
        let d = junta(Alterada, SinConfianza);
        assert_eq!((d.estado, d.quienes), (Alterada, vec!["Ana".to_string()]));
        assert_eq!(junta(Valida, Vencida).estado, Vencida);
        // Instalar los certificados no alcanza si a otra firma no la reconoce nadie.
        assert_eq!(junta(FaltaAutoridad, SinConfianza).estado, SinConfianza);
    }

    #[test]
    fn un_sello_de_tiempo_no_responde_por_los_cambios() {
        let a = archivo(b"uno<ab01>dos<ab01>tres");
        let sello = Firma { formato: "ETSI.RFC3161".into(), ..firma(&[0, 12, 18, 4]) };
        let d = dictaminar(&[firma(&[0, 3, 9, 3]), sello.clone()], &a, "", |_| {
            dice(Estado::Valida, "Ana")
        });
        assert_eq!(d.estado, Estado::Agregados);
        let d = dictaminar(&[sello], &a, "", |_| unreachable!());
        assert_eq!(d.estado, Estado::NoComprobable);
    }

    #[test]
    fn quita_el_relleno() {
        let der = |c: &[u8]| Firma { contenido: c.to_vec(), ..firma(&[]) }.der().to_vec();
        assert_eq!(der(&[0x30, 2, 1, 1, 0, 0]), [0x30, 2, 1, 1]);
        assert_eq!(der(&[0x30, 0x81, 1, 7, 0, 0]), [0x30, 0x81, 1, 7]);
        assert_eq!(der(&[0x30, 0x82, 0, 1, 7, 0]), [0x30, 0x82, 0, 1, 7]);
        assert_eq!(der(&[0x30, 0x84, 255, 255, 255, 255, 7]).len(), 7);
        assert_eq!(der(&[]), []);
    }
}
