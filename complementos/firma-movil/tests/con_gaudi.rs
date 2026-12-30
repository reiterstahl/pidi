//! La vuelta entera: preparar la copia, que el GAUDI de mentira la firme y comprobar lo que devuelve. Lo corre
//! `tools/probar-firma.sh`.
#![cfg(all(feature = "pruebas", target_os = "linux"))]

use esign_motor::persona::Persona;
use pidi_firma::firma::Fallo;
use pidi_firma::telefono::{CEDULA, comprobar, persona};
use pidi_firma_movil::respuesta::{Respuesta, firmado_por};
use pidi_firma_movil::sesion::Sesion;
use pidi_nucleo::complemento::Sitio;
use pidi_nucleo::firmas::{Estado, Vigencia};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

const SITIO: Sitio = Sitio { pagina: 0, x: 300.0, y: 600.0, escala: 1.0 };

struct Gaudi(PathBuf);

impl Gaudi {
    fn nuevo() -> Option<Self> {
        Some(Self(std::env::var_os("PIDI_PRUEBA_CARPETA")?.into()))
    }

    fn firma(&self, nombre: &str, copia: &[u8], modo: &str) -> Vec<u8> {
        fs::write(self.0.join("modo"), modo).unwrap();
        let carpeta = self.0.join(format!("gaudi/firma-{nombre}"));
        fs::create_dir_all(&carpeta).unwrap();
        let entregada = carpeta.join(format!("para-gaudi-{nombre}.pdf"));
        // Entera de una vez: el de mentira mira la carpeta todo el tiempo.
        let armando = carpeta.join("armando");
        fs::write(&armando, copia).unwrap();
        fs::rename(armando, &entregada).unwrap();
        let vuelve =
            if modo.is_empty() { entregada } else { carpeta.join("documento firmado.pdf") };
        let mut antes = 0;
        for _ in 0..100 {
            std::thread::sleep(Duration::from_millis(700));
            let v = fs::read(&vuelve).unwrap_or_default();
            // La escribe en dos partes, con una pausa en el medio.
            if v.len() > copia.len() && v.len() == antes {
                fs::remove_dir_all(&carpeta).unwrap();
                return v;
            }
            antes = v.len();
        }
        panic!("GAUDI no contestó");
    }
}

fn andrea() -> Persona {
    persona("andrea munoz vega", CEDULA, "101230456").unwrap()
}

fn copia(muestra: &str) -> Vec<u8> {
    let m = fs::read(format!("/src/muestras/{muestra}")).unwrap();
    Sesion::nueva(m).unwrap().preparar(&andrea(), 0, SITIO).unwrap()
}

/// Como cuando se abre un documento cualquiera, sin saber de dónde viene.
fn mirar(contenido: &[u8]) -> Result<Respuesta, Fallo> {
    let mut a = tempfile::tempfile().unwrap();
    a.write_all(contenido).unwrap();
    firmado_por(contenido, &a, false)
}

#[test]
fn firma_y_se_comprueba() {
    let Some(g) = Gaudi::nuevo() else { return };
    let enviada = copia("factura.pdf");
    let vuelve = g.firma("movil", &enviada, "");
    let (firmo, hora) = comprobar(&enviada, &vuelve, &andrea()).unwrap().unwrap();
    assert_eq!(firmo.nombre, "ANDREA MUÑOZ VEGA");

    // Más tarde, sin la copia que se envió ni saber quién firmó.
    let r = mirar(&vuelve).unwrap();
    assert_eq!((r.estado, r.vigencia), (Estado::Valida, Vigencia::AlFirmar));
    let [f] = &r.firmantes[..] else { panic!("{r:?}") };
    assert_eq!((&f.persona, f.hora), (&firmo, Some(hora)));
    assert!(!f.emisor.is_empty());
    assert_eq!(mirar(&enviada), Err(Fallo::SinFirma));

    // Con estos dos se prueba la aplicación: ver `tools/probar-android.sh`.
    let par = g.0.join("movil");
    fs::create_dir_all(&par).unwrap();
    fs::write(par.join("enviada.pdf"), &enviada).unwrap();
    fs::write(par.join("vuelve.pdf"), &vuelve).unwrap();
    for (modo, nombre) in [("gaudi vecina", "otra-persona"), ("gaudi otro nombre", "otro-nombre")] {
        fs::write(par.join(format!("{nombre}.pdf")), g.firma(nombre, &enviada, modo)).unwrap();
    }

    // Otra persona firma encima.
    let dos = g.firma("movil-dos", &vuelve, "gaudi vecina");
    let r = mirar(&dos).unwrap();
    assert_eq!((r.estado, r.vigencia), (Estado::Valida, Vigencia::AlFirmar));
    let quienes: Vec<_> = r.firmantes.iter().map(|f| &f.persona.nombre).collect();
    assert!(quienes.len() == 2 && *quienes[0] == firmo.nombre && *quienes[1] != firmo.nombre);

    // Un número cambiado, algo agregado al final o cortado.
    let mut tocada = vuelve.clone();
    let medio = enviada.len() / 2;
    tocada[medio] ^= 1;
    assert!(mirar(&tocada).map_or(true, |r| r.estado == Estado::Alterada));
    let agregada = [&vuelve[..], b"1 0 obj\n<<>>\nendobj\n%%EOF\n"].concat();
    assert!(mirar(&agregada).map_or(true, |r| r.estado == Estado::Agregados));
    // La firma está entera, pero lo que sigue quedó a medias: no se la da por buena.
    let cortada = mirar(&vuelve[..vuelve.len() - 300]);
    assert!(cortada.as_ref().map_or(true, |r| r.estado == Estado::Agregados), "{cortada:?}");
}

#[test]
fn dice_que_esta_mal() {
    let Some(g) = Gaudi::nuevo() else { return };
    let enviada = copia("formulario.pdf");
    let dice = |v: &[u8]| comprobar(&enviada, v, &andrea()).map(|_| ());
    assert_eq!(dice(&g.firma("m-vecina", &enviada, "gaudi vecina")), Err(Fallo::OtraPersona));
    let otro = g.firma("m-nombre", &enviada, "gaudi otro nombre");
    assert_eq!(dice(&otro), Err(Fallo::OtroNombre("ANDREA MUÑOZ SOLÍS".into())));
    let cambia = g.firma("m-cambia", &enviada, "gaudi cambia");
    assert!(matches!(dice(&cambia), Err(Fallo::CopiaCambiada(_))));
    // Sin saber de dónde viene, es un documento más: lo que se cambió antes de firmar quedó firmado.
    assert!(mirar(&cambia).is_ok());
}
