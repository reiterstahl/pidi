//! La vuelta entera: preparar la copia, que el GAUDI de mentira la firme y comprobar lo que devuelve. Lo corre
//! `tools/probar-firma.sh`.
#![cfg(all(feature = "pruebas", target_os = "linux"))]

use esign_motor::persona::Persona;
use pidi_firma::firma::Fallo;
use pidi_firma::telefono::{CEDULA, comprobar, persona};
use pidi_firma_movil::respuesta::firmado_por;
use pidi_firma_movil::sesion::Sesion;
use pidi_nucleo::complemento::Sitio;
use std::fs;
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

fn nombres(contenido: &[u8]) -> Result<Vec<String>, Fallo> {
    firmado_por(contenido).map(|t| t.into_iter().map(|f| f.persona.nombre).collect())
}

#[test]
fn firma_y_se_comprueba() {
    let Some(g) = Gaudi::nuevo() else { return };
    let enviada = copia("factura.pdf");
    let vuelve = g.firma("movil", &enviada, "");
    let (firmo, hora) = comprobar(&enviada, &vuelve, &andrea()).unwrap().unwrap();
    assert_eq!(firmo.nombre, "ANDREA MUÑOZ VEGA");

    // Más tarde, sin la copia que se envió ni saber quién firmó.
    let todos = firmado_por(&vuelve).unwrap();
    assert_eq!(todos.len(), 1);
    assert_eq!((&todos[0].persona, todos[0].hora), (&firmo, hora));
    assert!(!todos[0].emisor.is_empty());
    assert_eq!(firmado_por(&enviada), Err(Fallo::SinFirma));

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
    let quienes = nombres(&dos).unwrap();
    assert!(quienes.len() == 2 && quienes[0] == firmo.nombre && quienes[1] != firmo.nombre);

    // Un número cambiado, algo agregado al final o cortado.
    let mut tocada = vuelve.clone();
    let medio = enviada.len() / 2;
    tocada[medio] ^= 1;
    assert!(firmado_por(&tocada).is_err());
    let agregada = [&vuelve[..], b"1 0 obj\n<<>>\nendobj\n%%EOF\n"].concat();
    assert!(firmado_por(&agregada).is_err());
    assert!(firmado_por(&vuelve[..vuelve.len() - 300]).is_err());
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
    // Tampoco vale si se la abre sin saber de dónde viene.
    let r = firmado_por(&cambia);
    assert!(r.is_err(), "{r:?}");
}
