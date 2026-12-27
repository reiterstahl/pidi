//! Lo que se le agregó a un PDF después de firmarlo.
//!
//! Una firma de largo plazo sigue creciendo: detrás se guardan certificados, listas de anulados y un
//! sello de tiempo. Eso no cambia el documento, y así se reconoce. Ante la menor duda, la respuesta
//! es que sí cambió: alguien podría disfrazar un cambio de sello.
//!
//! Las referencias pueden venir en una tabla clásica, comprimidas en un flujo o de las dos formas a la
//! vez, y los objetos pueden ir sueltos o guardados dentro de otro.

use crate::archivo::leer_en;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;

const MAXIMO: u64 = 256 << 20;
/// Lo más que puede ocupar un flujo ya descomprimido: uno malicioso podría llenar la memoria.
const FLUJO_MAXIMO: usize = 64 << 20;

type Dic = BTreeMap<Vec<u8>, Valor>;
/// Número de cada objeto y dónde está. `None` si se borró.
type Tabla = Vec<(u32, Option<Lugar>)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lugar {
    /// En esa posición del archivo.
    En(u64),
    /// Dentro de otro objeto, y cuál de los que guarda.
    Dentro(u32, usize),
}

#[derive(Clone, Debug, PartialEq)]
enum Valor {
    /// Números, `true`, `false` y `null`, tal como están escritos.
    Simple(Vec<u8>),
    Nombre(Vec<u8>),
    Texto(Vec<u8>),
    Lista(Vec<Valor>),
    Dic(Dic),
    Ref(u32),
}

impl Valor {
    fn dic(&self) -> Option<&Dic> {
        if let Self::Dic(d) = self { Some(d) } else { None }
    }

    fn lista(&self) -> Option<&[Valor]> {
        if let Self::Lista(l) = self { Some(l) } else { None }
    }

    fn numero(&self) -> Option<f64> {
        if let Self::Simple(n) = self { std::str::from_utf8(n).ok()?.parse().ok() } else { None }
    }

    fn entero(&self) -> Option<usize> {
        if let Self::Simple(n) = self { std::str::from_utf8(n).ok()?.parse().ok() } else { None }
    }

    fn es(&self, nombre: &str) -> bool {
        matches!(self, Self::Nombre(n) if n == nombre.as_bytes())
    }

    fn citas(&self, a: &mut HashSet<u32>) {
        match self {
            Self::Ref(n) => _ = a.insert(*n),
            Self::Lista(l) => l.iter().for_each(|v| v.citas(a)),
            Self::Dic(d) => d.values().for_each(|v| v.citas(a)),
            _ => {}
        }
    }
}

fn blanco(c: u8) -> bool {
    matches!(c, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ')
}

fn comun(c: u8) -> bool {
    !blanco(c) && !b"()<>[]{}/%".contains(&c)
}

/// El mismo número siempre escrito igual: `612.0`, `+612` y `612` son el mismo, y al guardar un
/// sello hay programas que los pasan de una forma a otra. Es exacto, sin redondear. Lo que no sea un
/// número bien escrito queda como está.
fn sin_adornos(p: &[u8]) -> Vec<u8> {
    let (signo, resto) = match p {
        [b'-', resto @ ..] => (&b"-"[..], resto),
        [b'+', resto @ ..] => (&b""[..], resto),
        _ => (&b""[..], p),
    };
    let punto = resto.iter().position(|&c| c == b'.').unwrap_or(resto.len());
    let (entera, decimal) = (&resto[..punto], resto.get(punto + 1..).unwrap_or_default());
    let mut cifras = entera.iter().chain(decimal);
    if entera.len() + decimal.len() == 0 || !cifras.all(u8::is_ascii_digit) {
        return p.to_vec();
    }
    let desde = entera.iter().position(|&c| c != b'0').unwrap_or(entera.len());
    let hasta = decimal.iter().rposition(|&c| c != b'0').map_or(0, |i| i + 1);
    let entera = if desde == entera.len() { b"0" } else { &entera[desde..] };
    match (entera, &decimal[..hasta]) {
        (b"0", b"") => b"0".to_vec(), // tampoco hay un cero negativo
        (e, b"") => [signo, e].concat(),
        (e, d) => [signo, e, b".", d].concat(),
    }
}

struct Objeto<'a> {
    numero: u32,
    valor: Valor,
    flujo: Option<&'a [u8]>,
}

impl Objeto<'_> {
    fn dic(&self) -> Option<&Dic> {
        self.valor.dic()
    }

    fn es(&self, tipo: &str) -> bool {
        self.flujo.is_some()
            && self.dic().and_then(|d| d.get(&b"Type"[..])).is_some_and(|t| t.es(tipo))
    }

    /// El flujo sin comprimir. Solo conoce la compresión que usan todos para esto.
    fn datos(&self) -> Option<Cow<'_, [u8]>> {
        let (d, f) = (self.dic()?, self.flujo?);
        let solo = |v: &'_ Valor| match v {
            Valor::Lista(l) => (l.len() == 1).then(|| l[0].clone()),
            v => Some(v.clone()),
        };
        let Some(filtro) = d.get(&b"Filter"[..]) else { return Some(f.into()) };
        solo(filtro)?.es("FlateDecode").then_some(())?;
        let datos =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(f, FLUJO_MAXIMO).ok()?;
        let Some(p) = d.get(&b"DecodeParms"[..]) else { return Some(datos.into()) };
        let p = solo(p)?;
        let ver = |k: &str, falta: usize| match p.dic()?.get(k.as_bytes()) {
            Some(v) => v.entero(),
            None => Some(falta),
        };
        match ver("Predictor", 1)? {
            1 => return Some(datos.into()),
            10..=15 if ver("Colors", 1)? == 1 && ver("BitsPerComponent", 8)? == 8 => {}
            _ => return None,
        }
        // Cada fila empieza con el modo en que se resta de la anterior.
        let ancho = ver("Columns", 1)?;
        (ancho > 0 && datos.len() % (ancho.checked_add(1)?) == 0).then_some(())?;
        let mut salida: Vec<u8> = Vec::with_capacity(datos.len());
        for fila in datos.chunks(ancho + 1) {
            let previa = salida.len().checked_sub(ancho);
            for (i, &v) in fila[1..].iter().enumerate() {
                let arriba = previa.map_or(0, |p| salida[p + i]);
                let lado = if i > 0 { salida[salida.len() - 1] } else { 0 };
                salida.push(v.wrapping_add(match fila[0] {
                    0 => 0,
                    1 => lado,
                    2 => arriba,
                    _ => return None,
                }));
            }
        }
        Some(salida.into())
    }

    /// Una tabla de referencias comprimida.
    fn tabla(&self) -> Option<Tabla> {
        self.es("XRef").then_some(())?;
        let d = self.dic()?;
        let enteros = |k: &str| -> Option<Vec<usize>> {
            d.get(k.as_bytes())?.lista()?.iter().map(Valor::entero).collect()
        };
        let anchos: [usize; 3] = enteros("W")?.try_into().ok()?;
        anchos.iter().all(|&a| a <= 8).then_some(())?;
        let indice = match d.get(&b"Index"[..]) {
            Some(_) => enteros("Index")?,
            None => vec![0, d.get(&b"Size"[..])?.entero()?],
        };
        let datos = self.datos()?;
        let mut resto = &datos[..];
        let mut t = vec![];
        for par in indice.chunks(2) {
            let &[primero, cuantos] = par else { return None };
            for n in primero..primero.checked_add(cuantos)? {
                let mut campos = [1u64, 0, 0]; // sin tipo escrito, es una posición
                for (campo, ancho) in campos.iter_mut().zip(anchos) {
                    let (este, luego) = resto.split_at_checked(ancho)?;
                    if ancho > 0 {
                        *campo = este.iter().fold(0, |s, &b| s << 8 | b as u64);
                    }
                    resto = luego;
                }
                let lugar = match campos {
                    [0, ..] => None,
                    [1, p, _] => Some(Lugar::En(p)),
                    [2, o, i] => Some(Lugar::Dentro(o.try_into().ok()?, i.try_into().ok()?)),
                    _ => return None,
                };
                t.push((n.try_into().ok()?, lugar));
            }
        }
        resto.is_empty().then_some(t)
    }

    /// Los objetos que guarda adentro.
    fn contenido(&self) -> Option<Vec<(u32, Valor)>> {
        self.es("ObjStm").then_some(())?;
        let d = self.dic()?;
        // Con esto, seguiría en otro.
        (!d.contains_key(&b"Extends"[..])).then_some(())?;
        let (n, primero) = (d.get(&b"N"[..])?.entero()?, d.get(&b"First"[..])?.entero()?);
        let datos = self.datos()?;
        let mut indice = Texto { d: &datos, i: 0 };
        let mut objetos = vec![];
        for _ in 0..n {
            let numero = indice.entero()?.try_into().ok()?;
            let i = primero.checked_add(indice.entero()?.try_into().ok()?)?;
            (indice.i <= primero).then_some(())?;
            objetos.push((numero, Texto { d: &datos, i }.valor(0)?));
        }
        Some(objetos)
    }
}

struct Texto<'a> {
    d: &'a [u8],
    i: usize,
}

impl<'a> Texto<'a> {
    fn ver(&self) -> Option<u8> {
        self.d.get(self.i).copied()
    }

    fn tomar(&mut self, t: &[u8]) -> Option<()> {
        self.d.get(self.i..)?.starts_with(t).then(|| self.i += t.len())
    }

    fn saltar(&mut self) {
        while let Some(c) = self.ver() {
            if c == b'%' {
                while !matches!(self.ver(), None | Some(b'\r' | b'\n')) {
                    self.i += 1;
                }
            } else if blanco(c) {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn palabra(&mut self) -> &'a [u8] {
        self.saltar();
        let desde = self.i;
        while self.ver().is_some_and(comun) {
            self.i += 1;
        }
        self.d.get(desde..self.i).unwrap_or_default()
    }

    fn entero(&mut self) -> Option<u64> {
        let p = self.palabra();
        // Sin signo, que `parse` sí acepta.
        if !p.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(p).ok()?.parse().ok()
    }

    fn valor(&mut self, hondo: u32) -> Option<Valor> {
        if hondo > 40 {
            return None;
        }
        self.saltar();
        match self.ver()? {
            b'/' => self.nombre().map(Valor::Nombre),
            b'(' => self.literal().map(Valor::Texto),
            b'[' => {
                self.i += 1;
                let mut l = vec![];
                loop {
                    self.saltar();
                    if self.tomar(b"]").is_some() {
                        return Some(Valor::Lista(l));
                    }
                    l.push(self.valor(hondo + 1)?);
                }
            }
            b'<' if self.tomar(b"<<").is_some() => {
                let mut d = Dic::new();
                loop {
                    self.saltar();
                    if self.tomar(b">>").is_some() {
                        return Some(Valor::Dic(d));
                    }
                    let clave = self.nombre()?;
                    let v = self.valor(hondo + 1)?;
                    // Con una clave repetida, cada lector elige la suya.
                    if d.insert(clave, v).is_some() {
                        return None;
                    }
                }
            }
            b'<' => {
                self.i += 1;
                let mut t = vec![];
                loop {
                    let c = self.ver()?;
                    self.i += 1;
                    match c {
                        b'>' => break,
                        c if blanco(c) => {}
                        c => t.push((c as char).to_digit(16)? as u8),
                    }
                }
                Some(Valor::Texto(
                    t.chunks(2).map(|p| p[0] << 4 | p.get(1).unwrap_or(&0)).collect(),
                ))
            }
            _ => {
                let p = self.palabra();
                if p.is_empty() {
                    return None;
                }
                let luego = self.i;
                if let Some(n) = std::str::from_utf8(p).ok().and_then(|p| p.parse::<u32>().ok())
                    && self.entero().is_some()
                    && self.palabra() == b"R"
                {
                    return Some(Valor::Ref(n));
                }
                self.i = luego;
                let numero = p.iter().all(|c| c.is_ascii_digit() || b"+-.".contains(c));
                (numero || matches!(p, b"true" | b"false" | b"null"))
                    .then(|| Valor::Simple(sin_adornos(p)))
            }
        }
    }

    fn nombre(&mut self) -> Option<Vec<u8>> {
        self.tomar(b"/")?;
        let mut n = vec![];
        while let Some(c) = self.ver().filter(|&c| comun(c)) {
            self.i += 1;
            n.push(if c == b'#' {
                let h = std::str::from_utf8(self.d.get(self.i..self.i + 2)?).ok()?;
                self.i += 2;
                u8::from_str_radix(h, 16).ok()?
            } else {
                c
            });
        }
        Some(n)
    }

    /// Un texto entre paréntesis, sin interpretar: solo se compara.
    fn literal(&mut self) -> Option<Vec<u8>> {
        let desde = self.i;
        let mut abiertos = 0;
        loop {
            let c = self.ver()?;
            self.i += 1;
            match c {
                b'\\' => self.i += 1,
                b'(' => abiertos += 1,
                b')' => abiertos -= 1,
                _ => {}
            }
            if abiertos == 0 {
                return Some(self.d[desde..self.i].to_vec());
            }
        }
    }

    /// El número y lo que vale. Se detiene antes de `stream` o `endobj`.
    fn encabezado(&mut self) -> Option<(u32, Valor)> {
        let numero = self.entero()?.try_into().ok()?;
        self.entero()?;
        (self.palabra() == b"obj").then_some(())?;
        Some((numero, self.valor(0)?))
    }

    fn objeto(&mut self) -> Option<Objeto<'a>> {
        let (numero, valor) = self.encabezado()?;
        let mut fin = self.palabra();
        let mut flujo = None;
        if fin == b"stream" {
            self.tomar(b"\r\n").or_else(|| self.tomar(b"\n"))?;
            let largo = valor.dic()?.get(&b"Length"[..])?.numero()? as usize;
            let datos = self.d.get(self.i..self.i.checked_add(largo)?)?;
            self.i += largo;
            (self.palabra() == b"endstream").then_some(())?;
            fin = self.palabra();
            flujo = Some(datos);
        }
        (fin == b"endobj").then_some(Objeto { numero, valor, flujo })
    }

    /// Una tabla de referencias y su `trailer`.
    fn tabla(&mut self) -> Option<(Tabla, Dic)> {
        self.tomar(b"xref")?;
        let mut t = vec![];
        loop {
            let antes = self.i;
            if self.palabra() == b"trailer" {
                break;
            }
            self.i = antes;
            let (primero, cuantos) = (self.entero()?, self.entero()?);
            for n in primero..primero.checked_add(cuantos)? {
                let donde = self.entero()?;
                self.entero()?;
                t.push((
                    n.try_into().ok()?,
                    match self.palabra() {
                        b"n" => Some(Lugar::En(donde)),
                        b"f" => None,
                        _ => return None,
                    },
                ));
            }
        }
        Some((t, self.valor(0)?.dic()?.clone()))
    }
}

/// El documento como estaba al terminar en `d`.
struct Revision<'a> {
    d: &'a [u8],
    inicio: u64,
    donde: HashMap<u32, Option<Lugar>>,
    trailer: Dic,
}

impl<'a> Revision<'a> {
    fn leer(d: &'a [u8]) -> Option<Self> {
        d.starts_with(b"%PDF-").then_some(())?;
        let i = d.windows(9).rposition(|v| v == b"startxref")?;
        let mut t = Texto { d, i: i + 9 };
        let inicio = t.entero()?;
        t.saltar();
        (t.i == d.len()).then_some(())?;

        let (mut donde, mut trailer) = (HashMap::new(), None);
        let (mut sigue, mut vistas) = (Some(inicio), HashSet::new());
        while let Some(i) = sigue {
            vistas.insert(i).then_some(())?;
            let i = usize::try_from(i).ok()?;
            let comprimida = |i| {
                let o = Texto { d, i }.objeto()?;
                Some((o.tabla()?, o.dic()?.clone()))
            };
            let (tabla, t) = if d.get(i..)?.starts_with(b"xref") {
                let (mut clasica, t) = Texto { d, i }.tabla()?;
                // Lo que está en la comprimida figura como borrado en la clásica, para los lectores
                // que no la entienden.
                if let Some(v) = t.get(&b"XRefStm"[..]) {
                    let (tabla, _) = comprimida(v.entero()?)?;
                    let hay: HashSet<u32> = tabla.iter().map(|(n, _)| *n).collect();
                    clasica.retain(|(n, p)| p.is_some() || !hay.contains(n));
                    clasica.extend(tabla);
                }
                (clasica, t)
            } else {
                comprimida(i)?
            };
            for (n, p) in tabla {
                donde.entry(n).or_insert(p); // vale la más nueva
            }
            sigue = match t.get(&b"Prev"[..]) {
                Some(v) => Some(v.numero()? as u64),
                None => None,
            };
            trailer.get_or_insert(t);
        }
        Some(Self { d, inicio, donde, trailer: trailer? })
    }

    fn objeto(&self, numero: u32) -> Option<Objeto<'a>> {
        match (*self.donde.get(&numero)?)? {
            Lugar::En(i) => {
                let i = usize::try_from(i).ok()?;
                Texto { d: self.d, i }.objeto().filter(|o| o.numero == numero)
            }
            Lugar::Dentro(o, i) => {
                // El que guarda a otros nunca está guardado.
                matches!(self.donde.get(&o)?, Some(Lugar::En(_))).then_some(())?;
                let (n, valor) = self.objeto(o)?.contenido()?.into_iter().nth(i)?;
                (n == numero).then_some(Objeto { numero, valor, flujo: None })
            }
        }
    }

    /// Todos los objetos vigentes, y si llevan un flujo.
    fn todos(&self) -> Option<HashMap<u32, (Valor, bool)>> {
        let mut guardados = HashMap::new();
        let mut t = HashMap::new();
        for (&n, p) in &self.donde {
            let (numero, v) = match p {
                None => continue,
                Some(Lugar::En(i)) => {
                    let mut t = Texto { d: self.d, i: usize::try_from(*i).ok()? };
                    let (numero, v) = t.encabezado()?;
                    (numero, (v, t.palabra() == b"stream"))
                }
                Some(Lugar::Dentro(o, i)) => {
                    if !guardados.contains_key(o) {
                        matches!(self.donde.get(o)?, Some(Lugar::En(_))).then_some(())?;
                        guardados.insert(*o, self.objeto(*o)?.contenido()?);
                    }
                    let (numero, v) = guardados[o].get(*i)?;
                    (*numero, (v.clone(), false))
                }
            };
            (numero == n).then_some(())?;
            t.insert(n, v);
        }
        Some(t)
    }

    /// Sigue una referencia, si lo es.
    fn seguir(&self, v: &Valor) -> Option<Valor> {
        if let Valor::Ref(n) = v { Some(self.objeto(*n)?.valor) } else { Some(v.clone()) }
    }
}

fn todo(archivo: &File) -> Option<Vec<u8>> {
    let largo = archivo.metadata().ok()?.len();
    let mut d = vec![0; usize::try_from(largo).ok().filter(|_| largo <= MAXIMO)?];
    leer_en(archivo, 0, &mut d).ok()?;
    Some(d)
}

/// Los certificados que el documento guarda para que su firma se pueda comprobar más adelante.
/// Nada de esto está comprobado.
pub fn certificados(archivo: &File) -> Vec<Vec<u8>> {
    fn buscar(d: &[u8]) -> Option<Vec<Vec<u8>>> {
        let r = Revision::leer(d)?;
        let raiz = r.seguir(r.trailer.get(&b"Root"[..])?)?;
        let dss = r.seguir(raiz.dic()?.get(&b"DSS"[..])?)?;
        let lista = r.seguir(dss.dic()?.get(&b"Certs"[..])?)?;
        let uno = |v: &Valor| {
            let Valor::Ref(n) = v else { return None };
            let o = r.objeto(*n)?;
            o.datos().filter(|f| f.len() < 1 << 16).map(Cow::into_owned)
        };
        Some(lista.lista()?.iter().take(64).filter_map(uno).collect())
    }
    todo(archivo).and_then(|d| buscar(&d)).unwrap_or_default()
}

/// Si desde `fin` solo hay datos para comprobar la firma y sellos de tiempo.
pub(crate) fn solo_sellos(archivo: &File, fin: u64) -> bool {
    todo(archivo).is_some_and(|d| revisar(&d, fin as usize).is_some())
}

fn revisar(d: &[u8], fin: usize) -> Option<()> {
    let firmado = Revision::leer(d.get(..fin)?)?;
    let Some(&Valor::Ref(raiz)) = firmado.trailer.get(&b"Root"[..]) else { return None };

    // Todo lo agregado tiene que leerse de corrido, y cada tabla apuntar solo a lo que ya se leyó.
    let mut t = Texto { d, i: fin };
    let mut nuevos: HashMap<u32, Vec<Objeto>> = HashMap::new();
    let (mut posiciones, mut guardados) = (HashMap::new(), HashMap::new());
    let mut tablas: HashMap<u64, (Tabla, Dic)> = HashMap::new();
    let (mut anterior, mut cerrado, mut sueltos) = (firmado.inicio, false, 0);
    loop {
        t.saltar();
        let desde = t.i as u64;
        if t.i == d.len() {
            break;
        }
        let clasica = d[t.i..].starts_with(b"xref");
        cerrado = clasica || d[t.i..].starts_with(b"startxref");
        if !cerrado {
            let o = t.objeto()?;
            sueltos += 1;
            posiciones.insert(desde, o.numero);
            if o.es("XRef") {
                tablas.insert(desde, (o.tabla()?, o.dic()?.clone()));
            }
            if o.es("ObjStm") {
                let dentro = o.contenido()?;
                let numeros: Vec<u32> = dentro.iter().map(|(n, _)| *n).collect();
                // Con dos del mismo número no se sabría a cuál apunta la tabla.
                guardados.insert(o.numero, numeros).is_none().then_some(())?;
                for (numero, valor) in dentro {
                    nuevos.entry(numero).or_default().push(Objeto { numero, valor, flujo: None });
                }
            }
            nuevos.entry(o.numero).or_default().push(o);
            continue;
        }
        let bien = |tabla: &Tabla| {
            tabla.iter().all(|&(n, p)| match p {
                Some(Lugar::En(p)) => posiciones.get(&p) == Some(&n),
                Some(Lugar::Dentro(o, i)) => guardados.get(&o).and_then(|g| g.get(i)) == Some(&n),
                None => n == 0,
            })
        };
        let claves = |d: &Dic, mas: &[&str]| {
            let conocidas = ["Size", "Root", "Info", "ID", "Prev"];
            let conocida = |k: &[u8]| conocidas.iter().chain(mas).any(|c| c.as_bytes() == k);
            d.keys().all(|k| conocida(k))
        };
        let de_flujo = ["Type", "W", "Index", "Filter", "DecodeParms", "Length"];
        let mut trailer = None;
        if clasica {
            let (tabla, dic) = t.tabla()?;
            (bien(&tabla) && claves(&dic, &["XRefStm"])).then_some(())?;
            if let Some(v) = dic.get(&b"XRefStm"[..]) {
                let (tabla, dic) = tablas.get(&(v.entero()? as u64))?;
                (bien(tabla) && claves(dic, &de_flujo)).then_some(())?;
            }
            trailer = Some(dic);
        }
        (t.palabra() == b"startxref").then_some(())?;
        let inicio = t.entero()?;
        let trailer = match trailer {
            Some(t) => (inicio == desde).then_some(t)?,
            None => {
                let (tabla, dic) = tablas.get(&inicio)?;
                (bien(tabla) && claves(dic, &de_flujo)).then_some(dic.clone())?
            }
        };
        (trailer.get(&b"Root"[..])? == &Valor::Ref(raiz)).then_some(())?;
        (trailer.get(&b"Prev"[..])?.entero()? as u64 == anterior).then_some(())?;
        anterior = inicio;
    }
    cerrado.then_some(())?;
    // Un objeto escondido dentro de otro lo encontraría quien reconstruya la tabla por su cuenta.
    let encabezados = d[fin..].windows(4).filter(|v| blanco(v[0]) && &v[1..] == b"obj").count();
    (encabezados == sueltos).then_some(())?;

    // Lo que ya estaba, y a qué apuntaba.
    let viejos = firmado.todos()?;
    let mut citados = HashSet::new();
    for (v, flujo) in viejos.values() {
        // Una tabla comprimida nombra lo mismo que un `trailer`, y no es parte del documento.
        let tabla =
            *flujo && v.dic().and_then(|d| d.get(&b"Type"[..])).is_some_and(|t| t.es("XRef"));
        if !tabla {
            v.citas(&mut citados);
        }
    }
    let c = Cambios { nuevos: &nuevos, viejos: &viejos };
    let catalogo = viejos.get(&raiz)?.0.dic()?;
    let formulario = catalogo.get(&b"AcroForm"[..]);
    let info = firmado.trailer.get(&b"Info"[..]);
    let arbol = catalogo.get(&b"StructTreeRoot"[..]);
    let tabla = arbol.and_then(|a| c.ver(a)?.dic()?.get(&b"ParentTree"[..]));
    // Los metadatos no se ven, pero solo si nada más los usa.
    let metadatos = catalogo.get(&b"Metadata"[..]).filter(|m| {
        let mut otros = HashSet::new();
        for (n, (v, _)) in &viejos {
            match v {
                Valor::Dic(d) if *n == raiz => {
                    d.iter()
                        .filter(|(k, _)| *k != b"Metadata")
                        .for_each(|(_, v)| v.citas(&mut otros));
                }
                v => v.citas(&mut otros),
            }
        }
        matches!(m, Valor::Ref(n) if !otros.contains(n))
    });
    for (n, versiones) in &nuevos {
        for o in versiones {
            let este = Some(&Valor::Ref(*n));
            let bien = match viejos.get(n) {
                // Algo firmado ya apuntaba acá: el lugar estaba reservado para un cambio.
                None => !citados.contains(n),
                Some((v, true)) if o.flujo.is_some() => {
                    let xml = |d: &Dic| {
                        d.get(&b"Type"[..]).is_some_and(|t| t.es("Metadata"))
                            && d.get(&b"Subtype"[..]).is_some_and(|t| t.es("XML"))
                    };
                    metadatos == este && [v, &o.valor].iter().all(|v| v.dic().is_some_and(xml))
                }
                Some((v, false)) if o.flujo.is_none() => {
                    let permitido = |antes: &Dic, ahora: &Dic| {
                        *n == raiz && c.catalogo(antes, ahora)
                            || formulario == este && c.formulario(antes, ahora)
                            || antes.get(&b"Type"[..]).is_some_and(|t| t.es("Page"))
                                && c.crece(antes, ahora, "Annots", &[], &|v| c.sello(v))
                            || arbol == este && c.arbol(antes, ahora)
                            || antes.get(&b"Type"[..]).is_some_and(|t| t.es("StructElem"))
                                && c.crece(antes, ahora, "K", &[], &|v| c.rama(v))
                            || tabla == este && c.misma_tabla(v, &o.valor)
                            || info == este
                                && !citados.contains(n)
                                && ahora.values().all(sin_partes)
                    };
                    *v == o.valor
                        || v.dic().zip(o.valor.dic()).is_some_and(|(a, b)| permitido(a, b))
                }
                Some(_) => false,
            };
            bien.then_some(())?;
        }
    }
    Some(())
}

fn sin_partes(v: &Valor) -> bool {
    matches!(v, Valor::Simple(_) | Valor::Nombre(_) | Valor::Texto(_))
}

struct Cambios<'a> {
    nuevos: &'a HashMap<u32, Vec<Objeto<'a>>>,
    viejos: &'a HashMap<u32, (Valor, bool)>,
}

impl Cambios<'_> {
    /// Los datos de comprobación no se ven ni hacen nada. Lo demás tiene que seguir igual.
    fn catalogo(&self, antes: &Dic, ahora: &Dic) -> bool {
        let nada = Dic::new();
        let formulario = |d: &Dic| d.get(&b"AcroForm"[..]).cloned();
        iguales(antes, ahora, &["DSS", "Extensions", "AcroForm"])
            && match (formulario(antes), formulario(ahora)) {
                (a, b) if a == b => true,
                (None, Some(b)) => self.todas(&b, |d| self.formulario(&nada, d)),
                (Some(Valor::Dic(a)), Some(Valor::Dic(b))) => self.formulario(&a, &b),
                _ => false,
            }
    }

    fn formulario(&self, antes: &Dic, ahora: &Dic) -> bool {
        self.crece(antes, ahora, "Fields", &["SigFlags"], &|v| self.sello(v))
    }

    /// El árbol de accesibilidad, que también nombra los campos.
    fn arbol(&self, antes: &Dic, ahora: &Dic) -> bool {
        let tabla = |d: &Dic| d.get(&b"ParentTree"[..]).cloned();
        self.crece(antes, ahora, "K", &["ParentTree", "ParentTreeNextKey"], &|v| self.rama(v))
            && match (tabla(antes), tabla(ahora)) {
                (a, b) if a == b => true,
                (Some(a), Some(b)) => self.misma_tabla(&a, &b),
                _ => false,
            }
    }

    /// Una rama del árbol que no dice nada: solo apunta a un sello.
    fn rama(&self, v: &Valor) -> bool {
        matches!(v, Valor::Ref(_))
            && self.todas(v, |d| {
                let conocidas: [&[u8]; 5] = [b"Type", b"S", b"P", b"Pg", b"K"];
                d.keys().all(|k| conocidas.contains(&&k[..]))
                    && d.get(&b"S"[..]).is_some_and(|s| s.es("Form"))
                    && d.get(&b"K"[..]).and_then(Valor::dic).is_some_and(|k| {
                        k.keys().all(|k| [&b"Type"[..], b"Obj", b"Pg"].contains(&&k[..]))
                            && k.get(&b"Type"[..]).is_some_and(|t| t.es("OBJR"))
                            && k.get(&b"Obj"[..]).is_some_and(|o| self.sello(o))
                    })
            })
    }

    /// De qué rama es cada parte de cada página. Se puede escribir de nuevo entera, pero todo lo que
    /// decía tiene que seguir ahí, y lo que se suma son sellos.
    fn misma_tabla(&self, antes: &Valor, ahora: &Valor) -> bool {
        let leer = |v: &Valor| {
            let (mut t, mut quedan) = (BTreeMap::new(), 100_000);
            self.pares(v, &mut t, &mut quedan, 0).map(|()| t)
        };
        let Some((antes, ahora)) = leer(antes).zip(leer(ahora)) else { return false };
        let lista = |v: &Valor| self.ver(v).filter(|v| v.lista().is_some()).cloned();
        antes.iter().all(|(k, a)| {
            ahora.get(k).is_some_and(|b| a == b || lista(a).is_some_and(|a| lista(b) == Some(a)))
        }) && ahora.iter().all(|(k, v)| antes.contains_key(k) || self.rama(v))
    }

    fn pares(
        &self,
        v: &Valor,
        t: &mut BTreeMap<usize, Valor>,
        quedan: &mut u32,
        hondo: u32,
    ) -> Option<()> {
        *quedan = quedan.checked_sub(1).filter(|_| hondo < 20)?;
        let d = self.ver(v)?.dic()?;
        let conocidas: [&[u8]; 3] = [b"Nums", b"Kids", b"Limits"];
        d.keys().all(|k| conocidas.contains(&&k[..])).then_some(())?;
        if let Some(nums) = d.get(&b"Nums"[..]) {
            for par in self.ver(nums)?.lista()?.chunks(2) {
                let [k, v] = par else { return None };
                t.insert(k.entero()?, v.clone()).is_none().then_some(())?;
            }
        }
        if let Some(kids) = d.get(&b"Kids"[..]) {
            for k in self.ver(kids)?.lista()? {
                self.pares(k, t, quedan, hondo + 1)?;
            }
        }
        Some(())
    }

    /// Lo que vale, siguiendo una referencia. `None` si hay más de una versión.
    fn ver<'v>(&'v self, v: &'v Valor) -> Option<&'v Valor> {
        let Valor::Ref(n) = v else { return Some(v) };
        match (self.viejos.get(n), self.nuevos.get(n).map(Vec::as_slice)) {
            (Some((v, false)), None) => Some(v),
            (None, Some([o])) if o.flujo.is_none() => Some(&o.valor),
            _ => None,
        }
    }

    /// Igual que antes, salvo una lista que puede sumar al final lo que `vale`.
    fn crece(
        &self,
        antes: &Dic,
        ahora: &Dic,
        lista: &str,
        libres: &[&str],
        vale: &dyn Fn(&Valor) -> bool,
    ) -> bool {
        let sin = [libres, &[lista]].concat();
        let ver = |d: &Dic| d.get(lista.as_bytes()).cloned();
        iguales(antes, ahora, &sin)
            && match (ver(antes), ver(ahora)) {
                (a, b) if a == b => true,
                (None, Some(Valor::Lista(b))) => b.iter().all(vale),
                (Some(Valor::Lista(a)), Some(Valor::Lista(b))) => {
                    b.strip_prefix(&a[..]).is_some_and(|b| b.iter().all(vale))
                }
                // Con un solo hijo, no hacía falta una lista.
                (Some(a @ Valor::Ref(_)), Some(Valor::Lista(b))) => {
                    b.split_first().is_some_and(|(p, b)| *p == a && b.iter().all(vale))
                }
                _ => false,
            }
    }

    /// Un campo que no ocupa lugar en la página y contiene un sello de tiempo.
    fn sello(&self, v: &Valor) -> bool {
        const CLAVES: [&[u8]; 11] = [
            b"StructParent",
            b"Type",
            b"Subtype",
            b"FT",
            b"T",
            b"TU",
            b"F",
            b"Ff",
            b"Rect",
            b"P",
            b"V",
        ];
        matches!(v, Valor::Ref(_))
            && self.todas(v, |d| {
                let ver = |k: &str| d.get(k.as_bytes());
                let es = |k, n| ver(k).is_some_and(|v| v.es(n));
                let r: Option<Vec<f64>> = ver("Rect")
                    .and_then(Valor::lista)
                    .and_then(|l| l.iter().map(Valor::numero).collect());
                d.keys().all(|k| CLAVES.contains(&&k[..]))
                    && es("FT", "Sig")
                    && es("Subtype", "Widget")
                    && matches!(r.as_deref(), Some(&[a, b, c, d]) if a == c && b == d)
                    && ver("V").is_some_and(|v| {
                        self.todas(v, |s| {
                            let es = |k: &str, n| s.get(k.as_bytes()).is_some_and(|v| v.es(n));
                            es("Type", "DocTimeStamp") && es("SubFilter", "ETSI.RFC3161")
                        })
                    })
            })
    }

    /// Si es un diccionario, o apunta a uno agregado, y todas sus versiones cumplen.
    fn todas(&self, v: &Valor, cumple: impl Fn(&Dic) -> bool) -> bool {
        match v {
            Valor::Dic(d) => cumple(d),
            Valor::Ref(n) => {
                !self.viejos.contains_key(n)
                    && self.nuevos.get(n).is_some_and(|l| {
                        l.iter().all(|o| o.flujo.is_none() && o.valor.dic().is_some_and(&cumple))
                    })
            }
            _ => false,
        }
    }
}

fn iguales(a: &Dic, b: &Dic, salvo: &[&str]) -> bool {
    let quedan = |d: &Dic| -> Vec<(Vec<u8>, Valor)> {
        let importa = |k: &[u8]| !salvo.iter().any(|s| s.as_bytes() == k);
        d.iter().filter(|(k, _)| importa(k)).map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    quedan(a) == quedan(b)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const CATALOGO: &str = "<</Type/Catalog/Pages 2 0 R/StructTreeRoot 20 0 R/Metadata 25 0 R>>";
    const PAGINA: &str = "<</Type/Page/Parent 2 0 R/MediaBox[0 0 9 9]/Contents 4 0 R";

    /// Agrega objetos y su tabla, como cualquier programa que guarda cambios al final.
    fn agregar(d: &mut Vec<u8>, objetos: &[(u32, &str)], extra: &str) {
        let previo = Revision::leer(d).map(|r| r.inicio);
        let mut tabla = String::from("xref\n0 1\n0000000000 65535 f \n");
        for (n, t) in objetos {
            tabla += &format!("{n} 1\n{:010} 00000 n \n", d.len());
            d.extend(format!("{n} 0 obj\n{t}\nendobj\n").bytes());
        }
        let previo = previo.map_or(String::new(), |p| format!("/Prev {p}"));
        let i = d.len();
        d.extend(
            format!("{tabla}trailer\n<</Size 99/Root 1 0 R/Info 5 0 R{previo}{extra}>>\nstartxref\n{i}\n%%EOF\n")
                .bytes(),
        );
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Modo {
        Clasico,
        /// Todo en flujos, como Acrobat.
        Comprimido,
        /// Las dos tablas, como Word o iText.
        Mixto,
    }
    use Modo::*;

    /// Como `agregar`, pero lo que no lleva un flujo va guardado dentro de otro objeto.
    fn agregar_en(d: &mut Vec<u8>, objetos: &[(u32, &str)], modo: Modo) {
        if modo == Clasico {
            return agregar(d, objetos, "");
        }
        let previo = Revision::leer(d).unwrap();
        // Un número que ya se usó sería un cambio.
        let n = if previo.donde.contains_key(&90) { 92 } else { 90 };
        let previo = previo.inicio;
        let (dentro, sueltos): (Vec<_>, Vec<_>) =
            objetos.iter().partition(|o| !o.1.contains("stream"));
        let mut filas = vec![];
        let mut tabla = String::from("xref\n0 1\n0000000000 65535 f \n");
        let mut poner = |d: &mut Vec<u8>, n: u32, t: &[u8]| {
            tabla += &format!("{n} 1\n{:010} 00000 n \n", d.len());
            filas.push((n, 1u8, d.len() as u32, 0u8));
            d.extend([format!("{n} 0 obj\n").as_bytes(), t, b"\nendobj\n"].concat());
        };
        for (cada, t) in sueltos {
            poner(d, cada, t.as_bytes());
        }
        let (mut indice, mut datos) = (String::new(), String::new());
        for (n, t) in &dentro {
            indice += &format!("{n} {} ", datos.len());
            datos += &format!("{t} ");
        }
        let flujo = |dic: String, datos: &[u8]| {
            let z = miniz_oxide::deflate::compress_to_vec_zlib(datos, 6);
            let dic = format!("<<{dic}/Filter/FlateDecode/Length {}>>stream\n", z.len());
            [dic.as_bytes(), &z, b"\nendstream"].concat()
        };
        let dic = format!("/Type/ObjStm/N {}/First {}", dentro.len(), indice.len());
        poner(d, n, &flujo(dic, (indice + &datos).as_bytes()));
        filas.extend(dentro.iter().enumerate().map(|(i, o)| (o.0, 2, n, i as u8)));
        let i = d.len();
        filas.push((n + 1, 1, i as u32, 0));
        // Cada fila, restada de la anterior.
        let (mut previa, mut datos, mut cuales) = ([0; 6], vec![], String::new());
        for (cada, tipo, donde, cual) in filas {
            cuales += &format!("{cada} 1 ");
            let [a, b, c, e] = donde.to_be_bytes();
            let fila = [tipo, a, b, c, e, cual];
            datos.push(2);
            datos.extend(fila.iter().zip(previa).map(|(f, p)| f.wrapping_sub(p)));
            previa = fila;
        }
        let comun = format!("/Size 99/Root 1 0 R/Info 5 0 R/Prev {previo}");
        let dic = format!(
            "/Type/XRef/W[1 4 1]/Index[{cuales}]/DecodeParms<</Predictor 12/Columns 6>>{comun}"
        );
        let encabezado = format!("{} 0 obj\n", n + 1);
        d.extend([encabezado.as_bytes(), &flujo(dic, &datos)[..], b"\nendobj\n"].concat());
        let (mut trailer, mut inicio) = (String::new(), i);
        if modo == Mixto {
            inicio = d.len();
            trailer = format!("{tabla}trailer\n<<{comun}/XRefStm {i}>>\n");
        }
        d.extend(format!("{trailer}startxref\n{inicio}\n%%EOF\n").bytes());
    }

    fn firmado() -> Vec<u8> {
        let mut d = b"%PDF-1.7\n".to_vec();
        let pagina = format!("{PAGINA}/Otro 77 0 R>>");
        agregar(
            &mut d,
            &[
                (1, CATALOGO),
                (20, "<</Type/StructTreeRoot/K 21 0 R/ParentTree 22 0 R/ParentTreeNextKey 1>>"),
                (21, "<</Type/StructElem/S/Document/P 20 0 R/K[23 0 R]>>"),
                (22, "<</Nums[0 24 0 R]>>"),
                (23, "<</Type/StructElem/S/P/P 21 0 R/K 0>>"),
                (24, "[23 0 R 23 0 R]"),
                (25, "<</Type/Metadata/Subtype/XML/Length 1>>\nstream\na\nendstream"),
                (2, "<</Type/Pages/Count 1/Kids[3 0 R]>>"),
                (3, &pagina),
                (4, "<</Length 5>>\nstream\n0 0 m\nendstream"),
                (5, "<</Title(Contrato)>>"),
            ],
            "",
        );
        d
    }

    const SELLO: &str = "<</FT/Sig/T(S)/StructParent 1/Type/Annot/Subtype/Widget/F 132/Rect[0 0 0 0]/P 3 0 R/V 9 0 R>>";
    const HORA: &str =
        "<</Type/DocTimeStamp/Filter/Adobe.PPKLite/SubFilter/ETSI.RFC3161/Contents<00>>>";

    /// Lo que agrega una firma de largo plazo, con algunos objetos cambiados.
    fn largo_plazo(cambios: &[(u32, &str)], modo: Modo) -> bool {
        let pagina = format!("{PAGINA}/Otro 77 0 R/Annots[8 0 R]>>");
        let mut objetos = vec![
            (
                1,
                "<</Type/Catalog/Pages 2 0 R/StructTreeRoot 20 0 R/Metadata 25 0 R/DSS 6 0 R/AcroForm 10 0 R>>",
            ),
            (20, "<</Type/StructTreeRoot/K 21 0 R/ParentTree 30 0 R/ParentTreeNextKey 2>>"),
            (21, "<</Type/StructElem/S/Document/P 20 0 R/K[23 0 R 31 0 R]>>"),
            (25, "<</Type/Metadata/Subtype/XML/Length 1>>\nstream\nb\nendstream"),
            (30, "<</Nums[0 32 0 R 1 31 0 R]>>"),
            (31, "<</Type/StructElem/S/Form/P 21 0 R/Pg 3 0 R/K<</Type/OBJR/Obj 8 0 R>>>>"),
            (32, "[23 0 R 23 0 R]"),
            (3, pagina.as_str()),
            (5, "<</Title(Contrato)/Producer(Otro)>>"),
            (6, "<</Certs[7 0 R]>>"),
            (7, "<</Length 3>>\nstream\nabc\nendstream"),
            (8, SELLO),
            (9, HORA),
            (10, "<</Fields[8 0 R]/SigFlags 3>>"),
        ];
        for c in cambios {
            objetos.retain(|o| o.0 != c.0);
            objetos.push(*c);
        }
        let mut d = firmado();
        let fin = d.len();
        agregar_en(&mut d, &objetos, modo);
        // La segunda vuelta comprueba que lo comprimido también se lee como parte de lo firmado.
        revisar(&d, fin).is_some() && {
            let fin = d.len();
            agregar_en(&mut d, &[(5, "<</Title(Otra vez)>>")], modo);
            revisar(&d, fin).is_some()
        }
    }

    #[test]
    fn los_datos_de_largo_plazo_no_son_un_cambio() {
        for modo in [Clasico, Comprimido, Mixto] {
            assert!(largo_plazo(&[], modo), "{modo:?}");
        }
        let mut d = firmado();
        let fin = d.len();
        let catalogo = CATALOGO.replace("/Pages", "/DSS<</Certs[]>>/Pages");
        agregar(&mut d, &[(1, &catalogo)], "");
        agregar(&mut d, &[(5, "<</Title(Contrato)>>")], "");
        assert!(revisar(&d, fin).is_some());
    }

    #[test]
    fn un_numero_escrito_de_otra_forma_es_el_mismo() {
        for (a, b) in [
            ("612.0", "612"),
            ("+612", "612"),
            ("007.50", "7.5"),
            (".5", "0.5"),
            ("-.50", "-0.5"),
            ("-0.0", "0"),
            ("5.", "5"),
            ("100", "100"),
        ] {
            assert_eq!(sin_adornos(a.as_bytes()), b.as_bytes(), "{a}");
        }
        // Lo que no se entiende no se toca.
        for t in ["", ".", "-", "--5", "1.2.3", "5-3", "true", "null"] {
            assert_eq!(sin_adornos(t.as_bytes()), t.as_bytes(), "{t}");
        }
        let pagina =
            |m: &str| format!("{PAGINA}/Otro 77 0 R/Annots[8 0 R]>>").replace("[0 0 9 9]", m);
        for modo in [Clasico, Comprimido, Mixto] {
            assert!(largo_plazo(&[(3, &pagina("[ 0.0 0.0 9.0 9.00 ]"))], modo), "{modo:?}");
            for otra in ["[0 0 9 9.01]", "[0 0 9 -9]", "[0 0 9 90]", "[0 0 9 0.9]"] {
                assert!(!largo_plazo(&[(3, &pagina(otra))], modo), "{modo:?} {otra}");
            }
        }
    }

    #[test]
    fn un_cambio_disfrazado_se_nota() {
        let con = |p: &str| format!("{PAGINA}/Otro 77 0 R{p}>>");
        let visible = SELLO.replace("[0 0 0 0]", "[0 0 9 9]");
        let con_aspecto = SELLO.replace("/F 132", "/F 132/AP<</N 7 0 R>>");
        let con_accion = SELLO.replace("/F 132", "/F 132/A<</S/JavaScript>>");
        for (n, t) in [
            (3, con("/Annots[8 0 R]").replace("4 0 R", "7 0 R").as_str()),
            (3, &con("/Annots[8 0 R]").replace("[0 0 9 9]", "[0 0 5 5]")),
            (3, &con("/Annots[8 0 R 7 0 R]")),
            (3, &con("/Annots[<</Subtype/FreeText>>]")),
            (3, &con("/Rotate 90")),
            (4, "<</Length 5>>\nstream\n1 1 m\nendstream"),
            (2, "<</Type/Pages/Count 2/Kids[3 0 R 3 0 R]>>"),
            (1, &CATALOGO.replace("2 0 R", "6 0 R")),
            (1, &CATALOGO.replace("/Pages", "/OpenAction 7 0 R/Pages")),
            (1, &CATALOGO.replace("/Type/Catalog", "/Type/Catalog/Type/Catalog")),
            (1, &CATALOGO.replace("25 0 R", "7 0 R")),
            (25, "<</Type/XObject/Subtype/Form/Length 1>>\nstream\nb\nendstream"),
            // El árbol: un texto que un lector de pantalla leería distinto.
            (20, "<</Type/StructTreeRoot/K 31 0 R/ParentTree 30 0 R>>"),
            (21, "<</Type/StructElem/S/Document/P 20 0 R/K[31 0 R]>>"),
            (21, "<</Type/StructElem/S/Document/P 20 0 R/K[23 0 R 31 0 R]/ActualText(No)>>"),
            (23, "<</Type/StructElem/S/P/P 21 0 R/K 0/Alt(Otra cosa)>>"),
            (31, "<</Type/StructElem/S/Form/P 21 0 R/Alt(No)/K<</Type/OBJR/Obj 8 0 R>>>>"),
            (31, "<</Type/StructElem/S/Form/P 21 0 R/K 0>>"),
            (30, "<</Nums[1 31 0 R]>>"),
            (30, "<</Nums[0 32 0 R 0 32 0 R 1 31 0 R]>>"),
            (30, "<</Nums[0 32 0 R 1 31 0 R 2 32 0 R]>>"),
            (30, "<</Kids[30 0 R]>>"),
            (32, "[23 0 R 31 0 R]"),
            (10, "<</Fields[8 0 R]/NeedAppearances true>>"),
            (8, &visible),
            (8, &con_aspecto),
            (8, &con_accion),
            (9, "<</Type/Sig/SubFilter/adbe.pkcs7.detached>>"),
            (5, "<</Title 7 0 R>>"),
            // Un lugar que la página firmada ya nombraba, y que estaba vacío.
            (77, "<</Length 0>>\nstream\n\nendstream"),
            // Un objeto dentro de otro.
            (7, "<</Length 26>>\nstream\n4 0 obj <</Length 0>> endob\nendstream"),
        ] {
            for modo in [Clasico, Comprimido, Mixto] {
                assert!(!largo_plazo(&[(n, t)], modo), "{modo:?} {n}: {t}");
            }
        }
        // Suelto se vería como otro objeto; comprimido, ningún lector lo busca ahí.
        assert!(!largo_plazo(&[(11, "<</Oculto(\n4 0 obj)>>")], Clasico));
    }

    #[test]
    fn la_tabla_solo_apunta_a_lo_agregado() {
        let bueno = {
            let mut d = firmado();
            agregar(&mut d, &[(5, "<</Title(A)>>")], "");
            d
        };
        let fin = firmado().len();
        assert!(revisar(&bueno, fin).is_some());
        let cambiar = |a: &str, b: &str| {
            let t = String::from_utf8(bueno[fin..].to_vec()).unwrap();
            assert!(t.contains(a), "{a}");
            [&bueno[..fin], t.replace(a, b).as_bytes()].concat()
        };
        let donde = format!("{fin:010}");
        for (a, b) in [
            ("5 1\n", "4 1\n"),
            (&*donde, "0000000009"),
            ("/Root 1 0 R", "/Root 5 0 R"),
            ("/Size 99", "/XRefStm 9"),
            ("/Size 99", "/Encrypt 5"),
            ("/Prev ", "/Prev 1"),
            ("startxref\n", "startxref\n1"),
            ("%%EOF\n", "%%EOF\n5 0 obj <<>> endobj\n"),
            ("%%EOF\n", "%%EOF\nalgo"),
            ("0000000000 65535 f", "0000000000 65535 f \n4 1\n0000000000 00001 f"),
        ] {
            assert!(revisar(&cambiar(a, b), fin).is_none(), "{a} -> {b}");
        }
    }

    #[test]
    fn la_tabla_comprimida_solo_apunta_a_lo_agregado() {
        // Sin comprimir de verdad, para poder tocarla byte por byte.
        let probar = |guardado: &str, filas: &[[u8; 4]], indice: &str, extra: &str| {
            let mut d = firmado();
            let fin = d.len();
            let previo = Revision::leer(&d).unwrap().inicio;
            d.extend(
                format!("90 0 obj\n<</Type/ObjStm/N 1/First 4/Length {}>>stream\n{guardado}\nendstream\nendobj\n", guardado.len())
                    .bytes(),
            );
            let (i, mut datos) = (d.len(), filas.concat());
            for f in datos.chunks_mut(4).filter(|f| f[0] == 1) {
                let p = if f[1] == 90 { fin } else { i } as u16;
                f[1..3].copy_from_slice(&p.to_be_bytes());
            }
            d.extend(
                format!("91 0 obj\n<</Type/XRef/W[1 2 1]/Index[{indice}]/Size 99/Root 1 0 R/Info 5 0 R/Prev {previo}{extra}/Length {}>>stream\n", datos.len())
                    .bytes(),
            );
            d.extend([&datos[..], b"\nendstream\nendobj\n"].concat());
            d.extend(format!("startxref\n{i}\n%%EOF\n").bytes());
            revisar(&d, fin).is_some()
        };
        let (guardado, indice) = ("5 0 <</Title(A)>>", "5 1 90 2");
        let filas = [[2, 0, 90, 0], [1, 90, 0, 0], [1, 91, 0, 0]];
        assert!(probar(guardado, &filas, indice, ""));
        assert!(!probar(guardado, &filas, indice, "/Encrypt 5 0 R"));
        assert!(!probar(guardado, &filas, "4 1 90 2", ""), "otro número");
        assert!(!probar(guardado, &filas, "5 1 90 3", ""), "faltan filas");
        assert!(!probar(guardado, &filas, "5 1 90 1", ""), "sobran filas");
        for mala in [[2, 0, 90, 1], [2, 0, 4, 0], [0, 0, 0, 0], [3, 0, 0, 0], [1, 90, 0, 0]] {
            assert!(!probar(guardado, &[mala, filas[1], filas[2]], indice, ""), "{mala:?}");
        }
        // Lo guardado se revisa igual, aunque la tabla no lo nombre.
        let sin = [filas[1], filas[2]];
        assert!(!probar("3 0 <</Type/Page>>", &sin, "90 2", ""));
        assert!(!probar("5 9 <</Title(A)>>", &filas, indice, ""));
    }

    #[test]
    fn un_archivo_roto_no_hace_caer_a_pidi() {
        for modo in [Clasico, Comprimido, Mixto] {
            romper(modo);
        }
    }

    fn romper(modo: Modo) {
        let mut d = firmado();
        let fin = d.len();
        let objetos = [(8, SELLO), (9, HORA), (7, "<</Length 3>>\nstream\nabc\nendstream")];
        agregar_en(&mut d, &objetos, modo);
        for i in 0..d.len() {
            _ = revisar(&d[..i], fin);
            for b in [0, b'<', b'(', b'9', b'\\', 0xFF] {
                let mut otro = d.clone();
                otro[i] = b;
                _ = revisar(&otro, fin);
            }
        }
    }
}
