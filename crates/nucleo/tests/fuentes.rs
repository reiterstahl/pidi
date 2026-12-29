//! Las fuentes que un PDF nombra sin traerlas. Antes: tools/pdfium.sh
//!
//! Va aparte de las demás porque necesita un PDFium recién iniciado en cada vuelta: la letra con la que
//! reemplaza a las que faltan sale un poco más gruesa o más fina la primera vez que se usa.

use pidi_nucleo::vista::{Ajuste, Area, Posicion, Puesto, encuadrar};
use pidi_nucleo::{Documento, Mapa, Motor};
use std::path::PathBuf;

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
        "terceros/pdfium/mac-univ/lib/libpdfium.dylib"
    } else {
        "terceros/pdfium/linux-x64/lib/libpdfium.so"
    })
}

fn motor() -> Motor {
    Motor::cargar(&pdfium()).unwrap()
}

fn dibujar(d: &mut Documento, pagina: usize, ajuste: Ajuste) -> Mapa {
    let e = encuadrar(d.hoja(pagina).unwrap(), ajuste, Posicion::Inicio, AREA);
    let puesto = Puesto { pagina, lugar: e };
    d.dibujar(&puesto, &puesto.pieza(AREA, (0, 0)).unwrap(), &|| false).unwrap().unwrap()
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
