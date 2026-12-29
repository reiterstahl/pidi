//! Lo que se dicen Pidi y el complemento que firma, que es otro programa. Hablan por la entrada y la
//! salida del complemento, un renglón por mensaje. El PIN no pasa por acá: lo pide el complemento. La
//! contraseña del documento sí, antes que nada: en los argumentos la vería cualquier otro programa.

use std::fs::{File, Metadata};
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;
use std::str::FromStr;
use std::time::UNIX_EPOCH;

/// Cuánto se puede achicar y agrandar el aviso de la firma.
pub const ESCALAS: (f32, f32) = (0.6, 2.0);
/// Ningún dibujo del aviso se acerca a esto.
const PIXELES_MAXIMOS: usize = 16 << 20;
/// Cuántos diseños del aviso se pueden ofrecer.
pub const DISENOS_MAXIMOS: usize = 13;
/// El último: la firma manuscrita de cada persona, que primero hay que cargar.
pub const MI_FIRMA: usize = DISENOS_MAXIMOS - 1;

/// Con qué contenido se abrió un archivo. Si después es otro, no es lo que la persona leyó.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edicion {
    largo: u64,
    /// En nanosegundos desde 1970. Cero si el sistema no lo dice.
    cambiado: u128,
}

impl Edicion {
    pub fn de(m: &Metadata) -> Self {
        let cambiado = m.modified().ok().and_then(|m| m.duration_since(UNIX_EPOCH).ok());
        Self { largo: m.len(), cambiado: cambiado.map_or(0, |d| d.as_nanos()) }
    }

    pub fn del_archivo(f: &File) -> io::Result<Self> {
        f.metadata().map(|m| Self::de(&m))
    }

    pub fn largo(&self) -> u64 {
        self.largo
    }
}

impl std::fmt::Display for Edicion {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}:{}", self.largo, self.cambiado)
    }
}

impl FromStr for Edicion {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        let (largo, cambiado) = s.split_once(':').ok_or(())?;
        Ok(Self {
            largo: largo.parse().map_err(|_| ())?,
            cambiado: cambiado.parse().map_err(|_| ())?,
        })
    }
}

/// Dónde va el aviso: la esquina de arriba a la izquierda, en puntos de la página como se ve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sitio {
    pub pagina: usize,
    pub x: f32,
    pub y: f32,
    pub escala: f32,
}

impl Sitio {
    /// Un buen lugar para empezar: abajo a la derecha de lo que se ve de la hoja, que es
    /// `(izquierda, arriba, derecha, abajo)`.
    pub fn inicial(
        pagina: usize,
        hoja: (f32, f32),
        medidas: (f32, f32),
        ve: (f32, f32, f32, f32),
    ) -> Self {
        const AIRE: f32 = 36.0;
        let (x, y) = (ve.2 - medidas.0 - AIRE, ve.3 - medidas.1 - AIRE);
        Self { pagina, x: x.max(ve.0), y: y.max(ve.1), escala: 1.0 }.dentro(hoja, medidas)
    }

    /// Adentro de la hoja y de un tamaño que se pueda leer. Es lo mismo que hace el que firma: lo que
    /// se ve es lo que queda.
    pub fn dentro(self, hoja: (f32, f32), medidas: (f32, f32)) -> Self {
        let caben = (hoja.0 / medidas.0).min(hoja.1 / medidas.1);
        let escala = self.escala.clamp(ESCALAS.0, ESCALAS.1).min(caben);
        let (ancho, alto) = (medidas.0 * escala, medidas.1 * escala);
        let x = self.x.min(hoja.0 - ancho).max(0.0);
        let y = self.y.min(hoja.1 - alto).max(0.0);
        Self { x, y, escala, ..self }
    }
}

/// Con qué se firma.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Medio {
    #[default]
    Tarjeta,
    /// Con el teléfono, por medio del Agente GAUDI.
    Telefono,
}

impl Medio {
    pub fn otro(self) -> Self {
        match self {
            Self::Tarjeta => Self::Telefono,
            Self::Telefono => Self::Tarjeta,
        }
    }

    pub fn nombre(self) -> &'static str {
        match self {
            Self::Tarjeta => "tarjeta",
            Self::Telefono => "telefono",
        }
    }
}

impl FromStr for Medio {
    type Err = ();
    fn from_str(s: &str) -> Result<Self, ()> {
        [Self::Tarjeta, Self::Telefono].into_iter().find(|m| m.nombre() == s).ok_or(())
    }
}

/// Lo que Pidi le pide al complemento. Si la entrada se cierra, el complemento termina.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Orden {
    /// Volver a buscar la tarjeta, o a preparar lo del teléfono.
    Leer,
    /// Firmar con otra cosa.
    Con(Medio),
    /// Dibujar el aviso con ese diseño, contando desde cero en el orden de `Noticia::Disenos`.
    Diseno(usize),
    /// Mostrar la ventana para cargar la firma manuscrita, o cambiarla.
    MiFirma,
    /// Firmar con el aviso ahí.
    Firmar(Sitio),
    /// Mostrar su ventana mientras se espera el teléfono: corregir los datos, enviarla otra vez.
    Opciones,
    /// Dejar de esperar. El aviso sigue donde estaba.
    Desistir,
}

/// El aviso ya dibujado sobre blanco, en BGRA. El cuarto byte es cuánto tapa lo que tiene debajo.
#[derive(Clone, Debug, PartialEq)]
pub struct Dibujo {
    pub ancho: usize,
    pub alto: usize,
    pub pixeles: Vec<u8>,
}

impl Dibujo {
    /// Con otro tamaño: cada píxel es el promedio de lo que tapa. Achicarlo así deja las letras finas
    /// legibles.
    pub fn a_medida(&self, ancho: usize, alto: usize) -> Self {
        let tramo = |i: usize, de: usize, a: usize| {
            let desde = (i * de / a).min(de - 1);
            desde..((i + 1) * de).div_ceil(a).clamp(desde + 1, de)
        };
        // Primero a lo ancho y después a lo alto: son muchas menos sumas.
        let mut filas = Vec::with_capacity(ancho * self.alto * 4);
        for fila in self.pixeles.chunks_exact(self.ancho * 4) {
            for x in 0..ancho {
                let t = tramo(x, self.ancho, ancho);
                let n = t.len() as u32;
                let suma = fila[t.start * 4..t.end * 4].as_chunks::<4>().0.iter().fold(
                    [0u32; 4],
                    |mut s, p| {
                        (0..4).for_each(|i| s[i] += u32::from(p[i]));
                        s
                    },
                );
                filas.extend(suma.map(|s| ((s + n / 2) / n) as u8));
            }
        }
        let paso = ancho * 4;
        let mut pixeles = Vec::with_capacity(paso * alto);
        for y in 0..alto {
            let t = tramo(y, self.alto, alto);
            let n = t.len() as u32;
            pixeles.extend((0..paso).map(|x| {
                let suma: u32 = t.clone().map(|f| u32::from(filas[f * paso + x])).sum();
                ((suma + n / 2) / n) as u8
            }));
        }
        Self { ancho, alto, pixeles }
    }
}

impl Dibujo {
    pub fn opaco(&self) -> bool {
        self.pixeles.as_chunks::<4>().0.iter().all(|p| p[3] == 255)
    }

    /// Lo pone encima de `abajo`, que mide lo mismo.
    pub fn sobre(&self, abajo: &mut [u8]) {
        let (abajo, _) = abajo.as_chunks_mut::<4>();
        for (b, d) in abajo.iter_mut().zip(self.pixeles.as_chunks::<4>().0) {
            // Lo que puso el blanco se cambia por lo que hay.
            let pasa = 255 - u32::from(d[3]);
            for i in 0..3 {
                let v = u32::from(d[i]) + (u32::from(b[i]) * pasa + 127) / 255;
                b[i] = v.saturating_sub(pasa).min(255) as u8;
            }
        }
    }
}

impl Dibujo {
    /// Los píxeles vienen después del renglón que dice cuánto mide.
    fn leer(r: &mut impl Read, ancho: &str, alto: &str) -> io::Result<Self> {
        let (ancho, alto): (usize, usize) = (valor(ancho)?, valor(alto)?);
        let total = ancho.checked_mul(alto).filter(|t| (1..=PIXELES_MAXIMOS).contains(t));
        let mut pixeles = vec![0; total.ok_or_else(mal)? * 4];
        r.read_exact(&mut pixeles)?;
        Ok(Self { ancho, alto, pixeles })
    }
}

/// Lo que el complemento cuenta.
#[derive(Clone, Debug, PartialEq)]
pub enum Noticia {
    /// Con qué va a firmar. Es lo primero que dice, y lo repite si cambia.
    Medio(Medio),
    /// Cómo se llaman los diseños que hay.
    Disenos(Vec<String>),
    /// Si ya cargó su firma manuscrita. Hasta entonces, `MI_FIRMA` no se puede elegir.
    MiFirma(bool),
    /// Ya sabe quién firma. El aviso mide eso en puntos, y está hecho con ese diseño.
    Aviso { diseno: usize, medidas: (f32, f32), dibujo: Dibujo },
    /// Cómo se vería con ese diseño, en chico. Van llegando después del aviso.
    Muestra { diseno: usize, dibujo: Dibujo },
    /// No se puede seguir. `insistir` si vale la pena probar otra vez.
    Problema { texto: String, insistir: bool },
    /// La persona cerró la ventana del complemento sin firmar.
    Desistio,
    /// La copia firmada ya está guardada.
    Firmado(PathBuf),
}

fn mal() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

/// Un texto cabe en un campo si no trae lo que separa los campos.
fn campo(s: &str) -> String {
    s.replace(['\t', '\r', '\n'], " ")
}

/// Un renglón, separado en campos. `None` si ya no va a llegar nada.
fn renglon(r: &mut impl BufRead) -> io::Result<Option<Vec<String>>> {
    let mut s = String::new();
    // Lo más largo es una ruta.
    if r.take(256 * 1024).read_line(&mut s)? == 0 {
        return Ok(None);
    }
    let s = s.strip_suffix('\n').ok_or_else(mal)?;
    Ok(Some(s.split('\t').map(String::from).collect()))
}

/// Un campo que no es texto.
fn valor<T: FromStr>(s: &str) -> io::Result<T> {
    s.parse().map_err(|_| mal())
}

/// Un número que sirve para medir.
fn medida(s: &str) -> io::Result<f32> {
    valor(s).and_then(|n: f32| if n.is_finite() { Ok(n) } else { Err(mal()) })
}

/// El número de un diseño.
fn diseno(s: &str) -> io::Result<usize> {
    valor(s).and_then(|n| if n < DISENOS_MAXIMOS { Ok(n) } else { Err(mal()) })
}

/// Lo primero que Pidi manda: la contraseña con que se abrió el documento, o vacía si no hizo falta.
pub fn entregar_clave(w: &mut impl Write, clave: &str) -> io::Result<()> {
    let hex: String = clave.bytes().map(|b| format!("{b:02x}")).collect();
    writeln!(w, "clave\t{hex}")?;
    w.flush()
}

pub fn recibir_clave(r: &mut impl BufRead) -> io::Result<String> {
    let campos = renglon(r)?.ok_or_else(mal)?;
    let [orden, hex] = &campos[..] else { return Err(mal()) };
    if orden != "clave" || !hex.is_ascii() {
        return Err(mal());
    }
    let byte = |i: usize| hex.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok());
    let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(byte).collect();
    String::from_utf8(bytes.ok_or_else(mal)?).map_err(|_| mal())
}

impl Orden {
    pub fn escribir(&self, w: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Leer => writeln!(w, "leer")?,
            Self::Con(m) => writeln!(w, "con\t{}", m.nombre())?,
            Self::Diseno(n) => writeln!(w, "diseno\t{n}")?,
            Self::MiFirma => writeln!(w, "mifirma")?,
            Self::Opciones => writeln!(w, "opciones")?,
            Self::Desistir => writeln!(w, "desistir")?,
            Self::Firmar(s) => writeln!(w, "firmar\t{}\t{}\t{}\t{}", s.pagina, s.x, s.y, s.escala)?,
        }
        w.flush()
    }

    pub fn leer(r: &mut impl BufRead) -> io::Result<Option<Self>> {
        let Some(campos) = renglon(r)? else { return Ok(None) };
        let campos: Vec<&str> = campos.iter().map(String::as_str).collect();
        Ok(Some(match campos[..] {
            ["leer"] => Self::Leer,
            ["con", medio] => Self::Con(valor(medio)?),
            ["diseno", n] => Self::Diseno(diseno(n)?),
            ["mifirma"] => Self::MiFirma,
            ["opciones"] => Self::Opciones,
            ["desistir"] => Self::Desistir,
            ["firmar", pagina, x, y, escala] => Self::Firmar(Sitio {
                pagina: valor(pagina)?,
                x: medida(x)?,
                y: medida(y)?,
                escala: medida(escala)?,
            }),
            _ => return Err(mal()),
        }))
    }
}

impl Noticia {
    pub fn escribir(&self, w: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Medio(m) => writeln!(w, "medio\t{}", m.nombre())?,
            Self::Disenos(nombres) => {
                let nombres: Vec<String> = nombres.iter().map(|n| campo(n)).collect();
                writeln!(w, "disenos\t{}", nombres.join("\t"))?
            }
            Self::MiFirma(hay) => writeln!(w, "mifirma\t{hay}")?,
            Self::Aviso { diseno, medidas: (a, b), dibujo: d } => {
                writeln!(w, "aviso\t{diseno}\t{a}\t{b}\t{}\t{}", d.ancho, d.alto)?;
                w.write_all(&d.pixeles)?;
            }
            Self::Muestra { diseno, dibujo: d } => {
                writeln!(w, "muestra\t{diseno}\t{}\t{}", d.ancho, d.alto)?;
                w.write_all(&d.pixeles)?;
            }
            Self::Problema { texto, insistir } => {
                writeln!(w, "problema\t{insistir}\t{}", campo(texto))?
            }
            Self::Desistio => writeln!(w, "desistio")?,
            Self::Firmado(ruta) => writeln!(w, "firmado\t{}", campo(&ruta.to_string_lossy()))?,
        }
        w.flush()
    }

    pub fn leer(r: &mut impl BufRead) -> io::Result<Option<Self>> {
        let Some(campos) = renglon(r)? else { return Ok(None) };
        let campos: Vec<&str> = campos.iter().map(String::as_str).collect();
        Ok(Some(match campos[..] {
            ["medio", medio] => Self::Medio(valor(medio)?),
            ["disenos", ref nombres @ ..] if nombres.len() <= DISENOS_MAXIMOS => {
                Self::Disenos(nombres.iter().map(|n| n.to_string()).collect())
            }
            ["mifirma", hay] => Self::MiFirma(valor(hay)?),
            ["aviso", n, a, b, ancho, alto] => {
                let (diseno, medidas) = (diseno(n)?, (medida(a)?, medida(b)?));
                let dibujo = Dibujo::leer(r, ancho, alto)?;
                if medidas.0 <= 0.0 || medidas.1 <= 0.0 {
                    return Err(mal());
                }
                Self::Aviso { diseno, medidas, dibujo }
            }
            ["muestra", n, ancho, alto] => {
                Self::Muestra { diseno: diseno(n)?, dibujo: Dibujo::leer(r, ancho, alto)? }
            }
            ["problema", insistir, texto] => {
                Self::Problema { texto: texto.into(), insistir: valor(insistir)? }
            }
            ["desistio"] => Self::Desistio,
            ["firmado", ruta] => Self::Firmado(ruta.into()),
            _ => return Err(mal()),
        }))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn se_entienden() {
        let ordenes = [
            Orden::Leer,
            Orden::Con(Medio::Telefono),
            Orden::Con(Medio::Tarjeta),
            Orden::Diseno(MI_FIRMA),
            Orden::MiFirma,
            Orden::Opciones,
            Orden::Desistir,
            Orden::Firmar(Sitio { pagina: 7, x: 0.1, y: 612.75, escala: 1.333_333_4 }),
        ];
        let mut b = vec![];
        ordenes.iter().for_each(|o| o.escribir(&mut b).unwrap());
        let mut r = &b[..];
        for o in ordenes {
            assert_eq!(Orden::leer(&mut r).unwrap(), Some(o));
        }
        assert_eq!(Orden::leer(&mut r).unwrap(), None);

        // El dibujo puede traer cualquier byte, también los que separan renglones.
        let pixeles: Vec<u8> = (0..3 * 2 * 4).map(|i| [b'\n', b'\t', 0, 0xFF][i % 4]).collect();
        let noticias = [
            Noticia::Medio(Medio::default()),
            Noticia::Medio(Medio::default().otro()),
            Noticia::Disenos(vec!["Roseta".into(), "Línea".into()]),
            Noticia::MiFirma(true),
            Noticia::Aviso {
                diseno: 1,
                medidas: (266.0, 96.0),
                dibujo: Dibujo { ancho: 3, alto: 2, pixeles: pixeles.clone() },
            },
            Noticia::Muestra { diseno: 0, dibujo: Dibujo { ancho: 2, alto: 3, pixeles } },
            Noticia::Problema { texto: "Sin tarjeta: ñandú".into(), insistir: true },
            Noticia::Desistio,
            Noticia::Firmado(r"C:\Año 2026\contrato «uno»-firmado.pdf".into()),
        ];
        let mut b = vec![];
        noticias.iter().for_each(|n| n.escribir(&mut b).unwrap());
        let mut r = &b[..];
        for n in noticias {
            assert_eq!(Noticia::leer(&mut r).unwrap(), Some(n));
        }
        assert_eq!(Noticia::leer(&mut r).unwrap(), None);
    }

    #[test]
    fn la_contrasena_va_primero() {
        for clave in ["", "pidi", "ñandú 東京\n\t con de todo"] {
            let mut b = vec![];
            entregar_clave(&mut b, clave).unwrap();
            Orden::Leer.escribir(&mut b).unwrap();
            let mut r = &b[..];
            assert_eq!(recibir_clave(&mut r).unwrap(), clave);
            assert_eq!(Orden::leer(&mut r).unwrap(), Some(Orden::Leer));
        }
        for s in [
            "",
            "leer\n",
            "clave\n",
            "clave\t6\n",
            "clave\tzz\n",
            "clave\tñ\n",
            "clave\tff\n",
            "clave\t70",
        ] {
            assert!(recibir_clave(&mut s.as_bytes()).is_err(), "{s:?}");
        }
    }

    #[test]
    fn el_aviso_no_se_sale_de_la_hoja() {
        let (hoja, medidas) = ((600.0, 800.0), (266.0, 96.0));
        let s = |x, y, escala| Sitio { pagina: 2, x, y, escala };
        // Abajo a la derecha de lo que se ve, aunque se vea solo un pedazo.
        let entera = Sitio::inicial(2, hoja, medidas, (0.0, 0.0, 600.0, 800.0));
        assert_eq!(entera, s(298.0, 668.0, 1.0));
        let pedazo = Sitio::inicial(2, hoja, medidas, (0.0, 100.0, 200.0, 160.0));
        assert_eq!(pedazo, s(0.0, 100.0, 1.0));
        assert_eq!(s(-5.0, 900.0, 1.0).dentro(hoja, medidas), s(0.0, 704.0, 1.0));
        assert_eq!(s(0.0, 0.0, 9.0).dentro(hoja, medidas), s(0.0, 0.0, 2.0));
        assert_eq!(s(0.0, 0.0, 0.1).dentro(hoja, medidas), s(0.0, 0.0, 0.6));
        // En una hoja más chica que el aviso, entra justo.
        assert_eq!(s(9.0, 9.0, 1.0).dentro((133.0, 90.0), medidas), s(0.0, 9.0, 0.5));
    }

    #[test]
    fn lo_transparente_deja_ver_la_pagina() {
        // Tinta azul que tapa todo, la mitad y nada, dibujada sobre blanco.
        let pixeles = vec![200, 0, 0, 255, 227, 127, 127, 128, 255, 255, 255, 0];
        let d = Dibujo { ancho: 3, alto: 1, pixeles };
        assert!(!d.opaco());
        for (pagina, medio) in [(255, [227, 127, 127]), (0, [100, 0, 0])] {
            let mut abajo = vec![pagina; 12];
            d.sobre(&mut abajo);
            assert_eq!(abajo[..3], [200, 0, 0]);
            assert_eq!(abajo[4..7], medio);
            assert_eq!(abajo[8..11], [pagina; 3]);
        }
    }

    #[test]
    fn cambia_de_tamano() {
        let gris = |v: &[u8]| v.iter().flat_map(|&g| [g, g, g, 255]).collect::<Vec<u8>>();
        let d = Dibujo { ancho: 4, alto: 2, pixeles: gris(&[0, 100, 200, 200, 100, 200, 0, 0]) };
        assert_eq!(d.a_medida(4, 2), d);
        assert_eq!(d.a_medida(2, 1).pixeles, gris(&[100, 100]));
        assert_eq!(d.a_medida(8, 2).pixeles[..16], gris(&[0, 0, 100, 100]));
        // Con cualquier proporción cubre todo.
        for (w, h) in [(1, 1), (3, 5), (7, 1), (5, 3)] {
            assert_eq!(d.a_medida(w, h).pixeles.len(), w * h * 4);
        }
    }

    #[test]
    fn lo_que_no_se_entiende_es_un_error() {
        for s in [
            "",
            "otra\n",
            "con\tfax\n",
            "diseno\t13\n",
            "diseno\t-1\n",
            "firmar\t1\n",
            "firmar\t1\tNaN\t0\t1\n",
            "firmar\t-1\t0\t0\t1\n",
            "leer",
        ] {
            let r = Orden::leer(&mut s.as_bytes());
            assert!(if s.is_empty() { matches!(r, Ok(None)) } else { r.is_err() }, "{s:?}");
        }
        for s in [
            "aviso\t0\t1\t1\t99999999\t99999999\n",
            "aviso\t0\t1\t1\t0\t5\n",
            "aviso\t0\t0\t1\t1\t1\n    ",
            "aviso\t0\t1\t1\t2\t2\ncorto",
            "aviso\t13\t1\t1\t1\t1\n    ",
            "muestra\t0\t2\t2\ncorto",
            "disenos\t1\t2\t3\t4\t5\t6\t7\t8\t9\t10\t11\t12\t13\t14\n",
            "firmado\n",
        ] {
            assert!(Noticia::leer(&mut s.as_bytes()).is_err(), "{s:?}");
        }
        // Un mensaje con saltos sigue siendo un solo renglón.
        let mut b = vec![];
        let texto = "uno\ndos\ttres".into();
        Noticia::Problema { texto, insistir: false }.escribir(&mut b).unwrap();
        let texto = "uno dos tres".into();
        let r = Noticia::leer(&mut &b[..]).unwrap();
        assert_eq!(r, Some(Noticia::Problema { texto, insistir: false }));
    }

    #[test]
    fn reconoce_otra_edicion() {
        let ruta = std::env::temp_dir().join(format!("pidi-edicion-{}", std::process::id()));
        std::fs::write(&ruta, b"uno").unwrap();
        let f = File::options().write(true).open(&ruta).unwrap();
        let antes = Edicion::del_archivo(&f).unwrap();
        assert_eq!((antes.largo(), antes.to_string().parse()), (3, Ok(antes)));
        assert!("3".parse::<Edicion>().is_err());
        f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5)).unwrap();
        assert_ne!(Edicion::del_archivo(&f).unwrap(), antes);
        std::fs::remove_file(ruta).unwrap();
    }
}
