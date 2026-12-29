//! PDF hechos para molestar: medidas absurdas, cantidades enormes y archivos que cambian. Lo que se
//! exige siempre es lo mismo: responder, y poder abrir otro después. Antes: tools/pdfium.sh

use pidi_nucleo::complemento::Edicion;
use pidi_nucleo::texto::Destino;
use pidi_nucleo::vista::{Ajuste, Area, Posicion, Presentacion};
use pidi_nucleo::{Hoja, Impresion, Impresora, Pedido, Respuesta, Salida, Trabajador};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

const AREA: Area = Area { ancho: 1000, alto: 1000, ppp: 96 };

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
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

/// Un PDF con esos objetos, que se numeran desde el 1. El primero es el catálogo.
fn pdf(objetos: &[String]) -> Vec<u8> {
    let mut d = String::from("%PDF-1.7\n");
    let mut lugares = vec![];
    for (i, o) in objetos.iter().enumerate() {
        lugares.push(d.len());
        d += &format!("{} 0 obj\n{o}\nendobj\n", i + 1);
    }
    let tabla = d.len();
    d += &format!("xref\n0 {}\n0000000000 65535 f \n", objetos.len() + 1);
    lugares.iter().for_each(|l| d += &format!("{l:010} 00000 n \n"));
    let cuantos = objetos.len() + 1;
    d += &format!("trailer\n<</Size {cuantos}/Root 1 0 R>>\nstartxref\n{tabla}\n%%EOF\n");
    d.into_bytes()
}

/// Un documento de una página, con lo que se le agregue a la página.
fn con_pagina(extra: &str, mas: &[String]) -> Vec<u8> {
    let mut o = vec![
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
        format!("<</Type/Page/Parent 2 0 R{extra}>>"),
    ];
    o.extend_from_slice(mas);
    pdf(&o)
}

struct Archivo(PathBuf);

impl Archivo {
    /// Cada uno con su nombre: en Windows, borrar uno que sigue abierto puede llevarse al que venga
    /// después con el mismo.
    fn nuevo(nombre: &str, datos: &[u8]) -> Self {
        static VAN: AtomicUsize = AtomicUsize::new(0);
        let n = VAN.fetch_add(1, Ordering::Relaxed);
        let ruta = format!("pidi-{}-{n}-{nombre}.pdf", std::process::id());
        let ruta = std::env::temp_dir().join(ruta);
        std::fs::write(&ruta, datos).unwrap();
        Self(ruta)
    }
}

impl Drop for Archivo {
    fn drop(&mut self) {
        _ = std::fs::remove_file(&self.0);
    }
}

fn pedido(ajuste: Ajuste, continua: bool, doble: bool) -> Pedido {
    Pedido {
        pagina: 0,
        presentacion: Presentacion { continua, doble },
        ajuste,
        posicion: Posicion::Inicio,
        area: AREA,
        franja: 0,
        indice: 0,
        tengo: vec![],
        alrededor: true,
    }
}

fn trabajador() -> (Trabajador, Receiver<Respuesta>) {
    let (tx, rx) = mpsc::channel();
    (Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r)), rx)
}

fn hasta<T>(rx: &Receiver<Respuesta>, que: &str, f: impl Fn(Respuesta) -> Option<T>) -> T {
    loop {
        let r = rx.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("{que}"));
        if let Some(t) = f(r) {
            return t;
        }
    }
}

/// La página o una falla, pero algo.
fn responde(t: &Trabajador, rx: &Receiver<Respuesta>, ruta: &Path, p: Pedido, que: &str) {
    let turno = t.abrir(ruta.to_path_buf(), p);
    hasta(rx, que, |r| match r {
        Respuesta::Pagina { turno: n, .. } | Respuesta::Fallo { turno: n, .. } if n == turno => {
            Some(())
        }
        _ => None,
    });
}

/// Abre un documento común y exige verlo.
fn sigue_andando(t: &Trabajador, rx: &Receiver<Respuesta>, que: &str) {
    let ruta = raiz().join("muestras/factura.pdf");
    let turno = t.abrir(ruta, pedido(Ajuste::Pagina, false, false));
    hasta(rx, que, |r| match r {
        Respuesta::Pagina { turno: n, mapa: Some(_), .. } if n == turno => Some(()),
        Respuesta::Fallo { turno: n, fallo } if n == turno => panic!("{que}: {fallo:?}"),
        _ => None,
    });
}

#[test]
fn medidas_absurdas() {
    let (t, rx) = trabajador();
    let medidas = [
        "0 0 0 0",
        "0 0 1e30 1e30",
        "0 0 1e30 10",
        "0 0 99999999999999999999999999999999999999999999999999 10",
        "-1e30 -1e30 1e30 1e30",
        "0 0 2147483647 2147483647",
        "600 800 0 0",
        "0 0 0.0001 90000",
        "nada 0 x 7",
    ];
    for m in medidas {
        for mas in ["", "/UserUnit 1e9", "/Rotate 90", "/Rotate 7"] {
            let a = Archivo::nuevo("medidas", &con_pagina(&format!("/MediaBox[{m}]{mas}"), &[]));
            for ajuste in [Ajuste::Legible, Ajuste::Ancho, Ajuste::Zoom(32.0)] {
                for (continua, doble) in [(false, false), (true, false), (true, true)] {
                    let que = format!("[{m}]{mas} {ajuste:?} {continua} {doble}");
                    responde(&t, &rx, &a.0, pedido(ajuste, continua, doble), &que);
                }
            }
            // El texto y los enlaces pasan por las mismas cuentas.
            t.textos([0]);
        }
    }
    sigue_andando(&t, &rx, "después de las medidas");
}

#[test]
fn enlaces_a_lugares_absurdos() {
    let (t, rx) = trabajador();
    let mut objetos = vec![
        "<</Type/Catalog/Pages 2 0 R>>".into(),
        "<</Type/Pages/Kids[3 0 R 4 0 R]/Count 2>>".into(),
    ];
    let lugares = ["1e39", "-1e39", "null", "-99999999999", "(x)"];
    let anotaciones: String = lugares
        .iter()
        .flat_map(|y| ["/XYZ 0", "/FitH", "/FitR 0 0 0"].map(|f| format!("{f} {y}")))
        .map(|d| format!("<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/Dest[4 0 R{d}]>>"))
        .collect();
    objetos
        .push(format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Annots[{anotaciones}]>>"));
    for medida in ["0 0 600 800", "0 0 1e39 1e39", "0 0 -1 -1", "1e39 1e39 -1e39 -1e39"] {
        objetos.truncate(3);
        objetos.push(format!("<</Type/Page/Parent 2 0 R/MediaBox[{medida}]>>"));
        let a = Archivo::nuevo("lugares", &pdf(&objetos));
        responde(&t, &rx, &a.0, pedido(Ajuste::Pagina, false, false), medida);
        t.textos([0]);
        hasta(&rx, medida, |r| matches!(r, Respuesta::Texto { .. }).then_some(()));
    }
    sigue_andando(&t, &rx, "después de los enlaces");
}

/// Cientos de miles de enlaces en una sola página.
#[test]
fn enlaces_de_mas() {
    let (t, rx) = trabajador();
    let uno = "4 0 R ".repeat(200_000);
    let enlace = "<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/A<</S/URI/URI(https://a.com)>>>>";
    let extra = format!("/MediaBox[0 0 600 800]/Annots[{uno}]");
    let a = Archivo::nuevo("enlaces", &con_pagina(&extra, &[enlace.into()]));
    responde(&t, &rx, &a.0, pedido(Ajuste::Pagina, false, false), "muchos enlaces");
    t.textos([0]);
    let n = hasta(&rx, "los enlaces", |r| match r {
        Respuesta::Texto { texto, .. } => Some(texto.enlaces.len()),
        _ => None,
    });
    assert!(n <= 5000, "{n} enlaces");
    sigue_andando(&t, &rx, "después de los enlaces");
}

/// La seña se puede tocar si es un campo con su firma, o si lleva el enlace que pone eSign para GAUDI. Lo que diga el
/// documento no alcanza para que haga otra cosa.
#[test]
fn que_senas_se_pueden_tocar() {
    let (t, rx) = trabajador();
    let firma = "<</Type/Sig/Filter/Adobe.PPKLite/Contents<00>/ByteRange[0 1 2 3]>>";
    let campo =
        |r: &str, v: &str| format!("<</Type/Annot/Subtype/Widget/FT/Sig/T(f)/Rect[{r}]{v}>>");
    let enlace = |que: &str, accion: &str| {
        format!("<</Type/Annot/Subtype/Link/Rect[100 600 300 700]/Contents({que})/A<<{accion}>>>>")
    };
    let gaudi = "Abrir el panel de firmas digitales";
    let named = "/S/Named/N/ShowHideSignatures";
    for (que, anotacion, sirve) in [
        ("un campo firmado", campo("100 600 300 700", "/V 5 0 R"), true),
        ("uno sin firmar", campo("100 600 300 700", ""), false),
        ("uno que no se ve", campo("0 0 0 0", "/V 5 0 R"), false),
        ("una casilla", campo("100 600 300 700", "/V 5 0 R").replace("/FT/Sig", "/FT/Btn"), false),
        ("el enlace de GAUDI", enlace(gaudi, named), true),
        ("otra acción", enlace("Imprimir", "/S/Named/N/Print"), false),
        ("un programa con ese nombre", enlace(gaudi, "/S/Launch/F(calc.exe)"), false),
        ("un nombre larguísimo", enlace(&"a".repeat(100_000), named), false),
    ] {
        let a = Archivo::nuevo(
            "senas",
            &pdf(&[
                "<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[4 0 R]/SigFlags 3>>>>".into(),
                "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
                "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Annots[4 0 R]>>".into(),
                anotacion,
                firma.into(),
            ]),
        );
        responde(&t, &rx, &a.0, pedido(Ajuste::Pagina, false, false), que);
        t.textos([0]);
        let hay = hasta(&rx, que, |r| match r {
            Respuesta::Texto { texto, .. } => Some(texto.enlace_en((200.0, 150.0)).cloned()),
            _ => None,
        });
        assert_eq!(hay, sirve.then_some(Destino::Firma), "{que}");
    }
    sigue_andando(&t, &rx, "después de las señas");
}

/// Una impresora que no imprime: anota cuántas hojas le llegaron.
struct DePapel(mpsc::Sender<Papel>, bool);

#[derive(Debug, PartialEq)]
enum Papel {
    Hoja,
    Fin(bool),
}

impl Impresora for DePapel {
    fn empezar(&mut self, _: (f32, f32)) -> Option<Hoja> {
        assert!(!self.1, "a propósito: tiene que hacer caer al hilo");
        self.0.send(Papel::Hoja).unwrap();
        None
    }
    fn terminar(&mut self) -> bool {
        true
    }
    fn cerrar(self: Box<Self>, bien: bool) {
        _ = self.0.send(Papel::Fin(bien));
    }
}

fn imprimir(t: &Trabajador, ruta: &Path, edicion: Edicion, cae: bool) -> Receiver<Papel> {
    let (tx, rx) = mpsc::channel();
    let impresora = Box::new(DePapel(tx, cae));
    t.imprimir(Impresion {
        documento: ruta.to_path_buf().into(),
        edicion,
        paginas: vec![0],
        impresora,
    });
    t.esperar_impresiones();
    rx
}

#[test]
fn si_el_hilo_se_cae_se_puede_seguir() {
    let (t, rx) = trabajador();
    let ruta = raiz().join("muestras/factura.pdf");
    imprimir(&t, &ruta, Edicion::de(&ruta.metadata().unwrap()), true);
    let como = |r| if let Respuesta::Impresa { como } = r { Some(como) } else { None };
    assert_eq!(hasta(&rx, "lo dice", como), Salida::Mal);
    sigue_andando(&t, &rx, "después de caerse");
}

#[test]
fn no_imprime_un_archivo_que_ya_es_otro() {
    let (t, rx) = trabajador();
    let como = |r| if let Respuesta::Impresa { como } = r { Some(como) } else { None };
    let a = Archivo::nuevo("cambia", &con_pagina("/MediaBox[0 0 600 800]", &[]));
    let edicion = Edicion::de(&a.0.metadata().unwrap());
    // Llega a la impresora, que es de mentira y no acepta la hoja.
    let papel = imprimir(&t, &a.0, edicion, false);
    assert_eq!(papel.try_iter().collect::<Vec<_>>(), [Papel::Hoja, Papel::Fin(false)]);
    assert_eq!(hasta(&rx, "la impresión", como), Salida::Mal);
    std::fs::write(&a.0, con_pagina("/MediaBox[0 0 600 801]/Rotate 90", &[])).unwrap();
    let papel = imprimir(&t, &a.0, edicion, false);
    assert_eq!(papel.try_iter().collect::<Vec<_>>(), [Papel::Fin(false)]);
    assert_eq!(hasta(&rx, "la impresión", como), Salida::Cambio);
}

/// Miles de páginas con el mismo texto: el archivo pesa poco y lo que dice, muchísimo.
#[test]
fn copiar_y_buscar_tienen_un_final() {
    // PDFium corta cada texto en 32 767 letras.
    let letras = format!("BT /F 1 Tf {} ET", format!("({}) Tj ", "a".repeat(20_000)).repeat(4));
    let paginas = 600;
    let hijas = "3 0 R ".repeat(paginas);
    let a = Archivo::nuevo(
        "repetido",
        &pdf(&[
            "<</Type/Catalog/Pages 2 0 R>>".into(),
            format!("<</Type/Pages/Kids[{hijas}]/Count {paginas}>>"),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]/Contents 4 0 R/Resources<</Font<</F 5 0 R>>>>>>".into(),
            format!("<</Length {}>>\nstream\n{letras}\nendstream", letras.len()),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
        ]),
    );
    let (t, rx) = trabajador();
    responde(&t, &rx, &a.0, pedido(Ajuste::Pagina, false, false), "el repetido");
    t.buscar(1, "a", 0);
    let mut total = 0;
    let fin = loop {
        let (n, fin) = hasta(&rx, "la búsqueda", |r| match r {
            Respuesta::Hallado { letras, fin, .. } => Some((letras.len(), fin)),
            _ => None,
        });
        total += n;
        if let Some(f) = fin {
            break f;
        }
    };
    assert!(fin.hay_texto && !fin.entera && total < 400_000, "{fin:?} {total}");
    t.copiar((0, 0)..(1, 10));
    let copia = |r| if let Respuesta::Copia { copiado, .. } = r { Some(copiado) } else { None };
    assert!(hasta(&rx, "la copia corta", copia).is_some_and(|c| c.texto.len() > 60_000));
    t.copiar((0, 0)..(paginas, 0));
    assert_eq!(hasta(&rx, "la copia larga", copia), None);
    sigue_andando(&t, &rx, "después de copiar");
}

/// Índices que vuelven sobre sí mismos, muy hondos, enormes o con cualquier cosa adentro.
#[test]
fn indices_absurdos() {
    let (t, rx) = trabajador();
    let con_indice = |mas: &[String]| {
        let mut o = vec![
            "<</Type/Catalog/Pages 2 0 R/Outlines 4 0 R>>".into(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            "<</Type/Page/Parent 2 0 R/MediaBox[0 0 600 800]>>".into(),
        ];
        o.extend_from_slice(mas);
        pdf(&o)
    };
    let raiz = |primero: &str| format!("<</Type/Outlines/First {primero}/Last {primero}>>");
    let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    // Cada uno con otro adentro, o uno al lado del otro.
    let hondo = |n: usize, como: &str| {
        let uno = |i| format!("<</Title(m)/{como} {} 0 R/Dest[3 0 R/XYZ 0 1e39 0]>>", i + 6);
        std::iter::once(raiz("5 0 R")).chain((0..n).map(uno)).collect::<Vec<_>>()
    };
    let largo = format!("<</Title({})>>", "x".repeat(1 << 20));
    let casos: Vec<(&str, Vec<String>, std::ops::RangeInclusive<usize>)> = vec![
        ("se repite", v(&[&raiz("5 0 R"), "<</Title(a)/Next 5 0 R/First 5 0 R>>"]), 1..=1),
        (
            "en ronda",
            v(&[
                &raiz("5 0 R"),
                "<</Title(a)/Next 6 0 R>>",
                "<</Title(b)/First 5 0 R/Next 5 0 R>>",
            ]),
            2..=2,
        ),
        ("la raíz adentro", v(&[&raiz("5 0 R"), "<</Title(a)/First 4 0 R>>"]), 1..=3),
        ("no existe", v(&[&raiz("99 0 R")]), 0..=1),
        ("no es un índice", v(&["[1 2 3]"]), 0..=0),
        (
            "título raro",
            v(&[&raiz("5 0 R"), "<</Title 7/Count(x)/Dest 9/A<</S/Launch/F(c.exe)>>>>"]),
            1..=1,
        ),
        ("título enorme", v(&[&raiz("5 0 R"), &largo]), 1..=1),
        ("muy hondo", hondo(30_000, "First"), 1..=10_000),
        ("muy largo", hondo(30_000, "Next"), 10_000..=10_000),
    ];
    for (que, mas, cuantos) in casos {
        let a = Archivo::nuevo("indice", &con_indice(&mas));
        let turno = t.abrir(a.0.clone(), pedido(Ajuste::Pagina, false, false));
        // `None` si el documento no trae ninguno.
        let n = hasta(&rx, que, |r| match r {
            Respuesta::Abierto { turno: n, con_indice: false, .. } if n == turno => Some(0),
            Respuesta::Indice { turno: n, marcadores } if n == turno => {
                for m in &marcadores {
                    assert!(m.titulo.chars().count() <= 241, "{que}");
                    let y = m.meta.and_then(|m| m.arriba);
                    assert!(y.is_none_or(|y| (0.0..=800.0).contains(&y)), "{que}: {y:?}");
                }
                Some(marcadores.len())
            }
            Respuesta::Fallo { turno: n, fallo } if n == turno => panic!("{que}: {fallo:?}"),
            _ => None,
        });
        assert!(cuantos.contains(&n), "{que}: {n}");
    }
    sigue_andando(&t, &rx, "después de los índices");
}

/// Dos ventanas en un mismo programa: ninguna deja esperando a la otra.
#[test]
fn varios_documentos_se_turnan() {
    let (una, de_una) = trabajador();
    let (otra, de_otra) = trabajador();
    let largo = raiz().join("muestras/largo.pdf");
    responde(&una, &de_una, &largo, pedido(Ajuste::Pagina, false, false), "el largo");
    // Buscar en 800 páginas lleva un buen rato.
    una.buscar(1, "página", 0);
    let fin = |r| if let Respuesta::Hallado { fin: Some(f), .. } = r { Some(f) } else { None };
    for _ in 0..5 {
        sigue_andando(&otra, &de_otra, "mientras la otra busca");
    }
    let mut ya = false;
    while let Ok(r) = de_una.try_recv() {
        ya |= fin(r).is_some();
    }
    assert!(!ya, "la búsqueda terminó antes: así no se prueba nada");
    // Cerrar una a mitad de camino no molesta a la otra.
    drop(una);
    sigue_andando(&otra, &de_otra, "después de cerrar la otra");
    let (tercera, de_tercera) = trabajador();
    sigue_andando(&tercera, &de_tercera, "una más");
    sigue_andando(&otra, &de_otra, "con otra nueva");
}
