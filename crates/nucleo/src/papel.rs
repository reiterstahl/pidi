//! Lo que va al papel, ya sin PDFium. El motor encerrado dibuja cada hoja en un metarchivo de Windows
//! (EMF), y la ventana la repite en la impresora.
//!
//! Un metarchivo es un programa: si lo reprodujera Windows, un documento que engañó al motor podría
//! seguir con la ventana. Por eso se lee acá, con lo poco que usa PDFium y nada más. Lo que no se
//! conoce se rechaza, y esa hoja viaja como una imagen.

use crate::motor::Mapa;
use std::rc::Rc;

/// Lo que puede pesar una hoja: con esto entra una A4 a 600 puntos por pulgada, y una A3 también.
pub(crate) const PIXELES_DE_HOJA: usize = 400 << 20;
pub(crate) const PESO_DE_HOJA: usize = 512 << 20;
/// Los recortes y colores que un documento puede tener guardados a la vez.
const GUARDADOS: usize = 4096;
const OBJETOS: usize = 1 << 16;
/// GDI no admite números más grandes.
const LEJOS: i64 = (1 << 27) - 1;

/// Una hoja dibujada, que se agranda hasta ocupar su lugar en el papel.
pub struct Dibujo {
    pub(crate) ancho: i32,
    pub(crate) alto: i32,
    pub(crate) como: Como,
}

pub(crate) enum Como {
    /// Un metarchivo ya revisado.
    Trazos(Vec<u8>),
    Puntos(Vec<u8>),
}

pub type Punto = (i32, i32);

/// Esquina, ancho y alto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marco {
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

#[derive(Debug, PartialEq)]
pub struct Pluma {
    /// Las puntas y las esquinas, como las nombra Windows.
    pub estilo: u32,
    pub ancho: u32,
    pub color: u32,
    /// Largos de raya y de espacio, si es cortada.
    pub rayas: Vec<u32>,
    /// Hasta dónde se estira una esquina en punta.
    pub punta: f32,
}

/// Una imagen con las filas como las guarda Windows.
#[derive(Debug, PartialEq)]
pub struct Imagen<'a> {
    pub ancho: i32,
    /// Negativo si va de arriba hacia abajo.
    pub alto: i32,
    pub bits: u16,
    pub paleta: Vec<u32>,
    pub datos: &'a [u8],
}

/// Una cosa por dibujar, con las medidas del papel. Cada una trae todo lo que necesita: lo único que
/// queda de una para la otra es el camino empezado y el recorte.
#[derive(Debug, PartialEq)]
pub enum Trazo<'a> {
    Guardar,
    Reponer,
    Empezar,
    Ir(Punto),
    Linea(Punto),
    Curva([Punto; 3]),
    Cerrar,
    Terminar,
    Rellenar {
        color: u32,
        alterno: bool,
    },
    Trazar(&'a Pluma),
    RellenarYTrazar {
        color: u32,
        alterno: bool,
        pluma: &'a Pluma,
    },
    /// El camino pasa a ser el borde de lo que se hubiera trazado.
    Ensanchar(&'a Pluma),
    Recortar {
        alterno: bool,
    },
    RecortarMarco(Marco),
    Segmento(Punto, Punto, &'a Pluma),
    Pintar(Marco, u32),
    Imagen {
        que: Imagen<'a>,
        desde: Marco,
        en: Marco,
        suave: bool,
    },
    /// Donde la imagen es negra va el color, y donde es blanca no se toca.
    Molde {
        que: Imagen<'a>,
        desde: Marco,
        en: Marco,
        color: u32,
    },
}

/// Por qué no se aceptó: el tipo de registro, o cero si está mal formado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rechazo(pub u32);

impl Dibujo {
    /// Recorre la hoja como si ocupara ese lugar del papel. `false` si algo no se entendió.
    pub fn recorrer(&self, lugar: Marco, hacer: &mut dyn FnMut(Trazo)) -> bool {
        match &self.como {
            Como::Trazos(b) => leer(b, (self.ancho, self.alto), lugar, hacer).is_ok(),
            Como::Puntos(datos) => {
                let (ancho, alto) = (self.ancho, self.alto);
                let que = Imagen { ancho, alto: -alto, bits: 32, paleta: vec![], datos };
                let desde = Marco { x: 0, y: 0, ancho, alto };
                hacer(Trazo::Imagen { que, desde, en: lugar, suave: true });
                true
            }
        }
    }

    /// Si es una imagen de la hoja entera, y no sus trazos.
    pub fn es_imagen(&self) -> bool {
        matches!(self.como, Como::Puntos(_))
    }

    pub(crate) fn de_puntos(m: Mapa) -> Self {
        let (ancho, alto) = (m.ancho as i32, m.alto as i32);
        Self { ancho, alto, como: Como::Puntos(m.pixeles) }
    }

    /// Lo revisa entero antes de que se empiece a imprimir.
    pub(crate) fn de_trazos(ancho: i32, alto: i32, b: Vec<u8>) -> Result<Self, Rechazo> {
        let lugar = Marco { x: 0, y: 0, ancho, alto };
        leer(&b, (ancho, alto), lugar, &mut |_| {})?;
        Ok(Self { ancho, alto, como: Como::Trazos(b) })
    }
}

/// El tamaño más grande, con las mismas proporciones, en el que la hoja no pasa de ese peso.
pub(crate) fn reducir((ancho, alto): (i32, i32), maximo: usize) -> (i32, i32) {
    let peso = |k: i32| (ancho / k).max(1) as usize * (alto / k).max(1) as usize * 4;
    let k = (1..).find(|k| peso(*k) <= maximo).unwrap();
    ((ancho / k).max(1), (alto / k).max(1))
}

/// Los números de un registro, desde su principio.
#[derive(Clone, Copy)]
struct Registro<'a>(&'a [u8]);

impl<'a> Registro<'a> {
    fn n(self, en: usize) -> Option<u32> {
        Some(u32::from_le_bytes(*self.0.get(en..)?.first_chunk()?))
    }
    fn i(self, en: usize) -> Option<i32> {
        self.n(en).map(|n| n as i32)
    }
    fn trozo(self, en: usize) -> Option<&'a [u8]> {
        let (desde, largo) = (self.n(en)? as usize, self.n(en + 4)? as usize);
        self.0.get(desde..desde.checked_add(largo)?)
    }
    /// Los puntos que siguen, de 16 o de 32 bits.
    fn puntos(self, en: usize, cortos: bool) -> Option<impl Iterator<Item = Punto> + 'a> {
        let (cuantos, lado) = (self.n(en)? as usize, if cortos { 2 } else { 4 });
        let b = self.0.get(en + 4..)?.get(..cuantos.checked_mul(2 * lado)?)?;
        Some(b.chunks_exact(2 * lado).map(move |p| punto(p, cortos)))
    }
}

fn punto(b: &[u8], corto: bool) -> Punto {
    let corta = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as i32;
    let larga = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    if corto { (corta(0), corta(2)) } else { (larga(0), larga(4)) }
}

#[derive(Clone)]
enum Objeto {
    /// Con `None`, no pinta.
    Pluma(Option<Rc<Pluma>>),
    Pincel(Option<u32>),
}

#[derive(Clone)]
struct Estado {
    pluma: Option<Rc<Pluma>>,
    pincel: Option<u32>,
    alterno: bool,
    suave: bool,
    punta: f32,
    mundo: Cambio,
    /// Lo que sigue lo escribió GDI+, que PDFium usa para las líneas cortadas y las transparencias.
    de_gdiplus: bool,
}

const IGUAL: Cambio = [(1.0, 0.0); 2];

/// Una escala y un corrimiento, para x y para y.
type Cambio = [(f64, f64); 2];

/// Del tamaño en que se dibujó al que ocupa en el papel.
#[derive(Clone, Copy)]
struct Escala {
    de: (i64, i64),
    a: Marco,
    /// Lo que además cambió el metarchivo.
    cambio: Option<Cambio>,
}

impl Escala {
    fn largo(self, v: i64, (de, a): (i64, i32)) -> i64 {
        // Al más cercano, también con los negativos.
        let (v, de, a) = (v as i128, de as i128, a as i128);
        (2 * v * a + de).div_euclid(2 * de).clamp(-LEJOS as i128, LEJOS as i128) as i64
    }
    fn punto(self, (x, y): Punto) -> Punto {
        let (x, y) = match self.cambio {
            Some([(kx, dx), (ky, dy)]) => {
                // Con decimales: lo que viene agrandado no tiene que perderlos por el camino.
                let (kx, ky) = (kx * self.a.ancho as f64, ky * self.a.alto as f64);
                let (dx, dy) = (dx * self.a.ancho as f64, dy * self.a.alto as f64);
                let x = self.a.x as f64 + (x as f64 * kx + dx) / self.de.0 as f64;
                let y = self.a.y as f64 + (y as f64 * ky + dy) / self.de.1 as f64;
                let cerca = |v: f64| v.round().clamp(-LEJOS as f64, LEJOS as f64) as i32;
                return (cerca(x), cerca(y));
            }
            None => (x, y),
        };
        let x = self.a.x as i64 + self.largo(x as i64, (self.de.0, self.a.ancho));
        let y = self.a.y as i64 + self.largo(y as i64, (self.de.1, self.a.alto));
        (x.clamp(-LEJOS, LEJOS) as i32, y.clamp(-LEJOS, LEJOS) as i32)
    }
    fn marco(self, a: Punto, b: Punto) -> Marco {
        let (a, b) = (self.punto(a), self.punto(b));
        Marco { x: a.0, y: a.1, ancho: b.0 - a.0, alto: b.1 - a.1 }
    }
    fn grosor(self, v: u32) -> u32 {
        let v = self.cambio.map_or(v as i64, |[(k, _), _]| (v as f64 * k).round() as i64);
        self.largo(v, (self.de.0, self.a.ancho)).clamp(1, LEJOS) as u32
    }
}

const COLOR: u32 = 0xFF_FFFF;
const COPIAR: u32 = 0x00CC_0020;
const PINTAR: u32 = 0x00F0_0021;
/// Lo que usa PDFium para una imagen de un solo color.
const MOLDE: u32 = 0x00B8_074A;

/// Lee un metarchivo de principio a fin.
fn leer(b: &[u8], de: (i32, i32), a: Marco, hacer: &mut dyn FnMut(Trazo)) -> Result<(), Rechazo> {
    if de.0 < 1 || de.1 < 1 {
        return Err(Rechazo(0));
    }
    let mut l = Lectura {
        escala: Escala { de: (de.0 as i64, de.1 as i64), a, cambio: None },
        base: None,
        objetos: vec![],
        ahora: Estado {
            pluma: Some(Rc::new(fina(0))),
            pincel: Some(COLOR),
            alterno: true,
            suave: false,
            punta: 10.0,
            mundo: IGUAL,
            de_gdiplus: false,
        },
        guardados: vec![],
        lugar: (0, 0),
        en_camino: false,
    };
    let mut resto = b;
    let mut primero = true;
    loop {
        let r = Registro(resto);
        let (tipo, largo) = r.n(0).zip(r.n(4)).ok_or(Rechazo(0))?;
        let largo = largo as usize;
        if largo < 8 || !largo.is_multiple_of(4) || largo > resto.len() || (tipo == 1) != primero {
            return Err(Rechazo(0));
        }
        primero = false;
        const FIN: u32 = 14;
        if tipo == FIN {
            return Ok(());
        }
        l.registro(tipo, Registro(&resto[..largo]), hacer).ok_or(Rechazo(tipo))?;
        resto = &resto[largo..];
    }
}

/// La que trae puesta Windows, y las que miden un punto.
fn fina(color: u32) -> Pluma {
    Pluma { estilo: 0, ancho: 1, color, rayas: vec![], punta: 10.0 }
}

struct Lectura {
    escala: Escala,
    /// Con qué escala se empezó: solo sirve para que todo entre en la pantalla, y se descuenta.
    base: Option<Cambio>,
    objetos: Vec<Option<Objeto>>,
    ahora: Estado,
    guardados: Vec<Estado>,
    lugar: Punto,
    en_camino: bool,
}

impl Lectura {
    fn guardar(&mut self, r: Registro, o: Objeto) -> Option<()> {
        let n = r.n(8)? as usize;
        // El cero es el metarchivo mismo.
        if n == 0 || n >= OBJETOS {
            return None;
        }
        if n >= self.objetos.len() {
            self.objetos.resize(n + 1, None);
        }
        self.objetos[n] = Some(o);
        Some(())
    }

    /// Los que Windows ya tiene hechos.
    fn de_siempre(n: u32) -> Option<Objeto> {
        Some(match n {
            0 => Objeto::Pincel(Some(0xFF_FFFF)),
            1 => Objeto::Pincel(Some(0xC0_C0C0)),
            2 => Objeto::Pincel(Some(0x80_8080)),
            3 => Objeto::Pincel(Some(0x40_4040)),
            4 => Objeto::Pincel(Some(0)),
            5 => Objeto::Pincel(None),
            6 => Objeto::Pluma(Some(Rc::new(fina(0xFF_FFFF)))),
            7 => Objeto::Pluma(Some(Rc::new(fina(0)))),
            8 => Objeto::Pluma(None),
            _ => return None,
        })
    }

    /// Después de cambiar la escala.
    fn acomodar(&mut self) {
        let base = self.base.unwrap_or(IGUAL);
        let sin = |((k, d), (bk, bd)): ((f64, f64), (f64, f64))| (k / bk, (d - bd) / bk);
        let c = [sin((self.ahora.mundo[0], base[0])), sin((self.ahora.mundo[1], base[1]))];
        let nada = |(k, d): (f64, f64)| (k - 1.0).abs() < 1e-6 && d.abs() < 1e-3;
        self.escala.cambio = if c.into_iter().all(nada) { None } else { Some(c) };
    }

    /// Las que usa GDI+ para tener más precisión. Girada no viene ninguna.
    fn mundo(&mut self, r: Registro, modo: u32) -> Option<()> {
        let v = |i: usize| r.n(8 + 4 * i).map(|n| f32::from_bits(n) as f64);
        let (a, b, c, d, x, y) = (v(0)?, v(1)?, v(2)?, v(3)?, v(4)?, v(5)?);
        let posible = |k: f64| (1e-6..1e6).contains(&k);
        let cerca = |d: f64| d.abs() < 1e9;
        let nueva = [(a, x), (d, y)];
        // Primero una y después la otra.
        let juntas = |p: Cambio, q: Cambio| {
            let una = |(k, d): (f64, f64), (l, e): (f64, f64)| (k * l, d * l + e);
            [una(p[0], q[0]), una(p[1], q[1])]
        };
        let ahora = self.ahora.mundo;
        let m = match modo {
            1 => IGUAL,
            _ if b != 0.0 || c != 0.0 => return None,
            2 => juntas(nueva, ahora),
            3 => juntas(ahora, nueva),
            4 => nueva,
            _ => return None,
        };
        if !m.into_iter().all(|(k, d)| posible(k) && cerca(d)) {
            return None;
        }
        self.ahora.mundo = m;
        self.base.get_or_insert(m);
        self.acomodar();
        Some(())
    }

    fn linea(&mut self, p: Punto, hacer: &mut dyn FnMut(Trazo)) {
        if self.en_camino {
            hacer(Trazo::Linea(self.escala.punto(p)));
        } else if let Some(pluma) = &self.ahora.pluma {
            let (a, b) = (self.escala.punto(self.lugar), self.escala.punto(p));
            hacer(Trazo::Segmento(a, b, pluma));
        }
        self.lugar = p;
    }

    /// `None` si no es algo que Pidi repita.
    fn registro(&mut self, tipo: u32, r: Registro, hacer: &mut dyn FnMut(Trazo)) -> Option<()> {
        let e = self.escala;
        match tipo {
            // La cabecera; los comentarios; y cosas del texto y de las paletas, que acá no hay.
            1 | 13 | 16 | 18 | 22 | 24 | 25 | 70 | 98 => {}
            35 => self.mundo(r, 4)?,
            36 => self.mundo(r, r.n(32)?)?,
            // Las unidades: solo las de siempre.
            17 => (r.n(8)? == 1).then_some(())?,
            20 => (r.n(8)? == 13).then_some(())?,
            19 => self.ahora.alterno = r.n(8)? != 2,
            21 => self.ahora.suave = r.n(8)? == 4,
            58 => {
                // Windows lo escribe con decimales, aunque su documentación diga que es entero.
                let n = r.n(8)?;
                let v = if f32::from_bits(n) >= 1.0 { f32::from_bits(n) } else { n as f32 };
                self.ahora.punta = if v.is_finite() { v.clamp(1.0, 1e6) } else { 10.0 };
            }
            33 => {
                if self.guardados.len() >= GUARDADOS || self.en_camino {
                    return None;
                }
                self.guardados.push(self.ahora.clone());
                hacer(Trazo::Guardar);
            }
            34 => {
                let cuantos = r.i(8)?.checked_neg().filter(|n| *n > 0)?;
                for _ in 0..cuantos {
                    // Más de los que guardó: eso ya sería lo de la ventana.
                    self.ahora = self.guardados.pop()?;
                    hacer(Trazo::Reponer);
                }
                self.acomodar();
                self.en_camino = false;
            }
            38 => {
                let (estilo, ancho, color) = (r.n(12)?, r.i(16)?, r.n(24)? & COLOR);
                self.guardar(
                    r,
                    Objeto::Pluma(match (estilo & 0xF, ancho) {
                        (5, _) => None,
                        (0 | 6, ..=1) => Some(Rc::new(fina(color))),
                        (0 | 6, _) => Some(Rc::new(Pluma {
                            estilo: GEOMETRICA,
                            ancho: e.grosor(ancho as u32),
                            ..fina(color)
                        })),
                        _ => return None,
                    }),
                )?;
            }
            95 => {
                let (estilo, ancho, relleno) = (r.n(28)?, r.n(32)?, r.n(36)?);
                let (color, cuantas) = (r.n(40)? & COLOR, r.n(48)? as usize);
                let (trazo, puntas) = (estilo & 0xF, estilo & 0xF00);
                let (esquinas, clase) = (estilo & 0xF000, estilo & 0xF_0000);
                let conocida = relleno == 0
                    && clase == GEOMETRICA
                    && puntas <= 0x200
                    && esquinas <= 0x2000
                    && cuantas <= 16
                    && (trazo == 7) == (cuantas > 0);
                let o = match trazo {
                    5 => None,
                    0 | 7 if conocida => {
                        let raya = |i| Some(e.grosor(r.n(52 + 4 * i)?));
                        Some(Rc::new(Pluma {
                            estilo: GEOMETRICA | puntas | esquinas,
                            ancho: e.grosor(ancho),
                            color,
                            rayas: (0..cuantas).map(raya).collect::<Option<_>>()?,
                            punta: 10.0,
                        }))
                    }
                    _ => return None,
                };
                self.guardar(r, Objeto::Pluma(o))?;
            }
            39 => {
                let o = match r.n(12)? {
                    0 => Some(r.n(16)? & COLOR),
                    1 => None,
                    _ => return None,
                };
                self.guardar(r, Objeto::Pincel(o))?;
            }
            37 => {
                let n = r.n(8)?;
                let o = match n.checked_sub(1 << 31) {
                    Some(n) => Self::de_siempre(n)?,
                    None => self.objetos.get(n as usize)?.clone()?,
                };
                match o {
                    Objeto::Pluma(p) => self.ahora.pluma = p,
                    Objeto::Pincel(p) => self.ahora.pincel = p,
                }
            }
            40 => {
                let n = r.n(8)?;
                if n < 1 << 31 {
                    *self.objetos.get_mut(n as usize)? = None;
                }
            }
            59 => {
                self.en_camino = true;
                hacer(Trazo::Empezar);
            }
            60 => {
                self.en_camino = false;
                hacer(Trazo::Terminar);
            }
            61 => hacer(Trazo::Cerrar),
            27 => {
                self.lugar = (r.i(8)?, r.i(12)?);
                if self.en_camino {
                    hacer(Trazo::Ir(e.punto(self.lugar)));
                }
            }
            54 => self.linea((r.i(8)?, r.i(12)?), hacer),
            6 | 89 => r.puntos(24, tipo == 89)?.for_each(|p| self.linea(p, hacer)),
            5 | 88 => {
                if !self.en_camino {
                    return None;
                }
                let mut p = r.puntos(24, tipo == 88)?;
                while let Some(a) = p.next() {
                    let (b, c) = (p.next()?, p.next()?);
                    hacer(Trazo::Curva([a, b, c].map(|p| e.punto(p))));
                    self.lugar = c;
                }
            }
            62 => {
                if let Some(color) = self.ahora.pincel {
                    hacer(Trazo::Rellenar { color, alterno: self.ahora.alterno });
                }
            }
            64 => {
                if let Some(p) = self.pluma() {
                    hacer(Trazo::Trazar(&p));
                }
            }
            63 => self.rellenar_y_trazar(hacer)?,
            // GDI+ entrega las rayas de una línea como polígonos.
            8 | 91 if self.ahora.de_gdiplus && !self.en_camino => {
                let cortos = tipo == 91;
                let (cuantos, total) = (r.n(24)? as usize, r.n(28)? as usize);
                let largos = r.0.get(32..)?.get(..cuantos.checked_mul(4)?)?;
                // Los puntos vienen después de los largos.
                let lado = if cortos { 4 } else { 8 };
                let puntos = r.0.get(32 + largos.len()..)?.get(..total.checked_mul(lado)?)?;
                hacer(Trazo::Empezar);
                let mut puntos = puntos.chunks_exact(lado).map(|p| punto(p, cortos));
                for n in largos.as_chunks().0 {
                    let n = u32::from_le_bytes(*n);
                    for i in 0..n {
                        let p = e.punto(puntos.next()?);
                        hacer(if i == 0 { Trazo::Ir(p) } else { Trazo::Linea(p) });
                    }
                    if n > 0 {
                        hacer(Trazo::Cerrar);
                    }
                }
                hacer(Trazo::Terminar);
                self.rellenar_y_trazar(hacer)?;
            }
            66 => hacer(Trazo::Ensanchar(&*self.pluma()?)),
            67 => {
                const Y: u32 = 1;
                (r.n(8)? == Y).then_some(())?;
                hacer(Trazo::Recortar { alterno: self.ahora.alterno });
            }
            30 => {
                let m = e.marco((r.i(8)?, r.i(12)?), (r.i(16)?, r.i(20)?));
                hacer(Trazo::RecortarMarco(m));
            }
            75 => {
                // Así empieza GDI+ cada cosa: quita el recorte, que ya tuvo en cuenta, y sigue con las
                // medidas de la pantalla. El recorte se deja: no puede hacer daño. Uno con forma no
                // tendría precisión.
                const SOLO: u32 = 5;
                let quitar = r.n(8)? == 0 && r.n(12)? == SOLO && !self.guardados.is_empty();
                quitar.then_some(())?;
                (self.ahora.de_gdiplus, self.ahora.mundo) = (true, IGUAL);
                self.acomodar();
            }
            76 => {
                // Pintar un rectángulo es copiar sin tener de dónde.
                (r.n(40)? == PINTAR && r.n(88)? == 0).then_some(())?;
                let (x, y, w, h) = (r.i(24)?, r.i(28)?, r.i(32)?, r.i(36)?);
                let m = e.marco((x, y), (x.checked_add(w)?, y.checked_add(h)?));
                if let Some(color) = self.ahora.pincel {
                    hacer(Trazo::Pintar(m, color));
                }
            }
            81 => {
                let que = imagen(r)?;
                let desde = Marco { x: r.i(32)?, y: r.i(36)?, ancho: r.i(40)?, alto: r.i(44)? };
                let adentro = |de: i32, cuanto: i32, hay: i32| {
                    de >= 0 && cuanto > 0 && de.checked_add(cuanto).is_some_and(|f| f <= hay)
                };
                let entra = adentro(desde.x, desde.ancho, que.ancho)
                    && adentro(desde.y, desde.alto, que.alto.abs());
                // Con los colores que trae, y no con los de la impresora.
                (entra && r.n(64)? == 0).then_some(())?;
                let (x, y) = (r.i(24)?, r.i(28)?);
                let en = e.marco((x, y), (x.checked_add(r.i(72)?)?, y.checked_add(r.i(76)?)?));
                match (r.n(68)?, self.ahora.pincel) {
                    (COPIAR, _) => hacer(Trazo::Imagen { que, desde, en, suave: self.ahora.suave }),
                    (MOLDE, Some(color)) if que.bits == 1 => {
                        hacer(Trazo::Molde { que, desde, en, color })
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some(())
    }

    fn rellenar_y_trazar(&self, hacer: &mut dyn FnMut(Trazo)) -> Option<()> {
        let (color, pluma, alterno) = (self.ahora.pincel?, self.pluma()?, self.ahora.alterno);
        // GDI+ le agrega un borde del mismo color a lo que ya tiene su grosor justo.
        if self.ahora.de_gdiplus {
            (pluma.color == color).then_some(())?;
            hacer(Trazo::Rellenar { color, alterno });
        } else {
            hacer(Trazo::RellenarYTrazar { color, alterno, pluma: &pluma });
        }
        Some(())
    }

    /// La puesta, con la punta de este momento.
    fn pluma(&self) -> Option<Rc<Pluma>> {
        let p = self.ahora.pluma.as_ref()?;
        if p.punta == self.ahora.punta {
            return Some(p.clone());
        }
        let Pluma { estilo, ancho, color, .. } = **p;
        Some(Rc::new(Pluma {
            estilo,
            ancho,
            color,
            rayas: p.rayas.clone(),
            punta: self.ahora.punta,
        }))
    }
}

pub const GEOMETRICA: u32 = 0x1_0000;

fn imagen(r: Registro<'_>) -> Option<Imagen<'_>> {
    let (cabeza, datos) = (Registro(r.trozo(48)?), r.trozo(56)?);
    let (ancho, alto) = (cabeza.i(4)?, cabeza.i(8)?);
    let (planos, bits) = (cabeza.n(12)? as u16, (cabeza.n(12)? >> 16) as u16);
    let comprimida = cabeza.n(16)? != 0;
    if cabeza.n(0)? != 40 || ancho < 1 || alto == 0 || planos != 1 || comprimida {
        return None;
    }
    let colores = match bits {
        1 | 8 => 1 << bits,
        24 | 32 => 0,
        _ => return None,
    };
    let fila = (ancho as usize * bits as usize).div_ceil(32) * 4;
    let largo = fila.checked_mul(alto.unsigned_abs() as usize)?;
    // Si trae menos colores de los que puede nombrar, los demás son negros.
    let trae = match cabeza.n(32)? as usize {
        0 => colores,
        n => n.min(colores),
    };
    let mut paleta = (0..trae).map(|i| cabeza.n(40 + 4 * i)).collect::<Option<Vec<_>>>()?;
    paleta.resize(colores, 0);
    Some(Imagen { ancho, alto, bits, paleta, datos: datos.get(..largo)? })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const AQUI: Marco = Marco { x: 0, y: 0, ancho: 100, alto: 100 };

    fn registro(tipo: u32, numeros: &[u32]) -> Vec<u8> {
        let largo = 8 + 4 * numeros.len() as u32;
        [tipo, largo].iter().chain(numeros).flat_map(|n| n.to_le_bytes()).collect()
    }

    /// Con su principio y su final.
    fn meta(registros: &[Vec<u8>]) -> Vec<u8> {
        [registro(1, &[0; 25]), registros.concat(), registro(14, &[0, 0, 20])].concat()
    }

    fn ver(b: &[u8], lugar: Marco) -> Result<Vec<String>, Rechazo> {
        let mut v = vec![];
        leer(b, (100, 100), lugar, &mut |t| v.push(format!("{t:?}")))?;
        Ok(v)
    }

    fn con_imagen(rop: u32, bits: u32, alto: i32, bytes: usize) -> Vec<u8> {
        let colores = if bits <= 8 { 1usize << bits } else { 0 };
        let cabeza = 40 + 4 * colores as u32;
        let mut n = vec![0, 0, 0, 0, 10, 20, 0, 0, 4, alto.unsigned_abs(), 80, cabeza, 80 + cabeza];
        n.extend([bytes as u32, 0, rop, 50, 60]);
        n.extend([40, 4, alto as u32, 1 | bits << 16, 0, 0, 0, 0, 0, 0]);
        n.extend(vec![7; colores + bytes / 4]);
        registro(81, &n)
    }

    #[test]
    fn repite_lo_que_dibuja_pdfium_en_su_lugar() {
        let trazo = |r: &[Vec<u8>]| ver(&meta(r), Marco { x: 5, y: -5, ancho: 200, alto: 300 });
        let v = trazo(&[
            registro(33, &[]),
            registro(39, &[1, 0, 0xAB12_3456, 0]),
            registro(37, &[1]),
            registro(19, &[2]),
            registro(59, &[]),
            registro(27, &[10, 10]),
            registro(54, &[(-1i32) as u32, 20]),
            // Tres puntos de 16 bits.
            registro(88, &[0, 0, 0, 0, 3, 1 | 2 << 16, 3 | 4 << 16, 5 | 0xFFFF << 16]),
            registro(61, &[]),
            registro(60, &[]),
            registro(62, &[0; 4]),
            registro(34, &[(-1i32) as u32]),
        ]);
        let esperado = [
            "Guardar",
            "Empezar",
            "Ir((25, 25))",
            "Linea((3, 55))",
            "Curva([(7, 1), (11, 7), (15, -8)])",
            "Cerrar",
            "Terminar",
            "Rellenar { color: 1193046, alterno: false }",
            "Reponer",
        ];
        assert_eq!(v.unwrap(), esperado);
        // Fuera de un camino, una línea se traza en el momento. Lo guardado vuelve.
        let pluma = [2, 0, 0, 0, 0, 0x1_0107, 4, 0, 0xFF, 0, 2, 3, 1];
        let v = trazo(&[
            registro(95, &pluma),
            registro(33, &[]),
            registro(37, &[2]),
            registro(58, &[4f32.to_bits()]),
            registro(27, &[0, 0]),
            registro(54, &[10, 0]),
            registro(34, &[(-1i32) as u32]),
            registro(54, &[10, 10]),
        ])
        .unwrap();
        assert!(v[1].contains("(5, -5), (25, -5)") && v[1].contains("rayas: [6, 2]"), "{}", v[1]);
        assert!(v[3].contains("rayas: []"), "{}", v[3]);
    }

    #[test]
    fn las_medidas_de_la_pantalla_vuelven_a_las_del_papel() {
        let escala =
            |k: f32, modo: u32| registro(36, &[k.to_bits(), 0, 0, k.to_bits(), 0, 0, modo]);
        let (quitar, menos) = (registro(75, &[0, 5]), (-1i32) as u32);
        let v = |r: &[Vec<u8>]| ver(&meta(r), AQUI);
        let raya = [
            registro(33, &[]),
            quitar.clone(),
            escala(0.0625, 2),
            registro(39, &[1, 0, 0, 0]),
            registro(37, &[1]),
            // Dos polígonos de dos puntos: a un cuarto del tamaño, y con cuatro bits más.
            registro(91, &[0, 0, 0, 0, 2, 4, 2, 2, 0x40_0040, 0x80_0080, 0, 0x140_0000]),
            registro(34, &[menos]),
            registro(59, &[]),
            registro(27, &[10, 10]),
        ];
        let esperado = [
            "Guardar",
            "Empezar",
            "Ir((16, 16))",
            "Linea((32, 32))",
            "Cerrar",
            "Ir((0, 0))",
            "Linea((0, 80))",
            "Cerrar",
            "Terminar",
            "Rellenar { color: 0, alterno: true }",
            "Reponer",
            "Empezar",
            "Ir((10, 10))",
        ];
        assert_eq!(v(&[vec![escala(0.25, 4)], raya.into()].concat()).unwrap(), esperado);
        assert_eq!(v(&[quitar]), Err(Rechazo(75)), "el recorte de la ventana");
        for k in [0.0, -1.0, f32::NAN, f32::INFINITY, 1e-30] {
            assert_eq!(v(&[escala(k, 4)]), Err(Rechazo(36)));
        }
        let girada = registro(36, &[0, 1f32.to_bits(), 1f32.to_bits(), 0, 0, 0, 4]);
        assert_eq!(v(&[girada]), Err(Rechazo(36)));
    }

    #[test]
    fn las_imagenes_llegan_enteras_o_no_llegan() {
        let una = |r| ver(&meta(&[r]), AQUI);
        for (bits, bytes) in [(1, 12), (8, 12), (24, 36), (32, 48)] {
            for alto in [3, -3] {
                let v = una(con_imagen(COPIAR, bits, alto, bytes)).unwrap();
                assert!(v[0].contains("en: Marco { x: 10, y: 20, ancho: 50, alto: 60 }"));
                assert!(una(con_imagen(COPIAR, bits, alto, bytes - 4)).is_err(), "falta una fila");
            }
        }
        assert!(una(con_imagen(MOLDE, 1, 3, 12)).unwrap()[0].starts_with("Molde"));
        assert!(una(con_imagen(MOLDE, 8, 3, 12)).is_err());
        assert!(una(con_imagen(0x0055_0009, 1, 3, 12)).is_err(), "otra operación");
        assert!(una(con_imagen(COPIAR, 32, i32::MIN, 48)).is_err());
        assert!(una(con_imagen(COPIAR, 16, 3, 24)).is_err());
    }

    #[test]
    fn lo_desconocido_se_rechaza() {
        let una = |r: Vec<u8>| ver(&meta(&[r]), AQUI);
        assert_eq!(una(registro(84, &[0; 20])), Err(Rechazo(84)), "texto");
        assert_eq!(una(registro(105, &[0; 20])), Err(Rechazo(105)), "hablarle a la impresora");
        assert_eq!(una(registro(37, &[9])), Err(Rechazo(37)), "un objeto que no hay");
        assert_eq!(una(registro(39, &[u32::MAX, 0, 0, 0])), Err(Rechazo(39)));
        // Reponer algo que no guardó sería tocar lo de la ventana.
        for n in [-1i32, 1, 0, i32::MIN] {
            assert_eq!(una(registro(34, &[n as u32])), Err(Rechazo(34)));
        }
        let muchos = vec![registro(33, &[]); GUARDADOS + 1];
        assert_eq!(ver(&meta(&muchos), AQUI), Err(Rechazo(33)));
        // Dice que trae más puntos de los que hay.
        assert!(una(registro(89, &[0, 0, 0, 0, u32::MAX, 0])).is_err());
        // Sin principio, sin final, o con un largo que no puede ser.
        assert!(ver(&registro(14, &[0, 0, 20]), AQUI).is_err());
        assert!(ver(&registro(1, &[0; 25]), AQUI).is_err());
        for largo in [0u32, 4, 7, 9, 1 << 30, u32::MAX] {
            let malo = [33u32.to_le_bytes(), largo.to_le_bytes()].concat();
            assert_eq!(ver(&meta(&[malo]), AQUI), Err(Rechazo(0)));
        }
    }

    #[test]
    fn nada_lo_hace_caer() {
        // Al azar, pero siempre lo mismo: registros posibles con números de todo tipo.
        let mut x = 1u32;
        let mut azar = move || {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            x >> 8
        };
        let enorme = Marco { x: i32::MIN, y: i32::MAX, ancho: i32::MAX, alto: i32::MIN };
        for _ in 0..30_000 {
            let registros: Vec<_> = (0..4)
                .map(|_| {
                    let n: Vec<u32> = (0..azar() % 40)
                        .map(|_| match azar() % 5 {
                            0 => azar() << 8 | azar() & 0xFF,
                            1 => u32::MAX - azar() % 3,
                            2 => 1 << (azar() % 32),
                            _ => azar() % 90,
                        })
                        .collect();
                    registro(1 + azar() % 122, &n)
                })
                .collect();
            for r in &registros {
                for lugar in [AQUI, enorme] {
                    _ = leer(&meta(std::slice::from_ref(r)), (1, i32::MAX), lugar, &mut |_| {});
                }
            }
            _ = ver(&meta(&registros), AQUI);
        }
    }

    #[test]
    fn una_hoja_enorme_se_reduce() {
        assert_eq!(reducir((4960, 7016), PIXELES_DE_HOJA), (4960, 7016));
        assert_eq!(reducir((9921, 14031), PIXELES_DE_HOJA), (4960, 7015));
        let (w, h) = reducir((i32::MAX, i32::MAX), PIXELES_DE_HOJA);
        assert!(w as usize * h as usize * 4 <= PIXELES_DE_HOJA);
        assert_eq!(reducir((i32::MAX, 1), 1 << 20).1, 1);
    }
}
