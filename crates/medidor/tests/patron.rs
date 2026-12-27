//! El detector contra los PDF de verdad, dibujados como los mostraría un lector.

use medidor::patron::Captura;
use pidi_nucleo::vista::{Ajuste, Area, Posicion, Puesto, encuadrar};
use pidi_nucleo::{Mapa, Motor};
use std::path::PathBuf;

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn dibujar(nombre: &str, zoom: f32) -> Mapa {
    let area = Area { ancho: 1900, alto: 1200, ppp: 96 };
    let m = Motor::cargar(&raiz().join("terceros/pdfium/linux-x64/lib/libpdfium.so")).unwrap();
    let mut d = m.abrir(&raiz().join("muestras").join(nombre), None).unwrap();
    let lugar = encuadrar(d.hoja(0).unwrap(), Ajuste::Zoom(zoom), Posicion::Inicio, area);
    let puesto = Puesto { pagina: 0, lugar };
    let pieza = puesto.pieza(area, (0, 0)).unwrap();
    d.dibujar(&puesto, &pieza, &|| false).unwrap().unwrap()
}

fn captura(m: &Mapa) -> Captura<'_> {
    Captura { datos: &m.pixeles, paso: m.ancho * 4, ancho: m.ancho, alto: m.alto }
}

/// Lo que haría un lector que muestra primero una miniatura estirada.
fn borrosa(m: &Mapa, factor: usize) -> Mapa {
    let mut p = m.pixeles.clone();
    for y in 0..m.alto {
        for x in 0..m.ancho {
            for c in 0..3 {
                let (x0, y0) = (x / factor * factor, y / factor * factor);
                let (mut suma, mut n) = (0, 0);
                for j in y0..(y0 + factor).min(m.alto) {
                    for i in x0..(x0 + factor).min(m.ancho) {
                        suma += m.pixeles[(j * m.ancho + i) * 4 + c] as usize;
                        n += 1;
                    }
                }
                p[(y * m.ancho + x) * 4 + c] = (suma / n) as u8;
            }
        }
    }
    Mapa { pixeles: p, ..*m }
}

#[test]
fn lee_los_documentos_que_se_miden() {
    for nombre in
        ["factura.pdf", "factura-sin-fuentes.pdf", "escaneo.pdf", "informe.pdf", "largo.pdf"]
    {
        for zoom in [0.7, 0.84, 1.0, 1.33, 2.0] {
            let m = dibujar(nombre, zoom);
            let p = captura(&m).buscar().unwrap_or_else(|| panic!("{nombre} al {zoom}"));
            assert!(p.legible, "{nombre} al {zoom}: {p:?}");
            assert!((p.escala / (zoom * 96.0 / 72.0) - 1.0).abs() < 0.02, "{nombre}: {p:?}");
        }
    }
}

#[test]
fn una_vista_previa_borrosa_se_ve_pero_no_se_lee() {
    let m = dibujar("factura.pdf", 1.0);
    let b = borrosa(&m, 6);
    let p = captura(&b).buscar().expect("el bloque se distingue igual");
    assert!(!p.legible);
}

#[test]
fn sin_texto_no_es_legible() {
    let mut m = dibujar("factura.pdf", 1.0);
    let p = captura(&m).buscar().unwrap();
    let desde = p.y + (55.0 * p.escala) as usize;
    let hasta = p.y + (90.0 * p.escala) as usize;
    let fila = m.ancho * 4;
    m.pixeles[desde * fila..hasta * fila].fill(0xFF);
    assert!(!captura(&m).buscar().unwrap().legible);
}

#[test]
fn otras_cosas_no_se_confunden() {
    let blanco = vec![0xFF; 800 * 600 * 4];
    let c = Captura { datos: &blanco, paso: 3200, ancho: 800, alto: 600 };
    assert_eq!(c.buscar(), None);
    // Un cuadrado magenta no tiene la proporción del bloque.
    let mut cuadro = blanco.clone();
    for y in 100..300 {
        for x in 100..300 {
            cuadro[(y * 800 + x) * 4 + 1] = 0;
        }
    }
    assert_eq!(Captura { datos: &cuadro, ..c }.buscar(), None);
}
