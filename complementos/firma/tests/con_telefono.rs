//! Firmar con el teléfono, con el Agente GAUDI de mentira que trae la autoridad. Lo corre
//! `tools/probar-firma.sh`.
#![cfg(all(feature = "pruebas", target_os = "linux"))]

use esign_motor::persona::Persona;
use pidi_firma::dibujo::Aviso;
use pidi_firma::disenos::cual;
use pidi_firma::firma::{Documento, Fallo, destino_para};
use pidi_firma::telefono::{Solicitud, admite, persona, preparar};
use pidi_firma::textos;
use pidi_nucleo::complemento::Sitio;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const DISENO: usize = 0;
const SITIO: Sitio = Sitio { pagina: 0, x: 60.0, y: 600.0, escala: 1.0 };

struct Mesa(PathBuf);

impl Mesa {
    fn nueva() -> Option<Self> {
        let m = Self(std::env::var_os("PIDI_PRUEBA_CARPETA")?.into());
        _ = fs::create_dir(m.0.join("firmados"));
        m.modo("");
        Some(m)
    }
    fn modo(&self, m: &str) {
        fs::write(self.0.join("modo"), m).unwrap();
    }
    fn copia(&self, muestra: &str, nombre: &str) -> PathBuf {
        let a = self.0.join("firmados").join(nombre);
        fs::copy(Path::new("/src/muestras").join(muestra), &a).unwrap();
        a
    }
    fn solicitudes(&self) -> usize {
        fs::read_dir(self.0.join("gaudi")).unwrap().flatten().filter(|e| e.path().is_dir()).count()
    }
}

/// Sin tildes ni mayúsculas, como lo escribiría cualquiera: igual es la misma persona.
fn andrea() -> Persona {
    persona("andrea munoz vega", "Cédula", "101230456").unwrap()
}

/// Como la ventana: pregunta cada tanto hasta que haya algo.
fn esperar(s: &Solicitud, destino: &Path) -> Result<Option<Persona>, Fallo> {
    for _ in 0..60 {
        match s.revisar(None, destino) {
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            r => return r,
        }
    }
    Ok(None)
}

fn probar(ruta: &Path) -> Result<PathBuf, Fallo> {
    let (d, destino) = (Documento::leer(ruta, None, "")?, destino_para(ruta));
    admite(&d)?;
    let s = preparar(&d, &andrea(), &cual(DISENO), SITIO, &destino)?;
    assert!(s.enviar());
    let r = esperar(&s, &destino);
    s.borrar();
    // El nombre, tal como está en el certificado.
    let firmo = r?.expect("GAUDI no contestó");
    let oficial = Persona { nombre: "ANDREA MUÑOZ VEGA".into(), ..andrea() };
    assert_eq!(firmo, oficial);
    Ok(destino)
}

#[test]
fn firma_con_el_telefono() {
    let Some(m) = Mesa::nueva() else { return };
    for (muestra, nombre, modo) in [
        ("factura.pdf", "tel-factura.pdf", ""),
        ("largo.pdf", "tel-largo.pdf", ""),
        ("formulario.pdf", "tel-formulario.pdf", ""),
        ("factura.pdf", "tel-al-lado.pdf", "gaudi al lado"),
    ] {
        m.modo(modo);
        let ruta = m.copia(muestra, nombre);
        let antes = fs::read(&ruta).unwrap();
        let destino = probar(&ruta).unwrap();
        assert!(destino.is_file(), "{nombre}");
        assert_eq!(fs::read(&ruta).unwrap(), antes, "{nombre}");
        // Ya firmado, con el teléfono no se puede volver a firmar.
        assert_eq!(probar(&destino), Err(Fallo::YaFirmado));
    }
    m.modo("");
    assert_eq!(m.solicitudes(), 0, "quedaron copias");
}

#[test]
fn no_guarda_lo_que_no_corresponde() {
    let Some(m) = Mesa::nueva() else { return };
    let ruta = m.copia("factura.pdf", "tel-fallos.pdf");
    m.modo("gaudi vecina");
    assert_eq!(probar(&ruta), Err(Fallo::OtraPersona));
    // La misma persona, con otro apellido en su certificado.
    m.modo("gaudi otro nombre");
    assert_eq!(probar(&ruta), Err(Fallo::OtroNombre("ANDREA MUÑOZ SOLÍS".into())));
    m.modo("gaudi cambia");
    let r = probar(&ruta);
    assert!(matches!(r, Err(Fallo::CopiaCambiada(_))), "{r:?}");

    // Todavía no contesta. Mientras tanto se puede señalar un archivo, pero tiene que ser el que es.
    m.modo("gaudi espera");
    let (d, destino) = (Documento::leer(&ruta, None, "").unwrap(), destino_para(&ruta));
    let s = preparar(&d, &andrea(), &cual(DISENO), SITIO, &destino).unwrap();
    assert_eq!(s.revisar(None, &destino), Ok(None));
    assert_eq!(s.revisar(Some(s.archivo()), &destino), Err(Fallo::SinFirma));
    let ajeno = s.revisar(Some(Path::new("/src/muestras/firmas/valida.pdf")), &destino);
    assert!(matches!(ajeno, Err(Fallo::CopiaCambiada(_))), "{ajeno:?}");
    assert_eq!(s.revisar(Some(Path::new("/nada.pdf")), &destino), Err(Fallo::NoSeLee));

    // Aparece algo con el nombre elegido mientras se esperaba: no se pisa.
    fs::write(&destino, b"otra cosa").unwrap();
    m.modo("");
    assert_eq!(esperar(&s, &destino), Err(Fallo::YaExiste));
    assert_eq!(fs::read(&destino).unwrap(), b"otra cosa");
    fs::remove_file(&destino).unwrap();
    assert!(matches!(esperar(&s, &destino), Ok(Some(_))));
    s.borrar();

    // Sin el agente, la copia queda para elegirla a mano.
    fs::write(m.0.join("gaudi/cerrado"), b"").unwrap();
    let otro = m.copia("factura.pdf", "tel-cerrado.pdf");
    let s = preparar(
        &Documento::leer(&otro, None, "").unwrap(),
        &andrea(),
        &cual(DISENO),
        SITIO,
        &destino_para(&otro),
    );
    let s = s.unwrap();
    assert!(!s.enviar() && s.archivo().is_file());
    assert!(textos::sin_agente(&s.archivo().to_string_lossy()).contains("para-gaudi-"));
    s.borrar();
    fs::remove_file(m.0.join("gaudi/cerrado")).unwrap();
    assert_eq!(m.solicitudes(), 0, "quedaron copias");
}

#[test]
fn dibuja_el_aviso_del_telefono() {
    let Some(m) = Mesa::nueva() else { return };
    let d = Documento::leer(&m.copia("factura.pdf", "tel-aviso.pdf"), None, "").unwrap();
    let pdfium = std::env::var("PIDI_PRUEBA_PDFIUM").unwrap();
    let (medidas, a) =
        Aviso::con_telefono(&d, &andrea()).dibujar(Path::new(&pdfium), DISENO).unwrap();
    assert_eq!((a.ancho, a.alto), ((medidas.0 * 4.0) as usize, (medidas.1 * 4.0) as usize));
    let mut ppm = format!("P6 {} {} 255\n", a.ancho, a.alto).into_bytes();
    a.pixeles.as_chunks::<4>().0.iter().for_each(|p| ppm.extend([p[2], p[1], p[0]]));
    fs::write(m.0.join("aviso-telefono.ppm"), ppm).unwrap();
}
