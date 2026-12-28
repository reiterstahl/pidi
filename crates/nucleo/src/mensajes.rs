//! Lo que se dicen la ventana y el motor cuando están en procesos distintos.
//!
//! Lo que manda el motor no es de fiar: pudo haberlo tomado un documento. Acá se revisa que cada
//! mensaje esté bien formado y que sus cantidades sean posibles; nada se reserva por lo que un número
//! dice que viene.

use crate::firmas::Firma;
use crate::motor::Fallo;
use crate::texto::{Caja, Destino, Enlace, Letra, Lugar};
use crate::trabajador::{Fin, Pedido};
use crate::vista::{Ajuste, Area, Encuadre, Papel, Pieza, Posicion, Presentacion};
use std::io::{self, Read, Write};
use std::ops::Range;

/// Una página con cuatro millones de letras entra, y las firmas más pesadas también.
const MENSAJE_MAXIMO: usize = 128 << 20;

pub(crate) enum Orden {
    /// `archivo` es el número con que el motor conoce al que se le prestó.
    Abrir {
        turno: u64,
        archivo: u64,
        clave: Option<String>,
        /// Sin él, es para imprimirlo.
        pedido: Option<Pedido>,
    },
    Pintar {
        turno: u64,
        pedido: Pedido,
    },
    Textos {
        paginas: Vec<usize>,
    },
    Copiar {
        que: Range<Lugar>,
    },
    Buscar {
        numero: u64,
        que: String,
        desde: usize,
    },
    DejarDeBuscar {},
    /// Ya se leyó lo que había en la pizarra.
    Siga {},
    Hoja {
        pagina: usize,
        papel: Papel,
    },
}

pub(crate) enum Dicho {
    /// PDFium está listo, o por qué no.
    Cargado {
        fallo: Option<String>,
    },
    Abierto {
        turno: u64,
        paginas: usize,
        firmado: bool,
        imprimible: bool,
        copiable: bool,
    },
    Lugar {
        turno: u64,
        fila: usize,
        encuadre: Encuadre,
        hojas: Vec<(usize, (f32, f32))>,
    },
    /// Con `hay`, siguen sus píxeles en uno o más trozos.
    Pagina {
        turno: u64,
        pieza: Pieza,
        hay: bool,
    },
    /// Cuántos bytes hay en la pizarra. El motor espera a que se lean.
    Trozo {
        largo: usize,
    },
    Firmas {
        turno: u64,
        firmas: Vec<Firma>,
    },
    Texto {
        turno: u64,
        pagina: usize,
        hoja: (f32, f32),
        letras: Vec<Letra>,
        enlaces: Enlaces,
    },
    Hallado {
        turno: u64,
        busqueda: u64,
        pagina: usize,
        letras: Vec<Range<usize>>,
        fin: Option<Fin>,
    },
    Copia {
        turno: u64,
        texto: Option<String>,
    },
    Fallo {
        turno: u64,
        fallo: Fallo,
    },
    /// Para `--tiempos`: qué marca y hace cuántos nanosegundos.
    Marcas {
        cuales: Vec<(u8, u64)>,
    },
    /// Una página para el papel. Siguen sus trazos, que ocupan eso, o sus píxeles.
    Hoja {
        turno: u64,
        pagina: usize,
        medida: (f32, f32),
        ancho: i32,
        alto: i32,
        trazos: Option<usize>,
    },
}

/// Al llegar, los que no se podrían abrir no están.
pub(crate) struct Enlaces(pub Vec<Enlace>);

pub(crate) fn mandar(a: &mut dyn Write, que: &impl Cruza) -> io::Result<()> {
    let mut b = vec![0; 4];
    que.poner(&mut b);
    let largo = b.len() - 4;
    if largo > MENSAJE_MAXIMO {
        return Err(io::ErrorKind::InvalidData.into());
    }
    b[..4].copy_from_slice(&(largo as u32).to_le_bytes());
    a.write_all(&b)?;
    a.flush()
}

pub(crate) fn recibir<T: Cruza>(de: &mut dyn Read) -> io::Result<T> {
    let mut largo = [0; 4];
    de.read_exact(&mut largo)?;
    let largo = u32::from_le_bytes(largo) as usize;
    if largo > MENSAJE_MAXIMO {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut b = Vec::with_capacity(largo.min(64 << 10));
    if de.take(largo as u64).read_to_end(&mut b)? != largo {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    let mut resto = &b[..];
    match T::sacar(&mut resto) {
        Some(t) if resto.is_empty() => Ok(t),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Algo que puede ir en un mensaje.
pub(crate) trait Cruza: Sized {
    /// Lo menos que ocupa, en bytes.
    const MINIMO: usize = 1;
    fn poner(&self, b: &mut Vec<u8>);
    fn sacar(r: &mut &[u8]) -> Option<Self>;
}

macro_rules! numeros {
    ($($t:ty)*) => { $(impl Cruza for $t {
        const MINIMO: usize = size_of::<$t>();
        fn poner(&self, b: &mut Vec<u8>) {
            b.extend_from_slice(&self.to_le_bytes());
        }
        fn sacar(r: &mut &[u8]) -> Option<Self> {
            let (n, resto) = r.split_first_chunk()?;
            *r = resto;
            Some(Self::from_le_bytes(*n))
        }
    })* };
}
numeros!(u8 u32 u64 i32);

impl Cruza for usize {
    const MINIMO: usize = 8;
    fn poner(&self, b: &mut Vec<u8>) {
        (*self as u64).poner(b);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        u64::sacar(r)?.try_into().ok()
    }
}

impl Cruza for f32 {
    const MINIMO: usize = 4;
    fn poner(&self, b: &mut Vec<u8>) {
        self.to_bits().poner(b);
    }
    /// Un PDF raro puede dar un infinito, y con él ninguna cuenta sale bien.
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        let v = f32::from_bits(u32::sacar(r)?);
        Some(if v.is_finite() { v } else { 0.0 })
    }
}

impl Cruza for bool {
    fn poner(&self, b: &mut Vec<u8>) {
        b.push(*self as u8);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        match u8::sacar(r)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
}

impl Cruza for char {
    const MINIMO: usize = 4;
    fn poner(&self, b: &mut Vec<u8>) {
        (*self as u32).poner(b);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        char::from_u32(u32::sacar(r)?)
    }
}

impl Cruza for String {
    const MINIMO: usize = 4;
    fn poner(&self, b: &mut Vec<u8>) {
        (self.len() as u32).poner(b);
        b.extend_from_slice(self.as_bytes());
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        let n = u32::sacar(r)? as usize;
        let (s, resto) = r.split_at_checked(n)?;
        *r = resto;
        String::from_utf8(s.into()).ok()
    }
}

impl<T: Cruza> Cruza for Vec<T> {
    const MINIMO: usize = 4;
    fn poner(&self, b: &mut Vec<u8>) {
        (self.len() as u32).poner(b);
        self.iter().for_each(|t| t.poner(b));
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        let n = u32::sacar(r)? as usize;
        // Si no puede haber tantos, no se les hace lugar.
        if n > r.len() / T::MINIMO {
            return None;
        }
        (0..n).map(|_| T::sacar(r)).collect()
    }
}

impl<T: Cruza> Cruza for Option<T> {
    fn poner(&self, b: &mut Vec<u8>) {
        self.is_some().poner(b);
        self.iter().for_each(|t| t.poner(b));
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        if bool::sacar(r)? { T::sacar(r).map(Some) } else { Some(None) }
    }
}

impl<A: Cruza, B: Cruza> Cruza for (A, B) {
    const MINIMO: usize = A::MINIMO + B::MINIMO;
    fn poner(&self, b: &mut Vec<u8>) {
        self.0.poner(b);
        self.1.poner(b);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        Some((A::sacar(r)?, B::sacar(r)?))
    }
}

impl<A: Cruza, B: Cruza, C: Cruza, D: Cruza> Cruza for (A, B, C, D) {
    const MINIMO: usize = A::MINIMO + B::MINIMO + C::MINIMO + D::MINIMO;
    fn poner(&self, b: &mut Vec<u8>) {
        self.0.poner(b);
        self.1.poner(b);
        self.2.poner(b);
        self.3.poner(b);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        Some((A::sacar(r)?, B::sacar(r)?, C::sacar(r)?, D::sacar(r)?))
    }
}

impl<T: Cruza + PartialOrd> Cruza for Range<T> {
    const MINIMO: usize = 2 * T::MINIMO;
    fn poner(&self, b: &mut Vec<u8>) {
        self.start.poner(b);
        self.end.poner(b);
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        let (a, b) = Cruza::sacar(r)?;
        (a <= b).then_some(a..b)
    }
}

macro_rules! campos {
    ($($t:ident { $($c:ident),* })*) => { $(impl Cruza for $t {
        fn poner(&self, b: &mut Vec<u8>) {
            $(self.$c.poner(b);)*
        }
        fn sacar(r: &mut &[u8]) -> Option<Self> {
            Some(Self { $($c: Cruza::sacar(r)?),* })
        }
    })* };
}
campos! {
    Area { ancho, alto, ppp }
    Presentacion { continua, doble }
    Encuadre { escala, x, y, ancho, alto }
    Pieza { pagina, escala, x, y, ancho, alto }
    Pedido { pagina, presentacion, ajuste, posicion, area, franja, tengo, alrededor }
    Firma { contenido, rango, formato }
    Fin { hay_texto, entera }
    Caja { x0, y0, x1, y1 }
    Letra { signo, caja }
    Papel { ancho, alto, util, ppp }
}

macro_rules! casos {
    ($($t:ident { $($n:literal $v:ident { $($c:tt $a:ident),* })* })*) => { $(impl Cruza for $t {
        fn poner(&self, b: &mut Vec<u8>) {
            match self {
                $(Self::$v { $($c: $a),* } => {
                    b.push($n);
                    $($a.poner(b);)*
                })*
            }
        }
        fn sacar(r: &mut &[u8]) -> Option<Self> {
            Some(match u8::sacar(r)? {
                $($n => Self::$v { $($c: Cruza::sacar(r)?),* },)*
                _ => return None,
            })
        }
    })* };
}
casos! {
    Ajuste { 0 Legible {} 1 Pagina {} 2 Ancho {} 3 Zoom { 0 z } }
    Posicion { 0 Inicio {} 1 Final {} 2 En { 0 x, 1 y } }
    Fallo {
        0 NoExiste {}
        1 SinPermiso {}
        2 Lectura { 0 que }
        3 Vacio {}
        4 Protegido {}
        5 CifradoDesconocido {}
        6 Danado {}
        7 DemasiadoGrande {}
        8 Pagina { 0 n }
        9 Motor { 0 que }
    }
    Orden {
        0 Abrir { turno turno, archivo archivo, clave clave, pedido pedido }
        1 Pintar { turno turno, pedido pedido }
        2 Textos { paginas paginas }
        3 Copiar { que que }
        4 Buscar { numero numero, que que, desde desde }
        5 DejarDeBuscar {}
        6 Siga {}
        7 Hoja { pagina pagina, papel papel }
    }
    Dicho {
        0 Cargado { fallo fallo }
        1 Abierto {
            turno turno, paginas paginas, firmado firmado, imprimible imprimible, copiable copiable
        }
        2 Lugar { turno turno, fila fila, encuadre encuadre, hojas hojas }
        3 Pagina { turno turno, pieza pieza, hay hay }
        4 Trozo { largo largo }
        5 Firmas { turno turno, firmas firmas }
        6 Texto { turno turno, pagina pagina, hoja hoja, letras letras, enlaces enlaces }
        7 Hallado { turno turno, busqueda busqueda, pagina pagina, letras letras, fin fin }
        8 Copia { turno turno, texto texto }
        9 Fallo { turno turno, fallo fallo }
        10 Marcas { cuales cuales }
        11 Hoja {
            turno turno, pagina pagina, medida medida, ancho ancho, alto alto, trazos trazos
        }
    }
}

/// Lo que dice el motor de a dónde lleva un enlace: una dirección, o un lugar del documento.
type Crudo = (Caja, (Option<String>, (usize, ((f32, f32), Option<f32>))));

impl Cruza for Enlaces {
    const MINIMO: usize = 4;
    fn poner(&self, b: &mut Vec<u8>) {
        (self.0.len() as u32).poner(b);
        for Enlace { caja, destino } in &self.0 {
            caja.poner(b);
            match destino {
                Destino::Web(d) => {
                    (Some(d.clone()), (0usize, ((0f32, 0f32), None::<f32>))).poner(b)
                }
                Destino::Pagina { numero, hoja, arriba } => {
                    (None::<String>, (*numero, (*hoja, *arriba))).poner(b)
                }
            }
        }
    }
    fn sacar(r: &mut &[u8]) -> Option<Self> {
        let crudos = Vec::<Crudo>::sacar(r)?;
        // Las direcciones pasan otra vez por el filtro: es lo único de un documento que Pidi le
        // entrega a otro programa.
        let revisar = |(caja, (web, (numero, (hoja, arriba)))): Crudo| {
            let destino = match web {
                Some(d) => Destino::web(&d)?,
                None => Destino::Pagina { numero, hoja, arriba },
            };
            Some(Enlace { caja, destino })
        };
        Some(Self(crudos.into_iter().filter_map(revisar).collect()))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ida_y_vuelta<T: Cruza>(t: &T) -> T {
        let mut b = vec![];
        mandar(&mut b, t).unwrap();
        recibir(&mut &b[..]).unwrap()
    }

    #[test]
    fn llega_lo_que_se_mando() {
        let pedido = Pedido {
            pagina: 7,
            presentacion: Presentacion { continua: true, doble: false },
            ajuste: Ajuste::Zoom(1.25),
            posicion: Posicion::En(-3.5, 8.0),
            area: Area { ancho: 1200, alto: 900, ppp: 144 },
            franja: 40,
            tengo: vec![Pieza { pagina: 7, escala: 2.0, x: 1, y: -2, ancho: 3, alto: 4 }],
            alrededor: true,
        };
        let clave = Some("Ñandú 東京 1".to_string());
        for pedido in [Some(pedido), None] {
            let (clave, pedido) = (clave.clone(), pedido.clone());
            let o = Orden::Abrir { turno: 9, archivo: 640, clave, pedido };
            let Orden::Abrir { turno: 9, archivo: 640, clave: c, pedido: p } = ida_y_vuelta(&o)
            else {
                panic!("llegó otra cosa")
            };
            let Orden::Abrir { clave, pedido, .. } = o else { unreachable!() };
            assert_eq!((c, p), (clave, pedido));
        }
        let papel = Papel { ancho: 1, alto: -2, util: (3, 4, 5, 6), ppp: (7, 8) };
        assert_eq!(ida_y_vuelta(&papel), papel);
        for f in [Fallo::Pagina(3), Fallo::Motor("falta".into()), Fallo::Danado] {
            assert_eq!(ida_y_vuelta(&f), f);
        }
    }

    #[test]
    fn un_enlace_que_no_se_podria_abrir_no_llega() {
        let caja = Caja { x0: 1.0, y0: 2.0, x1: 3.0, y1: 4.0 };
        let web = |d: &str| Enlace { caja, destino: Destino::Web(d.into()) };
        let pagina = Destino::Pagina { numero: 4, hoja: (10.0, 20.0), arriba: Some(5.0) };
        let buenos = vec![web("https://pidi.centeran.com/a%20b"), Enlace { caja, destino: pagina }];
        let mut todos = buenos.clone();
        for d in ["file:///C:/Windows/notepad.exe", "C:\\a.exe", "https://a@b.com", "ms-settings:"]
        {
            todos.push(web(d));
        }
        assert_eq!(ida_y_vuelta(&Enlaces(todos)).0, buenos);
    }

    #[test]
    fn lo_que_no_se_entiende_se_rechaza_sin_reservar_memoria() {
        let trama = |b: &[u8]| [&(b.len() as u32).to_le_bytes()[..], b].concat();
        // Un número de caso que no existe, y de más y de menos.
        let malas = [
            trama(&[99]),
            trama(&[4]),
            trama(&[6, 1]),
            trama(&[]),
            // Dice que vienen cuatro mil millones.
            trama(&[&[5u8][..], &[0; 8], &[0xFF; 4]].concat()),
            trama(&[&[8u8][..], &[0; 8], &[1], &[0xFF; 4], b"hola"].concat()),
            // Un texto que no es UTF-8, y un sí o no que es otra cosa.
            trama(&[&[8u8][..], &[0; 8], &[1, 1, 0, 0, 0, 0xFF]].concat()),
            trama(&[&[8u8][..], &[0; 8], &[2]].concat()),
            // Un mensaje que no termina, y uno más grande de lo que se acepta.
            vec![200, 0, 0, 0, 1],
            vec![0xFF; 4],
        ];
        for (i, m) in malas.iter().enumerate() {
            assert!(recibir::<Dicho>(&mut &m[..]).is_err(), "la {i}");
        }
        // Al azar, pero siempre lo mismo.
        let mut x = 1u32;
        for _ in 0..20_000 {
            let b: Vec<u8> = (0..60)
                .map(|_| {
                    x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    // Sobre todo números chicos, que llegan más adentro.
                    if x >> 30 == 0 { (x >> 16) as u8 } else { (x >> 16) as u8 % 12 }
                })
                .collect();
            _ = recibir::<Dicho>(&mut &trama(&b)[..]);
            _ = recibir::<Orden>(&mut &trama(&b)[..]);
        }
    }

    #[test]
    fn un_infinito_no_cruza() {
        let e = Caja { x0: f32::NAN, y0: f32::INFINITY, x1: 1.0, y1: f32::NEG_INFINITY };
        assert_eq!(ida_y_vuelta(&e), Caja { x0: 0.0, y0: 0.0, x1: 1.0, y1: 0.0 });
    }
}
