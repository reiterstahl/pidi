//! Un documento que se está por firmar.

use esign_motor::persona::Persona;
use pidi_firma::dibujo::Aviso;
use pidi_firma::disenos;
use pidi_firma::firma::{Documento, Fallo};
use pidi_firma::telefono;
use pidi_nucleo::complemento::Sitio;
use std::path::Path;

pub struct Sesion {
    documento: Documento,
    /// Lo que mide cada página, en puntos.
    pub medidas: Vec<(f64, f64)>,
}

impl Sesion {
    /// Falla si con GAUDI no se lo puede firmar.
    pub fn nueva(contenido: Vec<u8>) -> Result<Self, Fallo> {
        let d = Documento::nuevo(Path::new(""), contenido, "").map_err(|f| match f {
            // Acá la contraseña no llega: lo que importa es que tiene una.
            Fallo::Protegido => Fallo::ConClave,
            f => f,
        })?;
        telefono::admite(&d)?;
        Ok(Self { medidas: telefono::medidas(&d)?, documento: d })
    }

    /// Un PDF con solo la seña, para mostrarla.
    pub fn sena(&self, p: &Persona, diseno: usize) -> Result<Vec<u8>, Fallo> {
        let a = Aviso::con_telefono(&self.documento, p);
        a.suelto(diseno).map_err(|e| Fallo::Otro(e.to_string()))
    }

    /// La copia para GAUDI.
    pub fn preparar(&self, p: &Persona, diseno: usize, s: Sitio) -> Result<Vec<u8>, Fallo> {
        let armar = || telefono::armar(&self.documento, p, &disenos::cual(diseno), s);
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(armar))
            .unwrap_or_else(|_| Err("".into()))
            .map_err(|e| Fallo::Otro(e.to_string()))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const SITIO: Sitio = Sitio { pagina: 0, x: 60.0, y: 600.0, escala: 1.0 };

    fn muestra(n: &str) -> Vec<u8> {
        std::fs::read(format!("{}/../../muestras/{n}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    #[test]
    fn prepara_la_copia_con_la_sena() {
        let ana = telefono::persona("Ana Ejemplo Mora", telefono::CEDULA, "101230456").unwrap();
        for n in ["factura.pdf", "formulario.pdf", "tamanos.pdf"] {
            let s = Sesion::nueva(muestra(n)).unwrap();
            assert!(s.medidas[0].0 > 100.0);
            for d in 0..disenos::CUANTOS {
                assert!(s.sena(&ana, d).unwrap().starts_with(b"%PDF-"));
            }
            let copia = s.preparar(&ana, 3, SITIO).unwrap();
            // Todavía no está firmada.
            assert_eq!(telefono::comprobar(&copia, &copia, &ana), Ok(None));
            assert!(s.preparar(&ana, 0, Sitio { pagina: 9999, ..SITIO }).is_err());
        }
    }

    #[test]
    fn dice_por_que_no_se_puede() {
        let por_que = |n: &str| Sesion::nueva(muestra(n)).err();
        assert_eq!(por_que("protegido.pdf"), Some(Fallo::ConClave));
        assert_eq!(por_que("firmas/valida.pdf"), Some(Fallo::YaFirmado));
        assert!(matches!(por_que("danado.pdf"), Some(Fallo::PdfRaro(_))));
        assert!(por_que("sin-permisos.pdf").is_some());
    }
}
