//! Firma de verdad, con una tarjeta y una autoridad de mentira. Lo corre `tools/probar-firma.sh`: sin la
//! autoridad encendida no hay nada que probar.
#![cfg(all(feature = "pruebas", target_os = "linux"))]

use esign_motor::aviso::{Ajustes, FirmaPropia};
use pidi_firma::dibujo::Aviso;
use pidi_firma::disenos::{self, cual};
use pidi_firma::firma::{Documento, Fallo, Intentos, destino_para, firmar, leer_tarjeta};
use pidi_firma::textos;
use pidi_firma::trazo::{AZUL, Trazos};
use pidi_nucleo::complemento::Sitio;
use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};

const DISENO: usize = 0;
const SITIO: Sitio = Sitio { pagina: 0, x: 60.0, y: 600.0, escala: 1.0 };

struct Mesa(PathBuf);

impl Mesa {
    fn nueva() -> Option<Self> {
        let m = Self(std::env::var_os("PIDI_PRUEBA_CARPETA")?.into());
        _ = fs::create_dir(m.0.join("firmados"));
        m.modo("");
        m.tarjeta("intentos", None);
        m.tarjeta("sin-tarjeta", None);
        Some(m)
    }
    fn modo(&self, m: &str) {
        fs::write(self.0.join("modo"), m).unwrap();
    }
    fn tarjeta(&self, archivo: &str, contenido: Option<&str>) {
        let ruta = self.0.join("tarjeta").join(archivo);
        match contenido {
            Some(c) => fs::write(ruta, c).unwrap(),
            None => _ = fs::remove_file(ruta),
        }
    }
    fn copia(&self, muestra: &str, nombre: &str) -> PathBuf {
        let de = Path::new("/src/muestras").join(muestra);
        let a = self.0.join("firmados").join(nombre);
        fs::copy(de, &a).unwrap();
        a
    }
}

fn probar(ruta: &Path, pin: &str) -> Result<PathBuf, Fallo> {
    let (d, l) = (Documento::leer(ruta, None, "")?, leer_tarjeta()?);
    let destino = destino_para(ruta);
    firmar(&d, &l, pin, &cual(DISENO), SITIO, &destino, &|_| ()).map(|()| destino)
}

#[test]
fn firma_y_no_toca_el_original() {
    let Some(m) = Mesa::nueva() else { return };
    for (muestra, nombre) in [
        ("factura.pdf", "factura.pdf"),
        ("largo.pdf", "largo.pdf"),
        ("formulario.pdf", "formulario.pdf"),
        ("firmas/valida.pdf", "previa.pdf"),
        ("protegido.pdf", "protegido.pdf"),
    ] {
        let clave = if muestra == "protegido.pdf" { "pidi" } else { "" };
        let ruta = m.copia(muestra, nombre);
        let antes = fs::read(&ruta).unwrap();
        let (d, l) = (Documento::leer(&ruta, None, clave).unwrap(), leer_tarjeta().unwrap());
        assert_eq!(l.persona.nombre.to_uppercase(), "ANDREA MUÑOZ VEGA");
        assert_eq!(l.pin, Intentos::Todos);
        let (pasos, destino) = (RefCell::new(vec![]), destino_para(&ruta));
        firmar(&d, &l, "123456", &cual(DISENO), SITIO, &destino, &|a| pasos.borrow_mut().push(a))
            .unwrap();
        assert!(!pasos.borrow().is_empty());
        assert!(pasos.borrow().iter().all(|&a| !textos::avance(Some(a)).is_empty()));
        assert_eq!(fs::read(&ruta).unwrap(), antes, "{nombre}");
        assert!(fs::read(&destino).unwrap().starts_with(&antes), "{nombre}");
    }
    // Y otra firma sobre una copia ya firmada.
    let segunda = probar(&m.0.join("firmados/factura-firmado.pdf"), "123456").unwrap();
    assert!(segunda.ends_with("factura-firmado-2.pdf"));
}

#[test]
fn el_pin_se_manda_una_sola_vez() {
    let Some(m) = Mesa::nueva() else { return };
    let ruta = m.copia("factura.pdf", "pin.pdf");
    // Cada intento gasta exactamente uno: el tercero la bloquea, y ya no se prueba más.
    assert_eq!(probar(&ruta, "000000"), Err(Fallo::PinMal));
    assert_eq!(leer_tarjeta().unwrap().pin, Intentos::Menos);
    assert_eq!(probar(&ruta, "000000"), Err(Fallo::PinMal));
    assert_eq!(leer_tarjeta().unwrap().pin, Intentos::Uno);
    assert_eq!(probar(&ruta, "000000"), Err(Fallo::PinMal));
    assert_eq!(leer_tarjeta().err(), Some(Fallo::PinBloqueado));
    assert_eq!(probar(&ruta, "123456"), Err(Fallo::PinBloqueado));
    assert!(!destino_para(&ruta).ends_with("pin-firmado-2.pdf"));
    m.tarjeta("intentos", None);
}

#[test]
fn si_no_se_puede_no_gasta_el_pin() {
    let Some(m) = Mesa::nueva() else { return };
    let ruta = m.copia("factura.pdf", "fallos.pdf");
    m.tarjeta("intentos", Some("2"));
    let intactos = || fs::read_to_string(m.0.join("tarjeta/intentos")).unwrap() == "2";

    m.modo("revocado");
    assert_eq!(probar(&ruta, "123456"), Err(Fallo::CertificadoAnulado));
    m.modo("");

    // Se cambia la tarjeta después de mostrar a nombre de quién se firma.
    let (d, l) = (Documento::leer(&ruta, None, "").unwrap(), leer_tarjeta().unwrap());
    let (crt, guardado) = (m.0.join("tarjeta/firma.crt"), m.0.join("tarjeta/guardado.crt"));
    fs::copy(&crt, &guardado).unwrap();
    fs::copy(m.0.join("tarjeta/vecina.crt"), &crt).unwrap();
    let r = firmar(&d, &l, "123456", &cual(DISENO), SITIO, &destino_para(&ruta), &|_| ());
    fs::rename(&guardado, &crt).unwrap();
    assert_eq!(r, Err(Fallo::OtraTarjeta));

    m.tarjeta("sin-tarjeta", Some(""));
    assert_eq!(leer_tarjeta().err(), Some(Fallo::SinTarjeta));
    assert_eq!(
        firmar(&d, &l, "123456", &cual(DISENO), SITIO, &destino_para(&ruta), &|_| ()),
        Err(Fallo::SinTarjeta)
    );
    m.tarjeta("sin-tarjeta", None);

    let ocupado = m.copia("factura.pdf", "ocupado.pdf");
    assert_eq!(
        firmar(&d, &l, "123456", &cual(DISENO), SITIO, &ocupado, &|_| ()),
        Err(Fallo::YaExiste)
    );
    assert!(intactos());

    // El sello se pide después de firmar: acá sí se usó el PIN, pero no queda ninguna copia a medias.
    m.modo("sin sello");
    let r = probar(&ruta, "123456");
    m.modo("");
    assert!(matches!(r, Err(Fallo::SinServicio(_))), "{r:?}");
    assert!(!m.0.join("firmados/fallos-firmado.pdf").exists());
}

#[test]
fn dibuja_el_aviso() {
    let Some(m) = Mesa::nueva() else { return };
    let ruta = m.copia("factura.pdf", "aviso.pdf");
    let (d, l) = (Documento::leer(&ruta, None, "").unwrap(), leer_tarjeta().unwrap());
    let pdfium = std::env::var("PIDI_PRUEBA_PDFIUM").unwrap();
    let aviso = Aviso::con_tarjeta(&d, &l);
    let (medidas, a) = aviso.dibujar(Path::new(&pdfium), DISENO).unwrap();
    assert_eq!((a.ancho, a.alto), ((medidas.0 * 4.0) as usize, (medidas.1 * 4.0) as usize));
    // Ocupa todo el recuadro: no queda papel a la vista en las esquinas.
    let punto = |x: usize, y: usize| &a.pixeles[(y * a.ancho + x) * 4..][..3];
    for (x, y) in [(0, 0), (a.ancho - 1, 0), (a.ancho - 1, a.alto - 1)] {
        assert_ne!(punto(x, y), [255; 3], "{x} {y}");
    }
    // La roseta tapa la página; el trazo solo tiene tinta, y lo demás se va a seguir leyendo.
    let tapa = |d: &pidi_nucleo::complemento::Dibujo| {
        d.pixeles.as_chunks::<4>().0.iter().filter(|p| p[3] == 255).count() * 100
            / (d.ancho * d.alto)
    };
    let (_, trazo) = aviso.dibujar(Path::new(&pdfium), 3).unwrap();
    assert!(a.opaco() && tapa(&trazo) < 40, "{} {}", tapa(&a), tapa(&trazo));
    assert_eq!(trazo.pixeles[trazo.pixeles.len() - 4..], [255, 255, 255, 0]);
    // Para mirarlo.
    let mut ppm = format!("P6 {} {} 255\n", a.ancho, a.alto).into_bytes();
    a.pixeles.as_chunks::<4>().0.iter().for_each(|p| ppm.extend([p[2], p[1], p[0]]));
    fs::write(m.0.join("aviso.ppm"), ppm).unwrap();
    // Las muestras son los doce, en chico, y no hay dos iguales.
    let antes = std::time::Instant::now();
    let todas: Vec<_> =
        (0..disenos::CUANTOS).map(|n| aviso.muestra(Path::new(&pdfium), n).unwrap()).collect();
    println!("{} muestras en {:?}", todas.len(), antes.elapsed());
    for (n, d) in todas.iter().enumerate() {
        assert_eq!((d.ancho, d.alto), (399, 144));
        assert!(!todas[..n].contains(d), "{n}");
    }
}

/// Después los revisa pyHanko, como a los demás.
#[test]
fn firma_con_cualquier_diseno() {
    let Some(m) = Mesa::nueva() else { return };
    let l = leer_tarjeta().unwrap();
    // También con la firma manuscrita de cada persona, que acá es una onda.
    let mut mano = Trazos::default();
    mano.empezar((40.0, 80.0), 0);
    (1..80).for_each(|i| {
        let x = i as f32 * 4.0;
        mano.seguir((40.0 + x, 80.0 + (x / 15.0).sin() * 40.0), i * 8);
    });
    let png = mano.imagen().unwrap().png(AZUL).unwrap();
    disenos::poner_mia(Some(FirmaPropia::nueva(png, Ajustes::default()).unwrap()));
    assert_eq!(disenos::hay().count(), disenos::CUANTOS + 1);
    for n in disenos::hay() {
        let ruta = m.copia("factura.pdf", &format!("diseno-{}.pdf", disenos::clave(n)));
        let d = Documento::leer(&ruta, None, "").unwrap();
        firmar(&d, &l, "123456", &cual(n), SITIO, &destino_para(&ruta), &|_| ()).unwrap();
    }
}
