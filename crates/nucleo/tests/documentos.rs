//! Pruebas con PDFium de verdad y los PDF de muestras/. Antes: tools/pdfium.sh

use pidi_nucleo::formato::Copiado;
use pidi_nucleo::indice::Marcador;
use pidi_nucleo::texto::Destino;
use pidi_nucleo::vista::{
    Ajuste, Area, Encuadre, Posicion, Presentacion, Puesto, disponer, encuadrar, faltantes,
};
use pidi_nucleo::{
    Apertura, Documento, Fallo, LeyendoIndice, Mapa, Motor, Pedido, Respuesta, Trabajador,
};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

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
        let mut d = m.abrir(&muestra(nombre), None).unwrap();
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
    let mut d = motor().abrir(&muestra("tamanos.pdf"), None).unwrap();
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
    let mut d = motor().abrir(&muestra("factura.pdf"), None).unwrap();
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
    let mut d = motor().abrir(&muestra("formulario.pdf"), None).unwrap();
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
    let falla = |n: &str| m.abrir(&muestra(n), None).err();
    assert_eq!(falla("no-existe.pdf"), Some(Fallo::NoExiste));
    assert_eq!(falla("vacio.pdf"), Some(Fallo::Vacio));
    assert_eq!(falla("danado.pdf"), Some(Fallo::Danado));
    assert_eq!(falla("protegido.pdf"), Some(Fallo::Protegido));
    assert!(falla("").is_some(), "una carpeta no es un PDF");
    let mut d = m.abrir(&muestra("factura.pdf"), None).unwrap();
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
    assert_eq!(motor().abrir(&ruta, None).unwrap().paginas(), 1);
    std::fs::remove_dir_all(carpeta).unwrap();
}

#[test]
fn abandona_un_dibujo_que_ya_no_interesa() {
    let mut d = motor().abrir(&muestra("informe.pdf"), None).unwrap();
    let e = encuadrar(d.hoja(0).unwrap(), Ajuste::Pagina, Posicion::Inicio, AREA);
    assert!(lo_visible(&mut d, 0, e, &|| true).is_none());
    // Y el siguiente sale completo.
    let m = lo_visible(&mut d, 0, e, &|| false).unwrap();
    assert!(oscuros(&m) > 3000);
}

#[test]
fn una_contrasena_abre_y_otra_no() {
    let m = motor();
    let ruta = muestra("protegido.pdf");
    for mala in ["", "Pidi", "otra", "pi\0di"] {
        assert_eq!(m.abrir(&ruta, Some(mala)).err(), Some(Fallo::Protegido), "{mala}");
    }
    for buena in ["pidi", "dueno"] {
        let mut d = m.abrir(&ruta, Some(buena)).unwrap();
        assert!(oscuros(&dibujar(&mut d, 0, Ajuste::Pagina)) > 1000);
        assert!(d.texto(0).unwrap().copiar(0..99).starts_with("Contraseña: pidi"));
    }
    // A un documento sin contraseña no le molesta que se dé una.
    assert!(m.abrir(&muestra("factura.pdf"), Some("pidi")).is_ok());
    let d = m.abrir(&muestra("sin-permisos.pdf"), None).unwrap();
    assert!(!d.copiable() && !d.imprimible());
    let d = m.abrir(&muestra("factura.pdf"), None).unwrap();
    assert!(d.copiable() && d.imprimible());
}

/// Cada página de tamanos.pdf dice cómo es, en el centro.
#[test]
fn el_texto_esta_donde_se_ve() {
    let mut d = motor().abrir(&muestra("tamanos.pdf"), None).unwrap();
    let nombres = ["A4", "A4 girada 90", "Carta girada 180", "A5 apaisada girada 270"];
    for (i, nombre) in nombres.into_iter().enumerate() {
        let m = dibujar(&mut d, i, Ajuste::Pagina);
        for abierta in [true, false] {
            if !abierta {
                (0..7).filter(|n| *n != i).for_each(|n| _ = d.hoja(n));
            }
            let t = d.texto(i).unwrap();
            assert_eq!(t.copiar(0..99).trim(), nombre);
            let c = t.cajas(0..t.largo());
            assert_eq!(c.len(), 1, "{nombre}: {c:?}");
            let (c, (w, h)) = (c[0], t.hoja);
            assert!((c.x0 + c.x1 - w).abs() < 6.0 && c.x1 - c.x0 > c.y1 - c.y0, "{nombre}: {c:?}");
            assert!((h / 2.0 - c.y0) > 0.0 && c.y1 > h / 2.0 - 2.0, "{nombre}: {c:?}");
            // Toda la tinta del centro queda adentro.
            let (mut adentro, mut afuera) = (0, 0);
            for y in 0..m.alto {
                for x in m.ancho / 10..m.ancho * 9 / 10 {
                    let (px, py) = (x as f32 / m.ancho as f32 * w, y as f32 / m.alto as f32 * h);
                    let i = (y * m.ancho + x) * 4;
                    if m.pixeles[i..i + 3].iter().all(|v| *v < 90) {
                        let hay = (c.x0 - 1.0..c.x1 + 1.0).contains(&px)
                            && (c.y0 - 1.0..c.y1 + 1.0).contains(&py);
                        *if hay { &mut adentro } else { &mut afuera } += 1;
                    }
                }
            }
            assert!(adentro > 200 && afuera == 0, "{nombre}: {adentro} y {afuera}");
        }
    }
}

fn pedido(pagina: usize) -> Pedido {
    Pedido {
        pagina,
        presentacion: Presentacion::default(),
        ajuste: Ajuste::Pagina,
        posicion: Posicion::Inicio,
        area: AREA,
        franja: 32,
        indice: 200,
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
/// Lo que llega de una búsqueda: las páginas con resultados, en orden, y si había texto.
fn hallado(rx: &mpsc::Receiver<Respuesta>, numero: u64) -> (Vec<(usize, usize)>, bool) {
    let mut v = vec![];
    loop {
        if let Respuesta::Hallado { busqueda, pagina, letras, fin, .. } =
            rx.recv_timeout(ESPERA).expect("la búsqueda no termina")
            && busqueda == numero
        {
            if !letras.is_empty() {
                v.push((pagina, letras.len()));
            }
            if let Some(f) = fin {
                return (v, f.hay_texto);
            }
        }
    }
}

#[test]
fn busca_en_todo_el_documento_sin_frenar_la_lectura() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    t.abrir(muestra("largo.pdf"), pedido(0));
    // Desde la página que se está leyendo, y dando la vuelta.
    t.buscar(1, "PAGINA 7", 100);
    let turno = t.pedir(pedido(300));
    let (mut dibujada, mut antes) = (false, 0);
    while !dibujada {
        match rx.recv_timeout(ESPERA).unwrap() {
            Respuesta::Pagina { turno: n, .. } => dibujada = n == turno,
            Respuesta::Hallado { .. } => antes += 1,
            _ => {}
        }
    }
    assert!(antes < 5, "la página esperó a la búsqueda: {antes}");
    t.buscar(2, "página 7", 100);
    let (v, hay) = hallado(&rx, 2);
    let paginas: Vec<usize> = v.iter().map(|v| v.0).collect();
    let esperadas = (699..799).chain([6]).chain(69..79);
    assert_eq!(paginas, esperadas.collect::<Vec<_>>());
    assert!(hay);
    // Una nueva reemplaza a la anterior, y con el texto recordado es inmediata.
    t.buscar(3, "de 800", 0);
    let inicio = std::time::Instant::now();
    t.buscar(4, "no está en ninguna", 0);
    assert_eq!(hallado(&rx, 4), (vec![], true));
    assert!(inicio.elapsed() < Duration::from_secs(5));
    t.abrir(muestra("escaneo.pdf"), pedido(0));
    t.buscar(5, "recibo", 0);
    assert_eq!(hallado(&rx, 5), (vec![], false), "un escaneo no tiene texto");
    // Buscar nada, o dejar de buscar, no rompe nada.
    t.buscar(6, "  ", 9);
    assert_eq!(hallado(&rx, 6).0, []);
    t.dejar_de_buscar();
}

#[test]
fn copia_de_varias_paginas() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    let copia = || loop {
        if let Respuesta::Copia { copiado, .. } = rx.recv_timeout(ESPERA).unwrap() {
            return copiado.unwrap();
        }
    };
    t.abrir(Apertura::from(muestra("largo.pdf")), pedido(0));
    t.copiar((9, 0)..(11, 13));
    let Copiado { texto: s, html } = copia();
    assert!(html.contains(">Página 10 de 800</span></p>") && html.contains(">Página 12 de "));
    assert!(s.starts_with("Página 10 de 800\r\n") && s.ends_with("Página 12 de "), "{s}");
    assert!(s.contains("\r\nPágina 11 de 800\r\n") && !s.contains('\u{2}'));
    t.copiar((0, 0)..(usize::MAX, usize::MAX));
    let todo = copia().texto;
    assert!(todo.contains("Página 1 de 800") && todo.contains("Página 800 de 800"));
}

#[test]
fn lo_copiado_conserva_su_formato() {
    let m = motor();
    let mut d = m.abrir(&muestra("factura.pdf"), None).unwrap();
    let html = d.escrito(0).unwrap().html(0..usize::MAX);
    let con =
        |letra: &str| format!("<span style=\"font-family:'DejaVu Sans',sans-serif;{letra}\">");
    assert!(
        html.contains(&(con("font-size:22pt;font-weight:bold") + "FACTURA 000-123</span>")),
        "{html}"
    );
    assert!(html.contains(&(con("font-size:9pt") + "Cliente: Ñandú &amp; Asociados")), "{html}");
    // Los colores, y los enlaces.
    let mut d = m.abrir(&muestra("enlaces.pdf"), None).unwrap();
    let html = d.escrito(0).unwrap().html(0..usize::MAX);
    assert!(html.contains("<a href=\"https://ejemplo.com/a?b=1&amp;c=%22d%20e%22\">"), "{html}");
    assert!(
        html.contains("<a href=\"https://ejemplo.com/escrito\">") && !html.contains("javascript"),
        "{html}"
    );
}

/// El tamaño de la letra puede estar en la letra, en el lugar o repartido entre los dos.
#[test]
fn el_tamano_es_el_que_se_ve() {
    let letras = "BT /F 1 Tf 12 0 0 12 50 700 Tm (uno) Tj ET BT /F 6 Tf 0.8 0 0 rg 0 2 -2 0 300 500 Tm (dos) Tj ET \
                  q 0.5 0 0 0.5 0 0 cm BT /F 30 Tf 1 g 100 800 Td (tres) Tj ET Q";
    let ruta = std::env::temp_dir().join(format!("pidi-tamano-{}.pdf", std::process::id()));
    let mut b = b"%PDF-1.4\n".to_vec();
    for (i, o) in [
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>".into(),
        format!("<</Length {}>>\nstream\n{letras}\nendstream", letras.len()),
        "<</Type/Font/Subtype/Type1/BaseFont/Times-BoldItalic>>".into(),
    ]
    .iter()
    .enumerate()
    {
        b.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    b.extend(b"trailer\n<</Root 1 0 R/Size 6>>\n%%EOF");
    std::fs::write(&ruta, b).unwrap();
    let html = motor().abrir(&ruta, None).unwrap().escrito(0).unwrap().html(0..99);
    std::fs::remove_file(&ruta).unwrap();
    let letra = |t: &str| {
        format!("font-family:'Times New Roman',serif;font-size:{t};font-style:italic")
            .replace(";font-style", ";font-weight:bold;font-style")
    };
    assert!(html.contains(&format!("{}\">uno<", letra("12pt"))), "{html}");
    assert!(html.contains(&format!("{};color:#cc0000\">", letra("12pt"))), "{html}");
    // Blanca sobre blanco no se vería: va sin color.
    assert!(html.contains(&format!("{}\">tres<", letra("15pt"))), "{html}");
}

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
    let mut d = motor().abrir(&muestra("informe.pdf"), None).unwrap();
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
        let mut d = m.abrir(ruta, None).unwrap();
        let n = d.paginas().min(3);
        (0..n).map(|i| dibujar(&mut d, i, Ajuste::Ancho).pixeles).collect::<Vec<_>>()
    };
    for ruta in &casos {
        assert!(paginas(false, ruta) == paginas(true, ruta), "{}", ruta.display());
    }
    std::fs::remove_file(basicas).unwrap();
    std::fs::remove_file(raras).unwrap();
}

#[test]
fn dice_a_donde_llevan_los_enlaces() {
    let mut d = motor().abrir(&muestra("enlaces.pdf"), None).unwrap();
    let t = d.texto_y_enlaces(0).unwrap();
    let web = |d: &str| Some(Destino::Web(d.into()));
    // En puntos desde arriba a la izquierda, sobre cada renglón.
    let en = |x: f32, y: f32| t.enlace_en((x, y)).cloned();
    assert_eq!(en(80.0, 96.0), web("https://ejemplo.com/a?b=1&c=%22d%20e%22"));
    assert_eq!(en(80.0, 126.0), web("mailto:hola@ejemplo.com"));
    assert_eq!(en(80.0, 156.0), web("http://www.ejemplo.com/corta"));
    let Some(Destino::Pagina { numero: 2, hoja, arriba: Some(y) }) = en(80.0, 186.0) else {
        panic!("{:?}", en(80.0, 186.0))
    };
    assert!((y - (hoja.1 - 316.0)).abs() < 1.0, "{y} de {hoja:?}");
    // Nadie le puso un enlace, pero está escrito.
    assert_eq!(en(150.0, 217.0), web("https://ejemplo.com/escrito"));
    // Ni archivos, ni programas, ni JavaScript.
    (0..4).for_each(|i| assert_eq!(en(80.0, 256.0 + 30.0 * i as f32), None, "{i}"));
    assert_eq!(en(400.0, 500.0), None);
    // Buscar no los necesita.
    assert!(d.texto(0).unwrap().enlaces.is_empty());

    let t = d.texto_y_enlaces(1).unwrap();
    // El texto quedó acostado, y su enlace también.
    let e = &t.enlaces[0];
    assert_eq!(Some(e.destino.clone()), web("https://ejemplo.com/girada"));
    assert!(e.caja.y1 - e.caja.y0 > e.caja.x1 - e.caja.x0, "{:?}", e.caja);
    assert!(t.hay_en(((e.caja.x0 + e.caja.x1) / 2.0, e.caja.y0 + 20.0), 1.0));
}

fn leer_indice(d: &Documento) -> Vec<Marcador> {
    let mut l = LeyendoIndice::default();
    // De a uno, como si el tiempo no alcanzara nunca.
    while !d.leer_indice(&mut l, Instant::now()) {}
    l.entero()
}

#[test]
fn lee_el_indice() {
    let m = motor();
    let d = m.abrir(&muestra("marcadores.pdf"), None).unwrap();
    assert!(d.con_indice());
    let v = leer_indice(&d);
    let dice = |i: usize| (v[i].titulo.as_str(), v[i].nivel, v[i].meta.unwrap().pagina);
    assert_eq!(v.len(), 17);
    assert_eq!(dice(0), ("1. Qué mejora", 0, 0));
    assert_eq!(dice(3), ("Ingresar y el recorrido inicial", 1, 3));
    assert_eq!(dice(4), ("La barra de arriba", 1, 3));
    // Dos en la misma hoja: cada uno a su altura.
    let arriba = |i: usize| v[i].meta.unwrap().arriba.unwrap();
    assert!(arriba(3) < 60.0 && (380.0..420.0).contains(&arriba(4)), "{}", arriba(4));
    let entregas = v.iter().position(|m| m.titulo == "6. Entregas").unwrap();
    assert!(v[2].abierto && !v[entregas].abierto && v[entregas + 1].nivel == 1);
    // El título es distinto en cada uno, y el que no tiene índice no trae nada.
    let d = m.abrir(&muestra("informe.pdf"), None).unwrap();
    assert!(!d.con_indice() && leer_indice(&d).is_empty());
}

#[test]
fn el_indice_llega_despues_de_la_pagina_y_le_deja_lugar() {
    let (tx, rx) = mpsc::channel();
    let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
    let mut lugares = vec![];
    for (nombre, trae) in [("marcadores.pdf", true), ("informe.pdf", false)] {
        t.abrir(muestra(nombre), pedido(0));
        let r = rx.recv_timeout(ESPERA).unwrap();
        assert!(matches!(r, Respuesta::Abierto { con_indice, .. } if con_indice == trae));
        let Respuesta::Lugar { encuadre, .. } = rx.recv_timeout(ESPERA).unwrap() else {
            panic!("falta el lugar")
        };
        lugares.push(encuadre.x + encuadre.ancho / 2);
        assert!(matches!(rx.recv_timeout(ESPERA).unwrap(), Respuesta::Pagina { .. }));
        if trae {
            let r = rx.recv_timeout(ESPERA).unwrap();
            assert!(matches!(r, Respuesta::Indice { marcadores, .. } if marcadores.len() == 17));
        }
    }
    // Con índice, la hoja va centrada en lo que queda.
    let medio = AREA.ancho as i32 / 2;
    assert!((lugares[0] - (medio - 100)).abs() <= 1 && (lugares[1] - medio).abs() <= 1);
}
