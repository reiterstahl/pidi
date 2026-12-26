//! Pruebas con PDFium de verdad y los PDF de muestras/. Antes: tools/pdfium.sh

use pidi_nucleo::vista::{
    Ajuste, Area, Encuadre, Posicion, Presentacion, Puesto, disponer, encuadrar, faltantes,
};
use pidi_nucleo::{Documento, Fallo, Mapa, Motor, Pedido, Respuesta, Trabajador};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

const AREA: Area = Area { ancho: 1000, alto: 1000, ppp: 96 };

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn muestra(nombre: &str) -> PathBuf {
    raiz().join("muestras").join(nombre)
}

fn pdfium() -> PathBuf {
    raiz().join(if cfg!(windows) {
        "terceros/pdfium/win-x64/bin/pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "terceros/pdfium/mac-arm64/lib/libpdfium.dylib"
    } else {
        "terceros/pdfium/linux-x64/lib/libpdfium.so"
    })
}

fn motor() -> Motor {
    Motor::cargar(&pdfium()).unwrap()
}

fn dibujar(d: &mut Documento, pagina: usize, ajuste: Ajuste) -> Mapa {
    let e = encuadrar(d.hoja(pagina).unwrap(), ajuste, Posicion::Inicio, AREA);
    lo_visible(d, pagina, e, &|| false).unwrap()
}

fn lo_visible(
    d: &mut Documento,
    pagina: usize,
    lugar: Encuadre,
    p: &dyn Fn() -> bool,
) -> Option<Mapa> {
    let puesto = Puesto { pagina, lugar };
    d.dibujar(&puesto, &puesto.pieza(AREA, (0, 0)).unwrap(), p).unwrap()
}

/// Color RGB en una posición relativa, de 0 a 1.
fn color(m: &Mapa, x: f32, y: f32) -> [u8; 3] {
    let i = (y * m.alto as f32) as usize * m.ancho + (x * m.ancho as f32) as usize;
    [m.pixeles[i * 4 + 2], m.pixeles[i * 4 + 1], m.pixeles[i * 4]]
}

fn oscuros(m: &Mapa) -> usize {
    m.pixeles.chunks(4).filter(|p| p[0] < 128 && p[1] < 128 && p[2] < 128).count()
}

#[test]
fn muestra_el_contenido_de_todos_los_documentos() {
    let m = motor();
    for (nombre, paginas) in [
        ("factura.pdf", 1),
        ("factura-sin-fuentes.pdf", 1),
        ("escaneo.pdf", 1),
        ("informe.pdf", 16),
        ("largo.pdf", 800),
    ] {
        let mut d = m.abrir(&muestra(nombre)).unwrap();
        assert_eq!(d.paginas(), paginas, "{nombre}");
        let mapa = dibujar(&mut d, 0, Ajuste::Pagina);
        // El centro del bloque magenta del patrón, y texto alrededor.
        let c = color(&mapa, 245.0 / 595.3, 155.0 / 841.9);
        assert!(c[0] > 230 && c[1] < 40 && c[2] > 230, "{nombre}: {c:?}");
        assert!(oscuros(&mapa) > 3000, "{nombre}: {}", oscuros(&mapa));
        assert!(color(&mapa, 0.01, 0.99)[0] > 225, "{nombre}: el papel es claro");
    }
}

#[test]
fn respeta_tamano_y_rotacion() {
    let mut d = motor().abrir(&muestra("tamanos.pdf")).unwrap();
    let hojas: Vec<(i32, i32)> = (0..d.paginas())
        .map(|i| d.hoja(i).map(|(w, h)| (w.round() as i32, h.round() as i32)).unwrap())
        .collect();
    assert_eq!(
        hojas,
        [(595, 842), (842, 595), (612, 792), (420, 595), (227, 900), (2384, 3370), (243, 153)]
    );
    for i in 0..d.paginas() {
        assert_eq!(d.tamano(i), Some(d.hoja(i).unwrap()), "sin interpretarla mide lo mismo");
        let m = dibujar(&mut d, i, Ajuste::Pagina);
        // La esquina mide un 15 % del lado corto.
        let (w, h) = d.hoja(i).unwrap();
        let (x, y) = (0.05 * w.min(h) / w, 0.05 * w.min(h) / h);
        let ([r, g, b], [r2, ..]) = (color(&m, x, y), color(&m, 1.0 - x, 1.0 - y));
        assert!(r > 240 && (60..100).contains(&g) && b < 70, "página {i}: {r} {g} {b}");
        assert!(r2 == 255, "página {i}: la esquina opuesta es blanca");
    }
}

#[test]
fn ampliar_solo_dibuja_lo_visible() {
    let mut d = motor().abrir(&muestra("factura.pdf")).unwrap();
    let m = dibujar(&mut d, 0, Ajuste::Zoom(32.0));
    assert!(m.ancho <= 1000 && m.alto <= 1000);
    // La parte ampliada coincide con la misma zona de la página entera: el bloque magenta.
    let hoja = d.hoja(0).unwrap();
    let k = 4.0 * AREA.natural();
    let e = encuadrar(hoja, Ajuste::Zoom(4.0), Posicion::En(-200.0 * k, -140.0 * k), AREA);
    let m = lo_visible(&mut d, 0, e, &|| false).unwrap();
    assert_eq!(color(&m, 0.05, 0.05), [255, 0, 255]);
}

#[test]
fn los_campos_de_un_formulario_se_ven() {
    let mut d = motor().abrir(&muestra("formulario.pdf")).unwrap();
    let m = dibujar(&mut d, 0, Ajuste::Pagina);
    // Dentro del campo: x de 155 a 300 y y de 125 a 148 puntos desde arriba.
    let mut tinta = 0;
    for i in 0..200 {
        for j in 0..30 {
            let c = color(&m, (155.0 + i as f32 * 0.7) / 595.3, (126.0 + j as f32 * 0.7) / 841.9);
            tinta += (c[0] < 110) as u32;
        }
    }
    assert!(tinta > 100, "{tinta}");
}

#[test]
fn cada_problema_tiene_su_nombre() {
    let m = motor();
    let falla = |n: &str| m.abrir(&muestra(n)).err();
    assert_eq!(falla("no-existe.pdf"), Some(Fallo::NoExiste));
    assert_eq!(falla("vacio.pdf"), Some(Fallo::Vacio));
    assert_eq!(falla("danado.pdf"), Some(Fallo::Danado));
    assert_eq!(falla("protegido.pdf"), Some(Fallo::Protegido));
    assert!(falla("").is_some(), "una carpeta no es un PDF");
    let mut d = m.abrir(&muestra("factura.pdf")).unwrap();
    assert_eq!(d.hoja(7).err(), Some(Fallo::Pagina(7)));
    assert!(d.hoja(0).is_ok(), "una página que falla no arruina el documento");
    drop((d, m));
    let ajena = Motor::cargar(&muestra("factura.pdf")).err();
    assert!(matches!(ajena, Some(Fallo::Motor(_))));
}

#[test]
fn abre_rutas_con_espacios_y_unicode() {
    let carpeta =
        std::env::temp_dir().join(format!("pidi prueba ñandú 東京 {}", std::process::id()));
    std::fs::create_dir_all(&carpeta).unwrap();
    let ruta = carpeta.join("Factura № 1 – año 2026 😀.pdf");
    std::fs::copy(muestra("factura.pdf"), &ruta).unwrap();
    assert_eq!(motor().abrir(&ruta).unwrap().paginas(), 1);
    std::fs::remove_dir_all(carpeta).unwrap();
}

#[test]
fn abandona_un_dibujo_que_ya_no_interesa() {
    let mut d = motor().abrir(&muestra("informe.pdf")).unwrap();
    let e = encuadrar(d.hoja(0).unwrap(), Ajuste::Pagina, Posicion::Inicio, AREA);
    assert!(lo_visible(&mut d, 0, e, &|| true).is_none());
    // Y el siguiente sale completo.
    let m = lo_visible(&mut d, 0, e, &|| false).unwrap();
    assert!(oscuros(&m) > 3000);
}

fn pedido(pagina: usize) -> Pedido {
    Pedido {
        pagina,
        presentacion: Presentacion::default(),
        ajuste: Ajuste::Pagina,
        posicion: Posicion::Inicio,
        area: AREA,
        franja: 32,
        tengo: vec![],
        alrededor: false,
    }
}

const ESPERA: Duration = Duration::from_secs(20);

#[test]
fn un_archivo_malo_no_impide_abrir_otro() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    for malo in ["danado.pdf", "protegido.pdf", "no-existe.pdf"] {
        let turno = t.abrir(muestra(malo), pedido(0));
        let r = rx.recv_timeout(ESPERA).unwrap();
        assert!(matches!(r, Respuesta::Fallo { .. }) && r.turno() == turno, "{malo}");
        // Sin documento abierto, un pedido de página no responde nada.
        t.pedir(pedido(0));
        let turno = t.abrir(muestra("factura.pdf"), pedido(0));
        let r = rx.recv_timeout(ESPERA).unwrap();
        assert!(matches!(r, Respuesta::Abierto { paginas: 1, .. }) && r.turno() == turno);
        let r = rx.recv_timeout(ESPERA).unwrap();
        assert!(matches!(r, Respuesta::Lugar { .. }) && r.turno() == turno);
        let r = rx.recv_timeout(ESPERA).unwrap();
        assert!(matches!(r, Respuesta::Pagina { .. }) && r.turno() == turno);
    }
}

#[test]
fn de_una_rafaga_queda_lo_ultimo() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    let mut ultimo = 0;
    for vuelta in 0..60 {
        if vuelta % 20 == 0 {
            t.abrir(muestra("informe.pdf"), pedido(0));
        }
        if vuelta == 50 {
            t.abrir(muestra("largo.pdf"), pedido(0));
        }
        ultimo = t.pedir(pedido(if vuelta >= 50 { 700 + vuelta } else { vuelta % 16 }));
        std::thread::sleep(Duration::from_millis(vuelta as u64 % 4));
    }
    let mut dibujadas = 0;
    loop {
        let r = rx.recv_timeout(ESPERA).expect("falta la última página");
        assert!(r.turno() <= ultimo);
        if let Respuesta::Pagina { turno, pieza, mapa: Some(mapa) } = r {
            dibujadas += 1;
            if turno == ultimo {
                assert_eq!(pieza.pagina, 759);
                assert!(oscuros(&mapa) > 3000);
                break;
            }
        }
    }
    assert!(dibujadas <= 60);
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "no queda nada pendiente");
}

/// Al bajar por un documento continuo no se repite lo dibujado, y todo coincide con la hoja sola.
#[test]
fn continuas_se_dibujan_por_piezas() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    let continua = Presentacion { continua: true, doble: false };
    let ver = |y| Pedido {
        presentacion: continua,
        ajuste: Ajuste::Ancho,
        posicion: Posicion::En(0.0, y),
        alrededor: true,
        ..pedido(3)
    };
    t.abrir(muestra("informe.pdf"), ver(0.0));
    let mut tengo = vec![];
    let mut mapas = vec![];
    let mut hoja = (0.0, 0.0);
    let mut pedidos = 0;
    for y in 0..40 {
        let y = -40.0 * y as f32;
        let area = AREA;
        let lugar = |h| {
            disponer(continua, 16, Ajuste::Ancho, 3, Posicion::En(0.0, y), area, &mut |_| Some(h))
                .unwrap()
        };
        if y < 0.0 {
            if faltantes(&lugar(hoja), area, &tengo) == (vec![], vec![]) {
                continue;
            }
            t.pedir(Pedido { tengo: tengo.clone(), ..ver(y) });
            pedidos += 1;
        }
        // Hasta que no falte nada.
        while hoja == (0.0, 0.0) || faltantes(&lugar(hoja), area, &tengo) != (vec![], vec![]) {
            match rx.recv_timeout(ESPERA).expect("faltan piezas") {
                Respuesta::Lugar { fila, hojas, .. } => {
                    assert_eq!(fila, 3);
                    hoja = hojas.iter().find(|h| h.0 == 3).unwrap().1;
                }
                Respuesta::Pagina { pieza, mapa, .. } => {
                    let mapa = mapa.unwrap();
                    assert_eq!(
                        (mapa.ancho, mapa.alto),
                        (pieza.ancho as usize, pieza.alto as usize)
                    );
                    assert!(!tengo.iter().any(|t| t.cubre(&pieza)), "repetida: {pieza:?}");
                    tengo.push(pieza);
                    mapas.push(mapa);
                }
                _ => {}
            }
        }
    }
    drop(t);
    assert!((2..12).contains(&pedidos), "{pedidos} pedidos para 40 pasos");
    // Cada pieza es igual a esa parte de la página dibujada entera.
    let mut d = motor().abrir(&muestra("informe.pdf")).unwrap();
    for (z, m) in tengo.iter().zip(&mapas) {
        let lugar = encuadrar(hoja, Ajuste::Ancho, Posicion::Inicio, AREA);
        let puesto = Puesto { pagina: z.pagina, lugar };
        let todo = puesto.pieza(AREA, (0, 100_000)).unwrap();
        let entera = d.dibujar(&puesto, &todo, &|| false).unwrap().unwrap();
        let i = (z.y as usize + m.alto / 2) * entera.ancho * 4;
        let j = m.alto / 2 * m.ancho * 4;
        let distintos = (0..m.ancho * 4)
            .filter(|k| entera.pixeles[i + k].abs_diff(m.pixeles[j + k]) > 24)
            .count();
        assert!(distintos < 40, "{z:?}: {distintos}");
    }
}

/// Un PDF que nombra fuentes sin traerlas, una por línea.
fn con_fuentes(nombres: &[&str]) -> PathBuf {
    let mut texto = String::new();
    let mut fuentes = String::new();
    let mut objetos = vec![String::new(); 4];
    for (i, n) in nombres.iter().enumerate() {
        let y = 780 - 34 * i;
        texto += &format!("BT /F{i} 22 Tf 40 {y} Td (Veloz murcielago 0123 {i}) Tj ET\n");
        fuentes += &format!("/F{i} {} 0 R ", 5 + i);
        let tipo = if i % 2 == 0 { "TrueType" } else { "Type1" };
        objetos
            .push(format!("<</Type/Font/Subtype/{tipo}/BaseFont/{n}/Encoding/WinAnsiEncoding>>"));
    }
    objetos[0] = "<</Type/Catalog/Pages 2 0 R>>".into();
    objetos[1] = "<</Type/Pages/Kids[3 0 R]/Count 1>>".into();
    objetos[2] = format!(
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Contents 4 0 R/Resources<</Font<<{fuentes}>>>>>>"
    );
    objetos[3] = format!("<</Length {}>>stream\n{texto}endstream", texto.len());
    let mut pdf = String::from("%PDF-1.7\n");
    let mut lugares = String::new();
    for (i, o) in objetos.iter().enumerate() {
        lugares += &format!("{:010} 00000 n \n", pdf.len());
        pdf += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let (n, x) = (objetos.len() + 1, pdf.len());
    pdf += &format!(
        "xref\n0 {n}\n0000000000 65535 f \n{lugares}trailer<</Size {n}/Root 1 0 R>>\nstartxref\n{x}\n%%EOF"
    );
    let ruta = std::env::temp_dir().join(format!("pidi-fuentes-{n}-{}.pdf", std::process::id()));
    std::fs::write(&ruta, pdf).unwrap();
    ruta
}

/// En Windows, Pidi evita la lista de fuentes del sistema. Las páginas tienen que salir idénticas.
#[test]
fn sin_la_lista_de_fuentes_se_ve_igual() {
    let basicas = con_fuentes(&[
        "Helvetica",
        "Helvetica-Bold",
        "Arial",
        "ArialMT",
        "Arial-BoldMT",
        "Arial,Italic",
        "Times-Roman",
        "TimesNewRomanPSMT",
        "TimesNewRoman,Bold",
        "Courier",
        "CourierNew",
        "CourierNewPS-BoldMT",
        "Symbol",
        "ZapfDingbats",
    ]);
    let raras = con_fuentes(&[
        "Helvetica",
        "SegoeUI",
        "Verdana",
        "DejaVuSans-Bold",
        "Georgia-Bold",
        "ComicSansMS",
        "Calibri",
        "Tahoma",
        "MS-Gothic",
        "NoExiste-Italic",
        "ABCDEF+Consolas",
    ]);
    let mut casos: Vec<PathBuf> =
        ["factura", "factura-sin-fuentes", "escaneo", "informe", "formulario", "tamanos"]
            .map(|n| muestra(&format!("{n}.pdf")))
            .into();
    casos.extend(["valida", "dos-firmas"].map(|n| muestra(&format!("firmas/{n}.pdf"))));
    casos.extend([basicas.clone(), raras.clone()]);
    let paginas = |con_lista: bool, ruta: &PathBuf| {
        // Un motor nuevo por documento: la lista, una vez pedida, queda.
        let m = motor();
        if con_lista {
            m.listar_fuentes();
        }
        let mut d = m.abrir(ruta).unwrap();
        let n = d.paginas().min(3);
        (0..n).map(|i| dibujar(&mut d, i, Ajuste::Ancho).pixeles).collect::<Vec<_>>()
    };
    for ruta in &casos {
        assert!(paginas(false, ruta) == paginas(true, ruta), "{}", ruta.display());
    }
    std::fs::remove_file(basicas).unwrap();
    std::fs::remove_file(raras).unwrap();
}
