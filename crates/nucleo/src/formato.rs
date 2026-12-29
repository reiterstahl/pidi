//! Copiar sin perder el formato: cómo está escrita cada letra, y con eso una versión del texto que los
//! demás programas pegan con su letra, su tamaño, sus negritas, sus colores y sus enlaces.
//!
//! Solo salen etiquetas que escribe Pidi. Del documento vienen el texto, que va escapado; los nombres de
//! las letras, sin ningún signo; y las direcciones que Pidi también abriría.

use crate::texto::{CORTE, Caja, Destino, Letra, NADA, Texto};
use std::ops::Range;

/// Lo que se deja en el portapapeles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copiado {
    pub texto: String,
    /// Lo mismo con formato, en HTML. Vacío si no lo hay, o si sería demasiado.
    pub html: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Clase {
    #[default]
    Lisa,
    ConRemates,
    /// Todas las letras del mismo ancho.
    Pareja,
}

/// Cómo está escrita una letra.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estilo {
    /// Como se la conoce fuera del PDF. Vacía si su nombre no dice nada.
    pub familia: String,
    pub clase: Clase,
    pub negrita: bool,
    pub cursiva: bool,
    /// En puntos. Cero si no se sabe.
    pub tamano: f32,
    /// Nada si es negro, o tan claro que no se vería sobre un papel blanco.
    pub color: Option<[u8; 3]>,
}

impl Estilo {
    /// `nombre` es el que trae el PDF, por ejemplo «ABCDEF+TimesNewRomanPS-BoldMT».
    pub fn nuevo(nombre: &str, clase: Clase, tamano: f32) -> Self {
        let (familia, negrita, cursiva) = familia(nombre);
        // Las que un PDF puede usar sin traerlas no siempre dicen cómo son.
        let clase = match &familia[..] {
            "Times New Roman" => Clase::ConRemates,
            "Courier New" => Clase::Pareja,
            _ => clase,
        };
        // Los medios puntos existen; lo demás son restos de las cuentas.
        let tamano = if tamano.is_finite() { (tamano * 2.0).round() / 2.0 } else { 0.0 };
        let tamano = if (1.0..=400.0).contains(&tamano) { tamano } else { 0.0 };
        Self { familia, clase, negrita, cursiva, tamano, color: None }
    }

    pub fn con_color(self, c: [u8; 3]) -> Self {
        let luz = (c[0] as u32 * 299 + c[1] as u32 * 587 + c[2] as u32 * 114) / 1000;
        Self { color: (luz < 225 && c != [0; 3]).then_some(c), ..self }
    }

    fn css(&self) -> String {
        let generica = match self.clase {
            Clase::Lisa => "sans-serif",
            Clase::ConRemates => "serif",
            Clase::Pareja => "monospace",
        };
        let mut s = match &self.familia[..] {
            "" => format!("font-family:{generica}"),
            f => format!("font-family:'{f}',{generica}"),
        };
        if self.tamano > 0.0 {
            s += &format!(";font-size:{}pt", self.tamano);
        }
        if self.negrita {
            s += ";font-weight:bold";
        }
        if self.cursiva {
            s += ";font-style:italic";
        }
        if let Some([r, g, b]) = self.color {
            s += &format!(";color:#{r:02x}{g:02x}{b:02x}");
        }
        s
    }
}

/// Cómo se llama la letra fuera del PDF, y si es negrita o cursiva, que también lo dice su nombre.
fn familia(nombre: &str) -> (String, bool, bool) {
    // «ABCDEF+» dice que el PDF trae solo una parte de la letra.
    let nombre = nombre.rsplit('+').next().unwrap_or_default();
    let chico = nombre.to_lowercase();
    let dice = |v: &[&str]| v.iter().any(|p| chico.contains(p));
    let negrita = dice(&["bold", "black", "heavy", "demi", "negrita"]);
    let cursiva = dice(&["italic", "oblique", "cursiva"]);

    let mut f = nombre;
    if let Some((antes, _)) = nombre.split_once(',') {
        f = antes;
    } else if let Some((antes, sigue)) = nombre.split_once('-') {
        const ESTILOS: [&str; 16] = [
            "bold", "italic", "oblique", "regular", "roman", "medium", "light", "semi", "demi",
            "black", "heavy", "book", "thin", "normal", "extra", "cond",
        ];
        let sigue = sigue.to_lowercase();
        if ESTILOS.iter().any(|e| sigue.starts_with(e)) {
            f = antes;
        }
    }
    f = f.strip_suffix("PSMT").or(f.strip_suffix("PS")).unwrap_or(f);
    if let Some(sin) = f.strip_suffix("MT").filter(|s| s.starts_with("Arial")) {
        f = sin;
    }
    for fin in ["Bold Italic", "BoldItalic", "Italic", "Bold"] {
        f = f.strip_suffix(fin).unwrap_or(f).trim_end();
    }
    // «SegoeUI» es «Segoe UI».
    let mut s = String::new();
    let mut antes = ' ';
    for c in f.chars().take(64) {
        if !(c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')) {
            continue;
        }
        if c.is_uppercase() && antes.is_lowercase() {
            s.push(' ');
        }
        s.push(c);
        antes = c;
    }
    let s = match s.trim() {
        // Las tres que todo PDF puede usar sin traerlas.
        "Helvetica" => "Arial",
        "Times" | "Times Roman" => "Times New Roman",
        "Courier" => "Courier New",
        "Deja Vu Sans" => "DejaVu Sans",
        "Deja Vu Serif" => "DejaVu Serif",
        // «F1», «T3_0»: el programa que hizo el PDF no lo dijo.
        s if s.len() < 3 || s.chars().filter(|c| c.is_alphabetic()).count() < 2 => "",
        s => s,
    };
    (s.into(), negrita, cursiva)
}

/// El texto de una página con el estilo de cada letra.
pub struct Escrito {
    pub texto: Texto,
    pub(crate) estilos: Estilos,
}

/// Los que hay en la página, y cuál es el de cada letra.
#[derive(Default)]
pub(crate) struct Estilos {
    pub todos: Vec<Estilo>,
    pub de: Vec<u32>,
}

impl Estilos {
    /// El lugar de ese estilo, que casi siempre es uno de los últimos.
    pub fn lugar(&mut self, e: Estilo) -> u32 {
        let i = self.todos.iter().rposition(|t| *t == e).unwrap_or_else(|| {
            self.todos.push(e);
            self.todos.len() - 1
        });
        i as u32
    }
}

struct Renglon {
    letras: Range<usize>,
    caja: Caja,
    tamano: f32,
    /// Dónde empieza lo que dice, sin la viñeta que lo anuncia.
    izquierda: f32,
    /// Tiene huecos grandes adentro, como la fila de una tabla.
    en_fila: bool,
    /// Termina en una palabra que sigue abajo.
    cortado: bool,
}

/// Con menos letras, un renglón puede ser un título o una dirección: no se lo une con el que sigue.
const RENGLON_LARGO: usize = 30;

/// Un guion, una viñeta o un número con punto: es otro elemento de una lista.
fn empieza_otra_cosa(letras: &[Letra]) -> bool {
    let signos = letras.iter().map(|l| l.signo);
    let palabra: Vec<char> = signos.take_while(|c| !c.is_whitespace()).take(6).collect();
    match palabra[..] {
        [c] => !c.is_alphanumeric(),
        [c, .., '.' | ')'] => c.is_ascii_digit() || palabra.len() == 2,
        _ => false,
    }
}

/// Entre dos letras del mismo renglón hay lugar para varias más.
fn hueco(a: &Letra, b: &Letra) -> bool {
    b.caja.x0 - a.caja.x1 > a.caja.alto().max(b.caja.alto()) * 1.5
}

impl Escrito {
    pub fn copiar(&self, r: Range<usize>) -> Copiado {
        Copiado { texto: self.texto.copiar(r.clone()), html: self.html(r) }
    }

    fn estilo(&self, i: usize) -> Option<&Estilo> {
        self.estilos.todos.get(*self.estilos.de.get(i)? as usize)
    }

    fn renglones(&self) -> Vec<Renglon> {
        let letras = self.texto.letras();
        let salto = |i: &usize| matches!(letras[*i].signo, '\r' | '\n');
        let (mut v, mut i) = (vec![], 0);
        while i < letras.len() {
            let fin = (i..letras.len()).find(salto).unwrap_or(letras.len());
            let suyas = &letras[i..fin];
            let caja = suyas.iter().map(|l| l.caja).filter(|c| !c.vacia());
            if let Some(caja) = caja.reduce(|a, b| a.con(&b)) {
                let tamano = (i..fin).filter_map(|i| self.estilo(i)).map(|e| e.tamano);
                let vistas = || suyas.iter().filter(|l| !l.caja.vacia());
                let anuncia = suyas.iter().take_while(|l| !l.signo.is_whitespace()).count();
                let anuncia = if empieza_otra_cosa(suyas) { anuncia } else { 0 };
                let sigue = suyas[anuncia..].iter().filter(|l| !l.signo.is_whitespace());
                let izquierda = sigue.map(|l| l.caja).find(|c| !c.vacia());
                v.push(Renglon {
                    letras: i..fin,
                    caja,
                    izquierda: izquierda.map_or(caja.x0, |c| c.x0),
                    en_fila: vistas().zip(vistas().skip(1)).skip(anuncia).any(|(a, b)| hueco(a, b)),
                    tamano: tamano.fold(0.0, f32::max),
                    cortado: suyas.iter().rev().find(|l| l.signo != NADA).unwrap().signo == CORTE,
                });
            }
            i = fin + 1;
        }
        v
    }

    /// Si `b` sigue el párrafo de `a`: `a` llega tan a la derecha que la primera palabra de `b` ya no
    /// entraba. Donde hay duda quedan separados, como en el papel.
    fn sigue(&self, a: &Renglon, b: &Renglon, derecha: f32) -> bool {
        if a.cortado {
            return true;
        }
        let letras = self.texto.letras();
        let alto = a.caja.alto();
        let baja = b.caja.y0 - a.caja.y0;
        if a.letras.len() < RENGLON_LARGO
            || (a.tamano - b.tamano).abs() > 0.5
            || !(alto * 0.5..alto * 2.0).contains(&baja)
            // El primero puede tener sangría.
            || !(a.izquierda - alto * 4.0..a.izquierda + alto * 0.5).contains(&b.caja.x0)
            || a.en_fila
            || b.en_fila
            || empieza_otra_cosa(&letras[b.letras.clone()])
        {
            return false;
        }
        let palabra = letras[b.letras.clone()].iter().take_while(|l| !l.signo.is_whitespace());
        let palabra = palabra.map(|l| l.caja).filter(|c| !c.vacia()).reduce(|a, b| a.con(&b));
        let ancho = palabra.map_or(0.0, |c| c.x1 - c.x0);
        a.caja.x1 + ancho + alto * 0.2 > derecha
    }

    /// Un párrafo por `<p>`, con el aire que lo separa del anterior.
    pub fn html(&self, r: Range<usize>) -> String {
        let renglones = self.renglones();
        // Hasta dónde llegan los de esa columna, con ese tamaño.
        let derecha = |a: &Renglon| {
            let suyos = renglones.iter().filter(|b| {
                (a.tamano - b.tamano).abs() <= 0.5
                    && (a.caja.x0 - b.caja.x0).abs() < a.caja.alto() * 3.0
            });
            suyos.map(|b| b.caja.x1).fold(a.caja.x1, f32::max)
        };
        let mut h = Html::default();
        let mut anterior: Option<&Renglon> = None;
        for b in &renglones {
            let suyas = b.letras.start.max(r.start)..b.letras.end.min(r.end);
            if suyas.is_empty() {
                continue;
            }
            match anterior {
                Some(a) if self.sigue(a, b, derecha(a)) => {
                    if !a.cortado {
                        h.signo(' ');
                    }
                }
                Some(a) => {
                    let aire = b.caja.y0 - a.caja.y1;
                    let separa = aire > a.caja.alto().min(b.caja.alto()) * 0.6;
                    h.parrafo(if separa { aire.min(36.0) } else { 0.0 });
                }
                None => h.parrafo(0.0),
            }
            self.escribir(&mut h, suyas);
            anterior = Some(b);
        }
        h.terminar()
    }

    fn escribir(&self, h: &mut Html, r: Range<usize>) {
        let letras = self.texto.letras();
        let mut antes: Option<&Letra> = None;
        for i in r {
            let l = &letras[i];
            if matches!(l.signo, NADA | CORTE) {
                continue;
            }
            // Un espacio deducido no tiene estilo ni lugar: sigue lo que venía.
            if !l.caja.vacia() {
                let c = &l.caja;
                let medio = ((c.x0 + c.x1) / 2.0, (c.y0 + c.y1) / 2.0);
                let lleva = match self.texto.enlace_en(medio) {
                    Some(Destino::Web(d)) => Some(&d[..]),
                    _ => None,
                };
                h.enlazar(lleva);
                if let Some(e) = self.estilos.de.get(i).filter(|e| **e != u32::MAX) {
                    h.vestir(*e, || self.estilos.todos[*e as usize].css());
                }
                if antes.is_some_and(|a| hueco(a, l)) {
                    // Que las columnas no queden pegadas.
                    h.s += "&emsp;";
                }
                antes = Some(l);
            }
            h.signo(l.signo);
        }
    }
}

/// Lo que se va escribiendo, con lo que quedó abierto.
#[derive(Default)]
struct Html {
    s: String,
    en_parrafo: bool,
    enlace: Option<String>,
    estilo: Option<u32>,
    /// El último signo fue un espacio: otro seguido se perdería.
    espacio: bool,
}

impl Html {
    fn soltar_estilo(&mut self) {
        if self.estilo.take().is_some() {
            self.s += "</span>";
        }
    }

    fn enlazar(&mut self, a: Option<&str>) {
        if self.enlace.as_deref() == a {
            return;
        }
        self.soltar_estilo();
        if self.enlace.take().is_some() {
            self.s += "</a>";
        }
        if let Some(a) = a {
            self.s += "<a href=\"";
            a.chars().for_each(|c| escapar(&mut self.s, c));
            self.s += "\">";
            self.enlace = Some(a.into());
        }
    }

    fn vestir(&mut self, e: u32, css: impl FnOnce() -> String) {
        if self.estilo != Some(e) {
            self.soltar_estilo();
            self.s += &format!("<span style=\"{}\">", css());
            self.estilo = Some(e);
        }
    }

    fn signo(&mut self, c: char) {
        let es_espacio = c == ' ' || c == '\t';
        match c {
            _ if es_espacio && self.espacio => self.s += "&nbsp;",
            _ if es_espacio => self.s.push(' '),
            c if c.is_control() => {}
            c => escapar(&mut self.s, c),
        }
        self.espacio = es_espacio;
    }

    fn cerrar_parrafo(&mut self) {
        self.enlazar(None);
        self.soltar_estilo();
        if std::mem::take(&mut self.en_parrafo) {
            self.s += "</p>\r\n";
        }
    }

    fn parrafo(&mut self, aire: f32) {
        self.cerrar_parrafo();
        self.s += &format!("<p style=\"margin:{}pt 0 0 0\">", aire.round());
        // Un espacio al principio también se perdería.
        (self.en_parrafo, self.espacio) = (true, true);
    }

    fn terminar(mut self) -> String {
        self.cerrar_parrafo();
        self.s
    }
}

fn escapar(s: &mut String, c: char) {
    match c {
        '&' => *s += "&amp;",
        '<' => *s += "&lt;",
        '>' => *s += "&gt;",
        '"' => *s += "&quot;",
        c => s.push(c),
    }
}

/// El HTML como lo espera el portapapeles de Windows, que dice en qué byte empieza y termina cada cosa.
pub fn para_windows(html: &str) -> Vec<u8> {
    const ANTES: &str = "<html><head><meta charset=\"utf-8\"></head><body>\r\n<!--StartFragment-->";
    const DESPUES: &str = "<!--EndFragment-->\r\n</body></html>";
    let encabezado = |a: usize, b: usize, c: usize, d: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{a:010}\r\nEndHTML:{b:010}\r\nStartFragment:{c:010}\r\nEndFragment:{d:010}\r\n"
        )
    };
    let inicio = encabezado(0, 0, 0, 0).len();
    let desde = inicio + ANTES.len();
    let hasta = desde + html.len();
    let encabezado = encabezado(inicio, hasta + DESPUES.len(), desde, hasta);
    [&encabezado, ANTES, html, DESPUES].concat().into_bytes()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::texto::Enlace;

    #[test]
    fn las_letras_se_llaman_como_afuera_del_pdf() {
        for (trae, es, negrita, cursiva) in [
            ("ABCDEF+TimesNewRomanPS-BoldMT", "Times New Roman", true, false),
            ("TimesNewRomanPSMT", "Times New Roman", false, false),
            ("ArialMT", "Arial", false, false),
            ("Arial-BoldItalicMT", "Arial", true, true),
            ("Arial,Bold", "Arial", true, false),
            ("BCDEEE+Calibri-Light", "Calibri", false, false),
            ("SegoeUI-Semibold", "Segoe UI", true, false),
            ("Segoe UI", "Segoe UI", false, false),
            ("OpenSans-Regular", "Open Sans", false, false),
            ("Helvetica-Oblique", "Arial", false, true),
            ("Times-Roman", "Times New Roman", false, false),
            ("GillSansMT", "Gill Sans MT", false, false),
            ("DejaVuSans-Bold", "DejaVu Sans", true, false),
            ("Frutiger-Cn", "Frutiger-Cn", false, false),
            ("CIDFont+F1", "", false, false),
            ("T3_0", "", false, false),
            ("Mala'}<b>;\"", "Malab", false, false),
            ("", "", false, false),
        ] {
            assert_eq!(familia(trae), (es.into(), negrita, cursiva), "{trae}");
        }
    }

    #[test]
    fn los_colores_que_no_se_verian_no_van() {
        let con = |c| Estilo::default().con_color(c).color;
        assert_eq!(con([0, 0, 0]), None);
        assert_eq!(con([255, 255, 255]), None);
        assert_eq!(con([200, 30, 30]), Some([200, 30, 30]));
        assert_eq!(Estilo::nuevo("x", Clase::Lisa, 11.04).tamano, 11.0);
        assert_eq!(Estilo::nuevo("x", Clase::Lisa, f32::NAN).tamano, 0.0);
        assert_eq!(Estilo::nuevo("x", Clase::Lisa, 1e9).tamano, 0.0);
    }

    /// Cada letra mide 5 × 10, con renglones cada 12. `*` pasa de la letra común a la negrita, y `-`
    /// corta la palabra.
    fn escrito(s: &str) -> Escrito {
        let comun = Estilo::nuevo("ArialMT", Clase::Lisa, 10.0);
        let mut e = Estilos::default();
        let fuerte = e.lugar(Estilo { negrita: true, ..comun.clone() }.con_color([200, 0, 0]));
        let comun = e.lugar(comun);
        let (mut x, mut y, mut va) = (0.0, 0.0, comun);
        let mut letras = vec![];
        for c in s.chars() {
            if c == '*' {
                va = comun + fuerte - va;
                continue;
            }
            let caja = Caja { x0: x, y0: y, x1: x + 5.0, y1: y + 10.0 };
            x += 5.0;
            let caja = if c == '\n' { Caja::default() } else { caja };
            if c == '\n' {
                (x, y) = (0.0, y + 12.0);
            }
            letras.push(Letra { signo: if c == '-' { CORTE } else { c }, caja });
            e.de.push(va);
        }
        Escrito { texto: Texto::nuevo((600.0, 800.0), letras), estilos: e }
    }

    const COMUN: &str = "<span style=\"font-family:'Arial',sans-serif;font-size:10pt\">";
    const FUERTE: &str = "<span style=\"font-family:'Arial',sans-serif;font-size:10pt;font-weight:bold;color:#c80000\">";

    #[test]
    fn cada_tramo_lleva_su_estilo() {
        let e = escrito("a *<b>* &  c");
        assert_eq!(
            e.html(0..99),
            format!(
                "<p style=\"margin:0pt 0 0 0\">{COMUN}a </span>{FUERTE}&lt;b&gt;</span>{COMUN} &amp; &nbsp;c</span></p>\r\n"
            )
        );
        assert_eq!(
            e.html(2..3),
            format!("<p style=\"margin:0pt 0 0 0\">{FUERTE}&lt;</span></p>\r\n")
        );
        assert_eq!(e.html(3..3), "");
        assert_eq!(e.html(90..99), "");
        assert_eq!(e.copiar(0..3).texto, "a <");
    }

    /// Sin etiquetas: un renglón por párrafo.
    fn parrafos(s: &str) -> Vec<String> {
        let html = escrito(s).html(0..usize::MAX);
        let mut v = vec![];
        for p in html.split("</p>\r\n").filter(|p| !p.is_empty()) {
            let trozos = p.split('<').map(|t| t.split_once('>').map_or(t, |t| t.1));
            v.push(trozos.collect());
        }
        v
    }

    #[test]
    fn los_parrafos_vuelven_a_ser_uno() {
        let largo = "un renglón que llega hasta el margen de la\nhoja y sigue abajo, cortando una pala-\nbra.\n\nOtro";
        assert_eq!(
            parrafos(largo),
            [
                "un renglón que llega hasta el margen de la hoja y sigue abajo, cortando una palabra.",
                "Otro"
            ]
        );
        // Una dirección, o una lista: cada renglón es suyo.
        let corto = "Comercial Ejemplo S. A.\nSan José";
        assert_eq!(parrafos(corto), corto.split('\n').collect::<Vec<_>>());
        let lista = "• uno que ocupa todo el ancho que hay\n• dos que ocupa todo el ancho que hay\n3. tres que ocupa todo el ancho";
        assert_eq!(parrafos(lista), lista.split('\n').collect::<Vec<_>>());
        // Lo que sigue a una viñeta va alineado con su texto.
        let vineta = "• uno que llega hasta el margen de la hoja y\n  sigue abajo\n• otro";
        let unida = "• uno que llega hasta el margen de la hoja y sigue abajo";
        assert_eq!(parrafos(vineta).len(), 2);
        assert_eq!(parrafos(vineta)[0].replace("&nbsp;", ""), unida);
        // La palabra que sigue entraba: quien lo escribió bajó a propósito.
        let suelto = "esta oración no llega ni cerca del final.\nY\nesta otra es la que muestra hasta dónde llega la hoja";
        assert_eq!(parrafos(suelto).len(), 3);
    }

    #[test]
    fn las_filas_de_una_tabla_no_se_mezclan() {
        let mut e = escrito("Una descripción larga hasta el margen 100\nOtra 200");
        let mut letras = e.texto.letras().to_vec();
        letras[38..41]
            .iter_mut()
            .for_each(|l| (l.caja.x0, l.caja.x1) = (l.caja.x0 + 90.0, l.caja.x1 + 90.0));
        e.texto = Texto::nuevo(e.texto.hoja, letras);
        let html = e.html(0..99);
        assert!(
            html.contains("margen &emsp;100</span></p>") && html.contains(">Otra 200<"),
            "{html}"
        );
    }

    #[test]
    fn los_enlaces_siguen_siendo_enlaces() {
        let mut e = escrito("ver acá");
        let caja = Caja { x0: 20.0, y0: 0.0, x1: 35.0, y1: 10.0 };
        let destino = Destino::web("https://a.com/?b=1&c=2").unwrap();
        e.texto = e.texto.con_enlaces(vec![Enlace { caja, destino }]);
        assert_eq!(
            e.html(0..99),
            format!(
                "<p style=\"margin:0pt 0 0 0\">{COMUN}ver </span><a href=\"https://a.com/?b=1&amp;c=2\">{COMUN}acá</span></a></p>\r\n"
            )
        );
    }

    #[test]
    fn windows_sabe_donde_empieza_y_termina() {
        let html = "<p>ñandú</p>";
        let b = para_windows(html);
        let s = std::str::from_utf8(&b).unwrap();
        let dice = |que: &str| -> usize {
            let i = s.find(que).unwrap() + que.len();
            s[i..i + 10].parse().unwrap()
        };
        assert_eq!(&b[dice("StartFragment:")..dice("EndFragment:")], html.as_bytes());
        assert!(b[dice("StartHTML:")..].starts_with(b"<html>"));
        assert_eq!(dice("EndHTML:"), b.len());
    }
}
