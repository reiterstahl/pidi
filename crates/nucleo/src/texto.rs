//! El texto de una página: qué letras tiene y dónde están. Con eso la ventana selecciona sin
//! preguntarle nada a PDFium, y el hilo de PDFium busca en todo el documento.

use std::ops::Range;

/// Un rectángulo de la página, en puntos desde su esquina de arriba a la izquierda, ya girada.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Caja {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Caja {
    pub(crate) fn vacia(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub(crate) fn alto(&self) -> f32 {
        self.y1 - self.y0
    }

    pub(crate) fn con(&self, o: &Caja) -> Caja {
        Caja {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    /// Cuánto le falta a un punto para estar adentro, a lo ancho y a lo alto.
    fn lejos(&self, x: f32, y: f32) -> (f32, f32) {
        let falta = |v: f32, a: f32, b: f32| (a - v).max(v - b).max(0.0);
        (falta(x, self.x0, self.x1), falta(y, self.y0, self.y1))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Letra {
    pub signo: char,
    /// Vacía en los espacios y saltos de línea que el PDF no dice, pero se deducen.
    pub caja: Caja,
}

/// Letras seguidas en el mismo renglón.
struct Tramo {
    letras: Range<usize>,
    caja: Caja,
}

/// A dónde lleva lo que se puede tocar en una hoja. No hay más: ni archivos, ni programas, ni acciones.
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    /// Una página web o un correo, tal como se le puede pasar a Windows.
    Web(String),
    /// Otro lugar del documento. `arriba`, en puntos desde el borde de la hoja, si lo dice.
    Pagina { numero: usize, hoja: (f32, f32), arriba: Option<f32> },
    /// La seña de una firma: lo que se sabe de las firmas del documento. Que haya seña no quiere decir que haya firma.
    Firma,
}

impl Destino {
    /// La dirección que trae el documento, si es de las que se pueden abrir.
    pub fn web(direccion: &str) -> Option<Self> {
        const LARGO: usize = 2048;
        let d = direccion.trim();
        // Las que no se ven o dan vuelta el texto harían que se lea una dirección que no es.
        let engana = |c: char| {
            matches!(c, '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}'..='\u{200F}'
                | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
        };
        if d.len() > LARGO || d.chars().any(|c| c.is_control() || engana(c)) {
            return None;
        }
        let empieza = |con: &str| d.get(..con.len()).is_some_and(|i| i.eq_ignore_ascii_case(con));
        let sigue = |con: &str| empieza(con) && d.len() > con.len();
        let falta = match () {
            _ if sigue("https://") || sigue("http://") || sigue("mailto:") => "",
            _ if sigue("www.") => "http://",
            _ => return None,
        };
        let mut limpia = String::from(falta);
        for c in d.chars() {
            match c {
                // En una dirección no van, y Windows arma con ella una línea de comandos.
                ' ' | '"' | '\\' | '<' | '>' | '^' | '`' | '{' | '|' | '}' => {
                    limpia += &format!("%{:02X}", c as u32);
                }
                c => limpia.push(c),
            }
        }
        se_entiende(&limpia).then_some(Self::Web(limpia))
    }
}

/// Si está claro a dónde va una dirección que ya empieza como corresponde.
fn se_entiende(d: &str) -> bool {
    let Some((esquema, resto)) = d.split_once(':') else { return false };
    if esquema.eq_ignore_ascii_case("mailto") {
        // Algunos programas de correo aceptan `attach`, que adjunta un archivo de quien escribe.
        let conocido = |c: &str| {
            let nombre = c.split('=').next().unwrap_or_default();
            ["to", "cc", "subject", "body"].iter().any(|n| nombre.eq_ignore_ascii_case(n))
        };
        return resto
            .split_once('?')
            .is_none_or(|(_, campos)| campos.split('&').filter(|c| !c.is_empty()).all(conocido));
    }
    let servidor = resto.trim_start_matches('/').split(['/', '?', '#']).next().unwrap_or_default();
    // «https://mibanco.com@otro.com» lleva a otro.com.
    !servidor.is_empty() && !servidor.starts_with(':') && !servidor.contains('@')
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enlace {
    pub caja: Caja,
    pub destino: Destino,
}

pub struct Texto {
    /// Tamaño de la página.
    pub hoja: (f32, f32),
    /// Manda el primero que haya en un punto.
    pub enlaces: Vec<Enlace>,
    letras: Vec<Letra>,
    tramos: Vec<Tramo>,
}

/// Un lugar entre dos letras: la página y cuántas letras hay antes.
pub type Lugar = (usize, usize);

impl Texto {
    pub fn nuevo(hoja: (f32, f32), letras: Vec<Letra>) -> Self {
        let mut tramos: Vec<Tramo> = Vec::new();
        for (i, l) in letras.iter().enumerate().filter(|(_, l)| !l.caja.vacia()) {
            let c = l.caja;
            if let Some(t) = tramos.last_mut() {
                let junto = c.y1.min(t.caja.y1) - c.y0.max(t.caja.y0);
                let hueco = (c.x0 - t.caja.x1).max(t.caja.x0 - c.x1);
                let alto = c.alto().min(t.caja.alto());
                if junto > alto * 0.5 && hueco < c.alto().max(t.caja.alto()) * 1.5 {
                    t.letras.end = i + 1;
                    t.caja = t.caja.con(&c);
                    continue;
                }
            }
            tramos.push(Tramo { letras: i..i + 1, caja: c });
        }
        Self { hoja, enlaces: vec![], letras, tramos }
    }

    pub fn largo(&self) -> usize {
        self.letras.len()
    }

    pub(crate) fn letras(&self) -> &[Letra] {
        &self.letras
    }

    pub fn con_enlaces(self, enlaces: Vec<Enlace>) -> Self {
        Self { enlaces, ..self }
    }

    pub fn enlace_en(&self, (x, y): (f32, f32)) -> Option<&Destino> {
        let e = self.enlaces.iter().find(|e| e.caja.lejos(x, y) == (0.0, 0.0))?;
        Some(&e.destino)
    }

    /// Si en ese punto hay texto.
    pub fn hay_en(&self, (x, y): (f32, f32), margen: f32) -> bool {
        self.tramos.iter().any(|t| {
            let (dx, dy) = t.caja.lejos(x, y);
            dx <= margen && dy <= margen
        })
    }

    /// La letra más cercana a un punto. Primero manda el renglón: a la derecha de uno corto, la
    /// última de ese y no una de arriba.
    fn letra_en(&self, (x, y): (f32, f32)) -> Option<usize> {
        let distancia = |c: &Caja| match c.lejos(x, y) {
            (dx, 0.0) => dx,
            (dx, dy) => 1e6 + dy * 20.0 + dx,
        };
        let cerca = |a: &Caja, b: &Caja| distancia(a).total_cmp(&distancia(b));
        let t = self.tramos.iter().min_by(|a, b| cerca(&a.caja, &b.caja))?;
        // Dentro del tramo solo importa a lo ancho: una coma es más baja que una mayúscula.
        t.letras.clone().filter(|&i| !self.letras[i].caja.vacia()).min_by(|&a, &b| {
            let dx = |i: usize| self.letras[i].caja.lejos(x, y).0;
            dx(a).total_cmp(&dx(b))
        })
    }

    /// Entre qué letras cae un punto. `None` si la página no tiene texto.
    pub fn lugar_en(&self, p: (f32, f32)) -> Option<usize> {
        let i = self.letra_en(p)?;
        let c = &self.letras[i].caja;
        Some(i + (p.0 > (c.x0 + c.x1) / 2.0) as usize)
    }

    /// La palabra que está en ese punto, o el signo.
    pub fn palabra_en(&self, p: (f32, f32)) -> Option<Range<usize>> {
        let i = self.letra_en(p)?;
        let es = |i: usize| self.letras[i].signo.is_alphanumeric() || self.letras[i].signo == '_';
        if !es(i) {
            return Some(i..i + 1);
        }
        let desde = (0..i).rev().take_while(|&j| es(j)).last().unwrap_or(i);
        let hasta = (i..self.letras.len()).take_while(|&j| es(j)).last().unwrap_or(i);
        Some(desde..hasta + 1)
    }

    /// El renglón que está en ese punto.
    pub fn renglon_en(&self, p: (f32, f32)) -> Option<Range<usize>> {
        let i = self.letra_en(p)?;
        let salto = |j: &usize| matches!(self.letras[*j].signo, '\r' | '\n');
        let desde = (0..i).rev().find(salto).map_or(0, |j| j + 1);
        let hasta = (i..self.letras.len()).find(salto).unwrap_or(self.letras.len());
        Some(desde..hasta)
    }

    /// Los rectángulos que ocupan esas letras, uno por renglón.
    pub fn cajas(&self, r: Range<usize>) -> Vec<Caja> {
        let suyas = |t: &Tramo| {
            let (desde, hasta) = (t.letras.start.max(r.start), t.letras.end.min(r.end));
            let letras = self.letras.get(desde..hasta)?;
            let c =
                letras.iter().map(|l| l.caja).filter(|c| !c.vacia()).reduce(|a, b| a.con(&b))?;
            // Todo el renglón con el mismo alto.
            Some(Caja { y0: t.caja.y0, y1: t.caja.y1, ..c })
        };
        self.tramos.iter().filter_map(suyas).collect()
    }

    /// Lo que se copia. Una palabra cortada con guion al final del renglón vuelve a ser una.
    pub fn copiar(&self, r: Range<usize>) -> String {
        let hasta = r.end.min(self.letras.len());
        let r = r.start.min(hasta)..hasta;
        let mut s = String::with_capacity(r.len());
        let mut cortada = false;
        for l in &self.letras[r] {
            match l.signo {
                NADA => {}
                CORTE => cortada = true,
                '\r' | '\n' if cortada => {}
                c => {
                    cortada = false;
                    s.push(c);
                }
            }
        }
        s
    }

    pub(crate) fn plegar(&self) -> Plegado {
        let mut p = Plegado::default();
        let mut cortada = false;
        for (i, l) in self.letras.iter().enumerate() {
            match l.signo {
                NADA => {}
                CORTE => cortada = true,
                '\r' | '\n' if cortada => {}
                c => {
                    cortada = false;
                    p.agregar(c, i);
                }
            }
        }
        p
    }
}

/// El guion que corta una palabra al final del renglón. PDFium lo marca de más de una manera.
pub(crate) const CORTE: char = '\u{2}';
/// Una letra que ya se contó con la anterior.
pub(crate) const NADA: char = '\0';

pub(crate) fn signo(codigo: u32) -> char {
    match codigo {
        0x2 | 0xFFFE | 0xAD => CORTE,
        c => char::from_u32(c).unwrap_or('\u{FFFD}'),
    }
}

/// Un texto sin las diferencias que no importan al buscar: mayúsculas, tildes, ligaduras y saltos de
/// línea.
#[derive(Default)]
pub(crate) struct Plegado {
    signos: Vec<char>,
    /// De qué letra de la página sale cada signo.
    letras: Vec<u32>,
}

impl Plegado {
    pub fn de(s: &str) -> Self {
        let mut p = Self::default();
        for (i, c) in s.chars().enumerate() {
            p.agregar(c, i);
        }
        p
    }

    pub fn largo(&self) -> usize {
        self.signos.len()
    }

    /// Si no hay nada que buscar.
    pub fn en_blanco(&self) -> bool {
        self.signos.iter().all(|c| *c == ' ')
    }

    fn agregar(&mut self, c: char, letra: usize) {
        let separado = self.signos.last().is_none_or(|u| *u == ' ');
        let mut poner = |c: char| {
            self.signos.push(c);
            self.letras.push(letra as u32);
        };
        match c {
            c if c.is_whitespace() || c.is_control() => {
                if !separado {
                    poner(' ');
                }
            }
            '\u{300}'..='\u{36F}' => {} // una tilde suelta
            _ => {
                for c in c.to_lowercase() {
                    match sin_tilde(c) {
                        Ok(c) => poner(c),
                        Err(varias) => varias.chars().for_each(&mut poner),
                    }
                }
            }
        }
    }

    /// Dónde aparece, como letras de la página.
    pub fn buscar(&self, que: &Plegado) -> Vec<Range<usize>> {
        let (n, mut i, mut v) = (que.signos.len(), 0, vec![]);
        while n > 0 && i + n <= self.signos.len() {
            if self.signos[i..i + n] == que.signos[..] {
                v.push(self.letras[i] as usize..self.letras[i + n - 1] as usize + 1);
                i += n;
            } else {
                i += 1;
            }
        }
        v
    }
}

/// La ñ no es una n con adorno: es otra letra.
fn sin_tilde(c: char) -> Result<char, &'static str> {
    Ok(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ő' | 'ø' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'š' | 'ş' | 'ș' | 'ſ' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        '‘' | '’' | '‚' | '′' => '\'',
        '“' | '”' | '„' | '«' | '»' | '″' => '"',
        '‐' | '‑' | '‒' | '–' | '—' | '−' => '-',
        'ﬀ' => return Err("ff"),
        'ﬁ' => return Err("fi"),
        'ﬂ' => return Err("fl"),
        'ﬃ' => return Err("ffi"),
        'ﬄ' => return Err("ffl"),
        'ﬅ' | 'ﬆ' => return Err("st"),
        'æ' => return Err("ae"),
        'œ' => return Err("oe"),
        'ß' => return Err("ss"),
        '…' => return Err("..."),
        c => c,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Cada letra mide 10 × 10, con renglones cada 14.
    fn texto(s: &str) -> Texto {
        let (mut x, mut y) = (0.0, 0.0);
        let letra = |signo| {
            let caja = Caja { x0: x, y0: y, x1: x + 10.0, y1: y + 10.0 };
            x += 10.0;
            match signo {
                '\n' => {
                    (x, y) = (0.0, y + 14.0);
                    Letra { signo, caja: Caja::default() }
                }
                '-' => Letra { signo: CORTE, caja },
                _ => Letra { signo, caja },
            }
        };
        Texto::nuevo((200.0, 200.0), s.chars().map(letra).collect())
    }

    #[test]
    fn solo_abre_paginas_y_correos() {
        for (trae, abre) in [
            ("https://ejemplo.com", Some("https://ejemplo.com")),
            ("  HTTP://Ejemplo.com/ñ  ", Some("HTTP://Ejemplo.com/ñ")),
            ("www.ejemplo.com", Some("http://www.ejemplo.com")),
            ("https://a.com/\" --algo \\", Some("https://a.com/%22%20--algo%20%5C")),
            ("https://", None),
            ("file:///C:/a.exe", None),
            ("\\\\servidor\\a.exe", None),
            ("javascript:alert(1)", None),
            ("ms-settings:", None),
            ("https://a.com/\0b", None),
            ("ejemplo.com", None),
            ("https://mibanco.com@otro.com/entrar", None),
            ("https://a.com/usuario@casa?x=@", Some("https://a.com/usuario@casa?x=@")),
            ("https:///a", Some("https:///a")),
            ("https:///", None),
            ("http://?a", None),
            ("http://:80/", None),
            ("https://a.com/\u{202E}fdp.exe", None),
            ("https://a\u{200B}.com", None),
            ("mailto:ana@a.com", Some("mailto:ana@a.com")),
            ("MAILTO:ana@a.com?Subject=Hola&body=x", Some("MAILTO:ana@a.com?Subject=Hola&body=x")),
            ("mailto:ana@a.com?attach=C:/x.txt", None),
            ("mailto:ana@a.com?subject=a&%61ttach=x", None),
            ("", None),
        ] {
            assert_eq!(Destino::web(trae), abre.map(|a| Destino::Web(a.into())), "{trae}");
        }
        assert_eq!(Destino::web(&format!("https://a.com/{}", "a".repeat(2048))), None);
    }

    #[test]
    fn el_punto_mas_cercano_respeta_el_renglon() {
        let t = texto("hola mundo\nsi\notro renglon");
        assert_eq!(t.lugar_en((3.0, 5.0)), Some(0));
        assert_eq!(t.lugar_en((8.0, 5.0)), Some(1));
        assert_eq!(t.lugar_en((-50.0, 5.0)), Some(0));
        // A la derecha del renglón corto, su final.
        assert_eq!(t.lugar_en((90.0, 20.0)), Some(13));
        assert_eq!(t.lugar_en((25.0, 500.0)), Some(16), "debajo de todo, el último renglón");
        assert!(t.hay_en((95.0, 5.0), 0.0) && !t.hay_en((95.0, 20.0), 2.0));
        assert_eq!(texto("").lugar_en((1.0, 1.0)), None);
    }

    #[test]
    fn palabras_renglones_y_cajas() {
        let t = texto("hola mundo\nsi, claro");
        assert_eq!(t.palabra_en((72.0, 5.0)), Some(5..10));
        assert_eq!(t.palabra_en((22.0, 20.0)), Some(13..14), "la coma va sola");
        assert_eq!(t.renglon_en((22.0, 20.0)), Some(11..20));
        let c = t.cajas(5..13);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0], Caja { x0: 50.0, y0: 0.0, x1: 100.0, y1: 10.0 });
        assert_eq!(c[1], Caja { x0: 0.0, y0: 14.0, x1: 20.0, y1: 24.0 });
        assert!(t.cajas(4..4).is_empty());
    }

    #[test]
    fn copia_y_une_lo_cortado() {
        let t = texto("una pala-\nbra\ny otra");
        assert_eq!(t.copiar(4..100), "palabra\ny otra");
    }

    #[test]
    fn busca_sin_importar_tildes_mayusculas_ni_renglones() {
        let en = |t: &str, que: &str| {
            let v = texto(t).plegar().buscar(&Plegado::de(que));
            v.into_iter().map(|r| (r.start, r.end)).collect::<Vec<_>>()
        };
        assert_eq!(en("La Canción\núltima", "cancion ultima"), [(3, 17)]);
        assert_eq!(en("la cancion", "CANCIÓN"), [(3, 10)]);
        assert_eq!(en("ana y ana", "ana"), [(0, 3), (6, 9)]);
        assert_eq!(en("la pala-\nbra", "palabra"), [(3, 12)]);
        assert_eq!(en("el ﬁn", "fin"), [(3, 5)]);
        assert_eq!(en("año", "ano"), []);
        assert_eq!(en("aaaa", "aa"), [(0, 2), (2, 4)]);
        assert!(Plegado::de("  ").en_blanco() && Plegado::de("").en_blanco());
        assert_eq!(en("algo", ""), []);
    }
}
