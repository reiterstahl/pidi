//! El lector con PDFium de verdad y sin ventana.

use super::*;
use std::sync::mpsc::{Receiver, channel};

fn raiz() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pdfium() -> PathBuf {
    raiz().join(if cfg!(windows) {
        "terceros/pdfium/win-x64/bin/pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "terceros/pdfium/mac-univ/lib/libpdfium.dylib"
    } else {
        "terceros/pdfium/linux-x64/lib/libpdfium.so"
    })
}

const MARCO: Marco = Marco { area: Area { ancho: 1200, alto: 800, ppp: 96 }, franja: 40 };

struct Mesa {
    l: Lector,
    rx: Receiver<Respuesta>,
}

impl Mesa {
    fn con(gustos: Gustos) -> Self {
        let (tx, rx) = channel();
        let trabajador = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
        let mut l = Lector::nuevo(trabajador, MARCO, gustos);
        l.ya_se_ve();
        Self { l, rx }
    }

    fn nueva(continua: bool) -> Self {
        let presentacion = Presentacion { continua, doble: false };
        Self::con(Gustos { presentacion, suave: false, marcadores: true, ajuste: Ajuste::Legible })
    }

    fn abrir(&mut self, nombre: &str) {
        self.l.abrir(raiz().join("muestras").join(nombre));
    }

    /// Atiende respuestas hasta que se cumpla.
    fn hasta(&mut self, que: &str, listo: impl Fn(&Lector) -> bool) {
        let plazo = Instant::now() + Duration::from_secs(20);
        while !listo(&self.l) {
            let queda = plazo.saturating_duration_since(Instant::now());
            let r = self.rx.recv_timeout(queda);
            self.l.recibir(r.unwrap_or_else(|_| panic!("no llega: {que}")));
        }
    }

    fn quieto(&mut self, pagina: usize) {
        self.hasta(&format!("la página {pagina}"), |l| {
            l.estado().pagina == pagina && l.lista() && l.esperando.is_none()
        });
    }
}

#[test]
fn abre_se_mueve_y_vuelve() {
    let mut m = Mesa::nueva(false);
    assert_eq!(m.l.estado(), Estado::default());
    m.abrir("informe.pdf");
    m.quieto(1);
    let e = m.l.estado();
    assert_eq!((e.paginas, e.hay_mas, e.firmado), (16, true, false));
    assert!(m.l.cambios().hojas && m.l.hay_pagina());
    let hojas = m.l.por_pintar();
    assert!(hojas.len() == 1 && hojas[0].lamina.is_some() && !hojas[0].mala);

    m.l.hacer(Paso::Siguiente);
    m.quieto(2);
    m.l.hacer(Paso::Ultima);
    m.quieto(16);
    assert!(!m.l.estado().hay_mas);
    m.l.saltar(5);
    m.quieto(5);
    m.l.hacer(Paso::Primera);
    m.quieto(1);

    // Alrededor de un punto: lo que está ahí no se mueve.
    let antes = m.l.por_pintar()[0].lugar;
    m.l.acercar(2.0, (600.0, 400.0));
    m.quieto(1);
    let ahora = m.l.por_pintar()[0].lugar;
    let en = |e: &Encuadre| (400.0 - e.y as f32) / e.escala;
    assert!((en(&antes) - en(&ahora)).abs() < 1.5 && ahora.ancho > antes.ancho * 19 / 10);
    m.l.hacer(Paso::TamanoReal);
    m.quieto(1);
    assert_eq!(m.l.estado().zoom, Some(100));
}

#[test]
fn en_las_continuas_la_pagina_es_la_del_medio() {
    let mut m = Mesa::nueva(true);
    m.abrir("largo.pdf");
    m.quieto(1);
    m.l.hacer(Paso::Pagina);
    m.quieto(1);
    let alto = m.l.por_pintar()[0].lugar.alto;
    m.l.rodar(0, -alto, false);
    m.quieto(2);
    assert!(m.l.por_pintar().len() >= 2);
    // Deslizándose se llega al mismo lugar.
    m.l.alternar_suave();
    m.l.hacer(Paso::Siguiente);
    assert!(m.l.en_movimiento());
    while m.l.en_movimiento() {
        std::thread::sleep(Duration::from_millis(5));
        m.l.avanzar();
    }
    m.quieto(3);
    assert_eq!(m.l.por_pintar().iter().find(|h| h.pagina == 2).unwrap().lugar.y, 10);
}

#[test]
fn contra_el_borde_pasa_de_hoja() {
    let mut m = Mesa::nueva(false);
    m.abrir("informe.pdf");
    m.quieto(1);
    m.l.hacer(Paso::Pagina);
    m.quieto(1);
    std::thread::sleep(PAUSA);
    m.l.rodar(0, -70, true);
    assert_eq!(m.l.estado().pagina, 1, "con la inercia no pasa");
    m.l.rodar(0, -40, false);
    assert_eq!(m.l.estado().pagina, 1, "un empujoncito no alcanza");
    m.l.rodar(0, -40, false);
    m.quieto(2);
}

#[test]
fn elige_copia_y_busca() {
    let mut m = Mesa::nueva(false);
    m.abrir("largo.pdf");
    m.quieto(1);
    m.hasta("el texto", |l| l.sobre_texto_en_algun_lado().is_some());
    let (x, y) = m.l.sobre_texto_en_algun_lado().unwrap();
    assert!(m.l.empezar_seleccion(x, y, Unidad::Renglon, false) && m.l.hay_seleccion());
    assert!(!m.l.por_pintar()[0].resaltes.is_empty());
    assert!(m.l.copiar());
    m.hasta("la copia", |l| l.cambios.copia.is_some());
    let copia = m.l.cambios().copia.unwrap().unwrap();
    assert!(!copia.texto.trim().is_empty());
    assert!(m.l.soltar_seleccion() && !m.l.hay_seleccion());

    m.l.buscar("de 800".into());
    m.hasta("lo buscado", |l| l.cuenta().ends_with("800"));
    assert_eq!(m.l.cuenta(), "1 de 800");
    m.l.otro_hallazgo(true);
    m.quieto(2);
    m.l.otro_hallazgo(false);
    m.l.otro_hallazgo(false);
    m.quieto(800);
    assert_eq!(m.l.cuenta(), "800 de 800");
    m.l.dejar_de_buscar();
    assert_eq!(m.l.cuenta(), "");
}

#[test]
fn el_indice_le_quita_lugar_y_se_sigue() {
    let mut m = Mesa::nueva(false);
    m.abrir("marcadores.pdf");
    m.quieto(1);
    m.hasta("el índice", |l| l.cambios.indice.is_some());
    let marcadores = m.l.cambios().indice.unwrap();
    assert_eq!((m.l.bordes(), m.l.estado().indice), ((264, 0), Some(true)));
    let meta = marcadores.iter().rev().find_map(|x| x.meta).unwrap();
    m.l.ir_al_marcador(meta);
    m.quieto(meta.pagina + 1);
    assert_eq!(m.l.leyendo(), None, "queda señalado el que se eligió");
    m.l.hacer(Paso::Primera);
    m.quieto(1);
    assert_eq!(m.l.leyendo().unwrap().0, 0);
    assert!(m.l.alternar_indice());
    assert_eq!((m.l.bordes(), m.l.estado().indice), ((0, 0), Some(false)));
    // Uno sin índice no deja nada del anterior.
    m.abrir("factura.pdf");
    m.quieto(1);
    assert_eq!((m.l.estado().indice, m.l.alternar_indice()), (None, false));
}

#[test]
fn sin_el_indice_y_otra_vez_con_el_queda_igual() {
    for continua in [false, true] {
        let mut m = Mesa::nueva(continua);
        m.abrir("marcadores.pdf");
        m.quieto(1);
        m.hasta("el índice", |l| l.cambios.indice.is_some());
        m.l.hacer(Paso::Ancho);
        m.quieto(1);
        let lugar = |m: &Mesa| m.l.doc.as_ref().unwrap().lugar.as_ref().unwrap().encuadre;
        let antes = lugar(&m);
        m.l.alternar_indice();
        let sin = lugar(&m);
        assert!(sin.ancho > antes.ancho && sin.y == antes.y, "{antes:?} {sin:?}");
        m.l.alternar_indice();
        assert_eq!(lugar(&m), antes);
    }
}

#[test]
fn pide_la_contrasena_y_explica_lo_que_falla() {
    let mut m = Mesa::nueva(false);
    m.abrir("protegido.pdf");
    m.hasta("que la pida", |l| l.aviso() == Some(&Aviso::Clave { mala: false }));
    assert_eq!(m.l.nombre(), Some("protegido.pdf"));
    m.l.entrar("mala".into());
    m.hasta("que diga que no es", |l| l.aviso() == Some(&Aviso::Clave { mala: true }));
    m.l.entrar("pidi".into());
    m.quieto(1);
    assert_eq!(m.l.aviso(), None);
    m.abrir("no-existe.pdf");
    m.hasta("la explicación", |l| matches!(l.aviso(), Some(Aviso::Fallo { .. })));
    assert!(!m.l.hay_documento() && m.l.por_pintar().is_empty());
    m.abrir("factura.pdf");
    m.quieto(1);
    assert_eq!(m.l.aviso(), None);
}

#[test]
fn la_franja_va_solo_si_esta_firmado() {
    let mut m = Mesa::nueva(false);
    m.abrir("firmas/valida.pdf");
    m.quieto(1);
    assert!(m.l.estado().firmado);
    assert_eq!(m.l.bordes(), (0, 40));
    // Achicar la ventana conserva lo que se leía.
    m.l.medir(Marco { area: Area { ancho: 700, alto: 500, ppp: 96 }, ..MARCO });
    m.quieto(1);
    assert_eq!(m.l.area(), Area { ancho: 700, alto: 460, ppp: 96 });
}

#[test]
fn abre_lo_que_entrega_otra_aplicacion() {
    let archivo = |n: &str| File::open(raiz().join("muestras").join(n)).unwrap();
    let mut m = Mesa::nueva(true);
    m.l.abrir_archivo("De otro lado.pdf".into(), archivo("informe.pdf"));
    m.quieto(1);
    assert_eq!(m.l.nombre(), Some("De otro lado.pdf"));

    // La contraseña se prueba con el mismo archivo: por la ruta no se lo encontraría.
    m.l.abrir_archivo("Cerrado.pdf".into(), archivo("protegido.pdf"));
    m.hasta("que pida la contraseña", |l| l.aviso() == Some(&Aviso::Clave { mala: false }));
    assert_eq!(m.l.nombre(), Some("Cerrado.pdf"));
    m.l.entrar("no es".into());
    m.hasta("que la rechace", |l| l.aviso() == Some(&Aviso::Clave { mala: true }));
    m.l.entrar("pidi".into());
    m.quieto(1);
}

#[test]
fn de_vuelta_al_ancho_sigue_al_girar() {
    let presentacion = Presentacion { continua: true, doble: false };
    let ajuste = Ajuste::Ancho;
    let mut m = Mesa::con(Gustos { presentacion, suave: false, marcadores: false, ajuste });
    m.abrir("informe.pdf");
    m.quieto(1);
    let ancho = |m: &Mesa| m.l.por_pintar()[0].lugar.ancho;
    let justo = ancho(&m);
    // De a poco, como dos dedos.
    for _ in 0..200 {
        m.l.acercar(1.005, (300.0, 200.0));
    }
    assert!(ancho(&m) > 5 * justo / 2, "{} de {justo}", ancho(&m));
    m.l.acercar(2.5 * justo as f32 / ancho(&m) as f32, (300.0, 200.0));
    m.l.acercar(1.0 / 2.5, (300.0, 200.0));
    assert!(m.l.estado().al_ancho);
    m.l.medir(Marco { area: Area { ancho: 800, alto: 1200, ppp: 96 }, franja: 0 });
    assert_eq!(ancho(&m), 780);
}
