//! Lo que se le agregó a un PDF después de firmarlo.
//!
//! Una firma de largo plazo sigue creciendo: detrás se guardan certificados, listas de anulados y un
//! sello de tiempo. Eso no cambia el documento, y así se reconoce. Ante la menor duda, la respuesta
//! es que sí cambió: alguien podría disfrazar un cambio de sello.
//!
//! Solo entiende las tablas de referencias clásicas, no las comprimidas.

use crate::archivo::leer_en;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::File;

const MAXIMO: u64 = 256 << 20;

type Dic = BTreeMap<Vec<u8>, Valor>;
/// Número de cada objeto y dónde está. `None` si se borró.
type Tabla = Vec<(u32, Option<u64>)>;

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

struct Objeto<'a> {
    numero: u32,
    valor: Valor,
    flujo: Option<&'a [u8]>,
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
                    .then(|| Valor::Simple(p.to_vec()))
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
                        b"n" => Some(donde),
                        b"f" => None,
                        _ => return None,
                    },
                ));
            }
        }
        let trailer = self.valor(0)?.dic()?.clone();
        // Con esto habría otra tabla, comprimida, que Pidi no mira.
        (!trailer.contains_key(&b"XRefStm"[..])).then_some((t, trailer))
    }
}

/// El documento como estaba al terminar en `d`.
struct Revision<'a> {
    d: &'a [u8],
    inicio: u64,
    donde: HashMap<u32, Option<u64>>,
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
            let (tabla, t) = Texto { d, i: usize::try_from(i).ok()? }.tabla()?;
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

    fn texto(&self, numero: u32) -> Option<Texto<'a>> {
        let i = usize::try_from((*self.donde.get(&numero)?)?).ok()?;
        Some(Texto { d: self.d, i })
    }

    fn objeto(&self, numero: u32) -> Option<Objeto<'a>> {
        self.texto(numero)?.objeto().filter(|o| o.numero == numero)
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
            let filtrado = o.valor.dic()?.contains_key(&b"Filter"[..]);
            o.flujo.filter(|f| !filtrado && f.len() < 1 << 16).map(<[u8]>::to_vec)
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
    let mut posiciones = HashMap::new();
    let (mut anterior, mut cerrado) = (firmado.inicio, false);
    loop {
        t.saltar();
        let desde = t.i as u64;
        if t.i == d.len() {
            break;
        }
        cerrado = d[t.i..].starts_with(b"xref");
        if !cerrado {
            let o = t.objeto()?;
            posiciones.insert(desde, o.numero);
            nuevos.entry(o.numero).or_default().push(o);
            continue;
        }
        let (tabla, trailer) = t.tabla()?;
        for (n, p) in tabla {
            match p {
                Some(p) => (posiciones.get(&p) == Some(&n)).then_some(())?,
                None => (n == 0).then_some(())?,
            }
        }
        let conocidas: [&[u8]; 5] = [b"Size", b"Root", b"Info", b"ID", b"Prev"];
        trailer.keys().all(|k| conocidas.contains(&&k[..])).then_some(())?;
        (trailer.get(&b"Root"[..])? == &Valor::Ref(raiz)).then_some(())?;
        (trailer.get(&b"Prev"[..])?.numero()? as u64 == anterior).then_some(())?;
        (t.palabra() == b"startxref" && t.entero()? == desde).then_some(())?;
        anterior = desde;
    }
    cerrado.then_some(())?;
    // Un objeto escondido dentro de otro lo encontraría quien reconstruya la tabla por su cuenta.
    let encabezados = d[fin..].windows(4).filter(|v| blanco(v[0]) && &v[1..] == b"obj").count();
    (encabezados == nuevos.values().map(Vec::len).sum()).then_some(())?;

    // Lo que ya estaba, y a qué apuntaba.
    let (mut viejos, mut citados) = (HashMap::new(), HashSet::new());
    for (&n, p) in &firmado.donde {
        if p.is_some() {
            let mut t = firmado.texto(n)?;
            let (numero, v) = t.encabezado()?;
            (numero == n).then_some(())?;
            v.citas(&mut citados);
            viejos.insert(n, (v, t.palabra() == b"stream"));
        }
    }
    let c = Cambios { nuevos: &nuevos, viejos: &viejos };
    let catalogo = viejos.get(&raiz)?.0.dic()?;
    let formulario = catalogo.get(&b"AcroForm"[..]);
    let info = firmado.trailer.get(&b"Info"[..]);
    for (n, versiones) in &nuevos {
        for o in versiones {
            let bien = match viejos.get(n) {
                // Algo firmado ya apuntaba acá: el lugar estaba reservado para un cambio.
                None => !citados.contains(n),
                Some((v, false)) if o.flujo.is_none() => {
                    let este = Some(&Valor::Ref(*n));
                    let permitido = |antes: &Dic, ahora: &Dic| {
                        *n == raiz && c.catalogo(antes, ahora)
                            || formulario == este && c.formulario(antes, ahora)
                            || antes.get(&b"Type"[..]).is_some_and(|t| t.es("Page"))
                                && c.crece(antes, ahora, "Annots", &[])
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
        self.crece(antes, ahora, "Fields", &["SigFlags"])
    }

    /// Igual que antes, salvo una lista que puede sumar sellos al final.
    fn crece(&self, antes: &Dic, ahora: &Dic, lista: &str, libres: &[&str]) -> bool {
        let sin = [libres, &[lista]].concat();
        let ver = |d: &Dic| d.get(lista.as_bytes()).cloned();
        iguales(antes, ahora, &sin)
            && match (ver(antes), ver(ahora)) {
                (a, b) if a == b => true,
                (None, Some(Valor::Lista(b))) => b.iter().all(|v| self.sello(v)),
                (Some(Valor::Lista(a)), Some(Valor::Lista(b))) => {
                    b.strip_prefix(&a[..]).is_some_and(|b| b.iter().all(|v| self.sello(v)))
                }
                _ => false,
            }
    }

    /// Un campo que no ocupa lugar en la página y contiene un sello de tiempo.
    fn sello(&self, v: &Valor) -> bool {
        const CLAVES: [&[u8]; 10] =
            [b"Type", b"Subtype", b"FT", b"T", b"TU", b"F", b"Ff", b"Rect", b"P", b"V"];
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

    const CATALOGO: &str = "<</Type/Catalog/Pages 2 0 R>>";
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

    fn firmado() -> Vec<u8> {
        let mut d = b"%PDF-1.7\n".to_vec();
        let pagina = format!("{PAGINA}/Otro 77 0 R>>");
        agregar(
            &mut d,
            &[
                (1, CATALOGO),
                (2, "<</Type/Pages/Count 1/Kids[3 0 R]>>"),
                (3, &pagina),
                (4, "<</Length 5>>\nstream\n0 0 m\nendstream"),
                (5, "<</Title(Contrato)>>"),
            ],
            "",
        );
        d
    }

    const SELLO: &str =
        "<</FT/Sig/T(S)/Type/Annot/Subtype/Widget/F 132/Rect[0 0 0 0]/P 3 0 R/V 9 0 R>>";
    const HORA: &str =
        "<</Type/DocTimeStamp/Filter/Adobe.PPKLite/SubFilter/ETSI.RFC3161/Contents<00>>>";

    /// Lo que agrega una firma de largo plazo, con algunos objetos cambiados.
    fn largo_plazo(cambios: &[(u32, &str)]) -> bool {
        let pagina = format!("{PAGINA}/Otro 77 0 R/Annots[8 0 R]>>");
        let mut objetos = vec![
            (1, "<</Type/Catalog/Pages 2 0 R/DSS 6 0 R/AcroForm 10 0 R>>"),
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
        agregar(&mut d, &objetos, "");
        revisar(&d, fin).is_some()
    }

    #[test]
    fn los_datos_de_largo_plazo_no_son_un_cambio() {
        assert!(largo_plazo(&[]));
        let mut d = firmado();
        let fin = d.len();
        agregar(&mut d, &[(1, "<</Type/Catalog/Pages 2 0 R/DSS<</Certs[]>>>>")], "");
        agregar(&mut d, &[(5, "<</Title(Contrato)>>")], "");
        assert!(revisar(&d, fin).is_some());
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
            (1, "<</Type/Catalog/Pages 6 0 R>>"),
            (1, "<</Type/Catalog/Pages 2 0 R/OpenAction 7 0 R>>"),
            (1, "<</Type/Catalog/Type/Catalog/Pages 2 0 R>>"),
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
            (11, "<</Oculto(\n4 0 obj)>>"),
        ] {
            assert!(!largo_plazo(&[(n, t)]), "{n}: {t}");
        }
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
    fn un_archivo_roto_no_hace_caer_a_pidi() {
        let mut d = firmado();
        let fin = d.len();
        agregar(&mut d, &[(8, SELLO), (9, HORA), (7, "<</Length 3>>\nstream\nabc\nendstream")], "");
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
