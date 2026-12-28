//! El logo de la bienvenida, calcado de `arte/pidi-animado.svg`: las mismas piezas y los mismos tiempos.
//!
//! Se dibuja acá, sin la tarjeta gráfica ni bibliotecas del sistema: así se ve igual en todos lados y
//! no hay nada que cargar cuando se abre un documento.

use std::ops::Range;

/// La caja del dibujo, con aire alrededor: esquina, ancho y alto.
pub const CAJA: [f64; 4] = [-20.0, -20.0, 378.0, 164.0];
/// Lo que ocupan las letras: de 0 a esto.
pub const LETRAS: (f64, f64) = (339.0, 124.0);

/// Colores (RGB): las letras sobre claro y sobre oscuro, el punto, y el doblez y los renglones de la hoja.
const TINTA: [u8; 3] = [0x16, 0x18, 0x1D];
const BLANCO: [u8; 3] = [0xFF; 3];
const CHISPA: [u8; 3] = [0xFF, 0x4F, 0x2E];
const DOBLEZ: [u8; 3] = [0xFF, 0xB3, 0x9E];
const RENGLON: [u8; 3] = [0xFF, 0xF4, 0xEF];

/// Espera antes de arrancar y duración, en segundos.
const ESPERA: f64 = 0.16;
const DURACION: f64 = 0.74;

/// Los huecos van en sentido contrario: así se restan solos.
const QUIETAS: [&str; 3] = [
    "M0 0H59C86 0 104 16 104 42C104 68 86 84 59 84H28V124H0ZM28 26V58H58C69 58 76 52 76 42C76 32 69 26 58 26Z",
    "M121 43H149V124H121Z",
    "M260 0H288V124H260V113C251 121 239 124 224 124C191 124 168 106 168 80C168 54 191 36 224 36C239 36 251 40 260 48Z\
     M260 80C260 68 245 62 225 62C207 62 195 69 195 80C195 91 207 98 225 98C245 98 260 92 260 80Z",
];
const TALLO: &str = "M308 43H336V124H308Z";
const HOJA: &str = "M310 0H326L337 11V30C337 32.21 335.21 34 333 34H310C307.79 34 306 32.21 306 30V4C306 1.79 307.79 0 310 0Z";
const ESQUINA: &str = "M326 0V8C326 9.66 327.34 11 329 11H337Z";
const RENGLONES: [(f64, f64, f64); 3] =
    [(313.0, 329.0, 16.0), (313.0, 329.0, 22.0), (313.0, 322.0, 28.0)];
const GROSOR: f64 = 1.7;
const PUNTO: P = (322.0, 17.0);
const PIE: P = (322.0, 124.0);
const RADIO: f64 = 17.0;

type P = (f64, f64);

/// Cómo están las piezas en un instante.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// La hoja que llega y se vuelve punto: corrimiento, giro en grados, escala y opacidad.
    corre: P,
    giro: f64,
    escala: P,
    opacidad: f64,
    /// Cuánto tiene de hoja; el resto ya es punto.
    hoja: f64,
    /// La letra que recibe el golpe.
    tallo: P,
}

impl Pose {
    pub const QUIETA: Self = Self {
        corre: (0.0, 0.0),
        giro: 0.0,
        escala: (1.0, 1.0),
        opacidad: 1.0,
        hoja: 0.0,
        tallo: (1.0, 1.0),
    };
}

type Curva = (f64, f64, f64, f64);
const LINEAL: Curva = (0.0, 0.0, 1.0, 1.0);
const FRENADA: Curva = (0.0, 0.0, 0.58, 1.0);
const SUAVE: Curva = (0.42, 0.0, 0.58, 1.0);

/// `None` cuando la animación ya terminó.
pub fn pose(segundos: f64) -> Option<Pose> {
    let t = (segundos - ESPERA).max(0.0) / DURACION;
    if t >= 1.0 {
        return None;
    }
    // Corrimiento, giro y escala.
    let [x, y, giro, w, h] = en(
        &[
            (0.0, [-224.0, 14.0, -24.0, 0.82, 0.82], (0.2, 0.72, 0.64, 1.0)),
            (0.13, [-185.0, 1.0, -16.0, 0.94, 0.94], (0.52, 0.03, 0.84, 0.68)),
            (0.45, [10.0, -2.0, 10.0, 1.1, 0.88], FRENADA),
            (0.58, [-5.0, 3.0, -4.0, 0.86, 1.12], SUAVE),
            (0.74, [2.0, -1.0, 0.0, 1.05, 0.97], SUAVE),
            (0.88, [-1.0, 0.0, 0.0, 0.99, 1.02], LINEAL),
            (1.0, [0.0, 0.0, 0.0, 1.0, 1.0], LINEAL),
        ],
        t,
    );
    let aparece =
        [(0.0, [0.0], (0.2, 0.72, 0.64, 1.0)), (0.13, [1.0], LINEAL), (1.0, [1.0], LINEAL)];
    let cambia =
        [(0.0, [1.0], LINEAL), (0.38, [1.0], LINEAL), (0.53, [0.0], LINEAL), (1.0, [0.0], LINEAL)];
    let golpe = [
        (0.0, [1.0, 1.0], FRENADA),
        (0.45, [1.0, 1.0], FRENADA),
        (0.59, [1.04, 0.93], SUAVE),
        (0.78, [0.99, 1.025], SUAVE),
        (1.0, [1.0, 1.0], LINEAL),
    ];
    let [tw, th] = en(&golpe, t);
    Some(Pose {
        corre: (x, y),
        giro,
        escala: (w, h),
        opacidad: en(&aparece, t)[0],
        hoja: en(&cambia, t)[0],
        tallo: (tw, th),
    })
}

/// Valores en `t` entre cuadros clave; cada uno trae la curva hasta el siguiente.
fn en<const N: usize>(cuadros: &[(f64, [f64; N], Curva)], t: f64) -> [f64; N] {
    let i = cuadros.iter().rposition(|c| c.0 <= t).unwrap_or(0).min(cuadros.len() - 2);
    let (a, b) = (&cuadros[i], &cuadros[i + 1]);
    let avance = bezier(a.2, (t - a.0) / (b.0 - a.0));
    std::array::from_fn(|n| a.1[n] + (b.1[n] - a.1[n]) * avance)
}

/// `cubic-bezier` de CSS: busca el parámetro que da `x` y devuelve su `y`.
fn bezier((x1, y1, x2, y2): Curva, x: f64) -> f64 {
    let punto = |a: f64, b: f64, s: f64| {
        3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3)
    };
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let (mut min, mut max) = (0.0, 1.0);
    for _ in 0..30 {
        let s = (min + max) / 2.0;
        if punto(x1, x2, s) < x { min = s } else { max = s }
    }
    punto(y1, y2, (min + max) / 2.0)
}

/// El logo sobre un fondo liso, en BGRA y con la primera fila arriba. `escala` son píxeles por cada
/// unidad del dibujo; mide `medidas(escala)`.
pub fn dibujar(pose: &Pose, escala: f64, oscuro: bool, fondo: [u8; 3]) -> Vec<u8> {
    let (ancho, alto) = medidas(escala);
    let [r, g, b] = fondo;
    let mut cuadro = Cuadro { ancho, alto, pixeles: [b, g, r, 255].repeat(ancho * alto) };
    let tinta = if oscuro { BLANCO } else { TINTA };
    let quieto = |p: P| ((p.0 - CAJA[0]) * escala, (p.1 - CAJA[1]) * escala);

    let mut letras = Mancha::nueva(ancho, alto);
    QUIETAS.iter().for_each(|d| letras.trazar(d, &quieto));
    letras.redondel((135.0, 17.0), RADIO, &quieto);
    letras.trazar(TALLO, &|p| {
        quieto((PIE.0 + (p.0 - PIE.0) * pose.tallo.0, PIE.1 + (p.1 - PIE.1) * pose.tallo.1))
    });
    letras.sumar();
    cuadro.pintar(&letras, |_, c| (tinta, c));

    let (sen, cos) = pose.giro.to_radians().sin_cos();
    let llega = |p: P| {
        let (x, y) = ((p.0 - PUNTO.0) * pose.escala.0, (p.1 - PUNTO.1) * pose.escala.1);
        quieto((
            PUNTO.0 + x * cos - y * sen + pose.corre.0,
            PUNTO.1 + x * sen + y * cos + pose.corre.1,
        ))
    };
    if pose.hoja < 1.0 {
        let mut punto = Mancha::nueva(ancho, alto);
        punto.redondel(PUNTO, RADIO, &llega);
        let cuanto = ((1.0 - pose.hoja) * pose.opacidad) as f32;
        punto.sumar();
        cuadro.pintar(&punto, |_, c| (CHISPA, c * cuanto));
    }
    if pose.hoja > 0.0 {
        let mut piezas = [(); 3].map(|_| Mancha::nueva(ancho, alto));
        piezas[0].trazar(HOJA, &llega);
        piezas[1].trazar(ESQUINA, &llega);
        RENGLONES.iter().for_each(|r| piezas[2].renglon(*r, &llega));
        // La hoja se arma entera y recién después se transparenta: si no, se vería a través de ella.
        piezas.iter_mut().for_each(Mancha::sumar);
        let [hoja, esquina, renglones] = &piezas;
        let cuanto = (pose.hoja * pose.opacidad) as f32;
        cuadro.pintar(hoja, |i, c| {
            let papel = mezclar(CHISPA, DOBLEZ, esquina.cubre(i));
            (mezclar(papel, RENGLON, renglones.cubre(i)), c * cuanto)
        });
    }
    cuadro.pixeles
}

pub fn medidas(escala: f64) -> (usize, usize) {
    ((CAJA[2] * escala).ceil().max(1.0) as usize, (CAJA[3] * escala).ceil().max(1.0) as usize)
}

fn mezclar(de: [u8; 3], a: [u8; 3], cuanto: f32) -> [u8; 3] {
    // Casi todo es de un solo color: ahí no hay nada que calcular.
    match cuanto {
        0.0 => de,
        1.0 => a,
        _ => std::array::from_fn(|i| {
            let (de, a) = (de[i] as f32, a[i] as f32);
            (de + (a - de) * cuanto + 0.5) as u8
        }),
    }
}

struct Cuadro {
    ancho: usize,
    alto: usize,
    pixeles: Vec<u8>,
}

impl Cuadro {
    /// `como` recibe un lugar de la mancha y cuánto lo cubre, y dice el color y su opacidad.
    fn pintar(&mut self, m: &Mancha, como: impl Fn(usize, f32) -> ([u8; 3], f32)) {
        debug_assert_eq!((m.ancho, m.alto), (self.ancho, self.alto));
        for fila in m.filas.clone() {
            for x in m.columnas.clone() {
                let i = fila * (m.ancho + 2) + x;
                let cubre = m.cubre(i);
                if cubre == 0.0 {
                    continue;
                }
                let (color, opacidad) = como(i, cubre);
                let p = &mut self.pixeles[(fila * self.ancho + x) * 4..][..3];
                let [r, g, b] = mezclar([p[2], p[1], p[0]], color, opacidad);
                p.copy_from_slice(&[b, g, r]);
            }
        }
    }
}

/// Cuánto cubre un contorno a cada píxel. Cada línea suma, en su fila, el área que deja a la derecha;
/// al final se acumula de izquierda a derecha.
struct Mancha {
    ancho: usize,
    alto: usize,
    areas: Vec<f32>,
    /// Lo que toca: el resto del cuadro ni se mira.
    filas: Range<usize>,
    columnas: Range<usize>,
}

impl Mancha {
    fn nueva(ancho: usize, alto: usize) -> Self {
        // Dos lugares de más por fila: lo que cae justo en el borde derecho.
        let areas = vec![0.0; (ancho + 2) * alto];
        Self { ancho, alto, areas, filas: alto..0, columnas: ancho..0 }
    }

    /// Un `path` de SVG con las órdenes que usa el logo: M, H, V, L, C y Z, todas absolutas.
    fn trazar(&mut self, d: &str, lugar: &dyn Fn(P) -> P) {
        let mut resto = d;
        let (mut aqui, mut primero) = ((0.0, 0.0), (0.0, 0.0));
        while let Some(orden) = resto.chars().next() {
            resto = &resto[1..];
            let largo = resto.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(resto.len());
            let n: Vec<f64> =
                resto[..largo].split_whitespace().filter_map(|n| n.parse().ok()).collect();
            resto = &resto[largo..];
            let hasta = match (orden, &n[..]) {
                ('M', &[x, y]) => {
                    (aqui, primero) = ((x, y), (x, y));
                    continue;
                }
                ('L', &[x, y]) => (x, y),
                ('H', &[x]) => (x, aqui.1),
                ('V', &[y]) => (aqui.0, y),
                ('Z', _) => primero,
                ('C', &[a, b, c, d, x, y]) => {
                    self.curva([aqui, (a, b), (c, d), (x, y)], lugar);
                    aqui = (x, y);
                    continue;
                }
                _ => continue,
            };
            self.linea(lugar(aqui), lugar(hasta));
            aqui = hasta;
        }
    }

    fn curva(&mut self, [a, b, c, d]: [P; 4], lugar: &dyn Fn(P) -> P) {
        const PARTES: usize = 24;
        let en = |i: usize| {
            let t = i as f64 / PARTES as f64;
            let s = 1.0 - t;
            let (p, q, r, u) = (s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t);
            lugar((a.0 * p + b.0 * q + c.0 * r + d.0 * u, a.1 * p + b.1 * q + c.1 * r + d.1 * u))
        };
        (0..PARTES).for_each(|i| self.linea(en(i), en(i + 1)));
    }

    fn redondel(&mut self, (x, y): P, radio: f64, lugar: &dyn Fn(P) -> P) {
        self.vuelta(&|a| (x + radio * a.cos(), y + radio * a.sin()), lugar);
    }

    /// Una línea horizontal con las puntas redondas.
    fn renglon(&mut self, (desde, hasta, y): (f64, f64, f64), lugar: &dyn Fn(P) -> P) {
        let punta = |a: f64| (if a.cos() >= 0.0 { hasta } else { desde }) + GROSOR / 2.0 * a.cos();
        self.vuelta(&|a| (punta(a), y + GROSOR / 2.0 * a.sin()), lugar);
    }

    fn vuelta(&mut self, en: &dyn Fn(f64) -> P, lugar: &dyn Fn(P) -> P) {
        const PARTES: usize = 96;
        let p = |i: usize| lugar(en((i % PARTES) as f64 / PARTES as f64 * std::f64::consts::TAU));
        (0..PARTES).for_each(|i| self.linea(p(i), p(i + 1)));
    }

    fn linea(&mut self, a: P, b: P) {
        if a.1 == b.1 {
            return;
        }
        let (signo, a, b) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let avance = (b.0 - a.0) / (b.1 - a.1);
        let (arriba, abajo) = (a.1.max(0.0), b.1.min(self.alto as f64));
        let mut y = arriba;
        while y < abajo {
            let fila = y.floor();
            let hasta = (fila + 1.0).min(abajo);
            let x = |y: f64| (a.0 + (y - a.1) * avance).clamp(0.0, self.ancho as f64);
            let (x0, x1) = (x(y), x(hasta));
            self.en_fila(fila as usize, x0.min(x1), x0.max(x1), signo * (hasta - y));
            y = hasta;
        }
    }

    /// Reparte `alto` entre los píxeles que cruza la línea en esa fila.
    fn en_fila(&mut self, fila: usize, x0: f64, x1: f64, alto: f64) {
        let base = fila * (self.ancho + 2);
        self.filas = self.filas.start.min(fila)..self.filas.end.max(fila + 1);
        self.columnas = self.columnas.start.min(x0 as usize)
            ..self.columnas.end.max((x1 as usize + 2).min(self.ancho));
        let mut x = x0;
        loop {
            let columna = x.floor();
            let hasta = (columna + 1.0).min(x1);
            let parte = if x1 > x0 { alto * (hasta - x) / (x1 - x0) } else { alto };
            // Lo que le toca a este píxel; lo demás, a todos los que siguen.
            let suya = parte * (1.0 - ((x + hasta) / 2.0 - columna));
            let i = base + columna as usize;
            self.areas[i] += suya as f32;
            self.areas[i + 1] += (parte - suya) as f32;
            if hasta >= x1 {
                return;
            }
            x = hasta;
        }
    }

    fn sumar(&mut self) {
        for fila in self.filas.clone() {
            let mut suma = 0.0;
            for a in &mut self.areas[fila * (self.ancho + 2)..][self.columnas.clone()] {
                suma += *a;
                // Lo que falta para cero por el redondeo no se tiene que ver.
                *a = if suma.abs() < 0.002 { 0.0 } else { suma.abs().min(1.0) };
            }
        }
    }

    /// Después de `sumar`, cuánto cubre ese lugar.
    fn cubre(&self, i: usize) -> f32 {
        self.areas[i]
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const FONDO: [u8; 3] = [0xE3, 0xE5, 0xE9];

    fn pixel(d: &[u8], escala: f64, x: f64, y: f64) -> [u8; 3] {
        let en = |v: f64, borde: f64| ((v - borde) * escala) as usize;
        let i = (en(y, CAJA[1]) * medidas(escala).0 + en(x, CAJA[0])) * 4;
        [d[i + 2], d[i + 1], d[i]]
    }

    #[test]
    fn la_hoja_entra_desde_fuera_y_termina_siendo_el_punto() {
        let p = pose(0.0).unwrap();
        assert_eq!((p.corre.0, p.opacidad, p.hoja), (-224.0, 0.0, 1.0));
        let choque = pose(ESPERA + DURACION * 0.45).unwrap();
        assert!((choque.corre.0 - 10.0).abs() < 1e-6 && choque.opacidad == 1.0);
        let casi = pose(ESPERA + DURACION * 0.999_999).unwrap();
        assert!(casi.corre.0.abs() < 1e-3 && casi.hoja == 0.0);
        assert_eq!(pose(ESPERA + DURACION), None);
    }

    #[test]
    fn las_curvas_coinciden_con_las_de_css() {
        assert!((bezier(LINEAL, 0.3) - 0.3).abs() < 1e-6);
        assert!((bezier(SUAVE, 0.5) - 0.5).abs() < 1e-6);
        assert!(bezier(FRENADA, 0.5) > 0.6);
    }

    #[test]
    fn el_logo_tiene_sus_letras_sus_huecos_y_su_punto() {
        for escala in [0.7, 1.0, 1.37, 3.0] {
            for (oscuro, tinta) in [(false, TINTA), (true, BLANCO)] {
                let d = dibujar(&Pose::QUIETA, escala, oscuro, FONDO);
                let (w, h) = medidas(escala);
                assert_eq!(d.len(), w * h * 4);
                let ve = |x, y| pixel(&d, escala, x, y);
                // P, su palo, i, su punto, d, su palo, i.
                for (x, y) in [
                    (90.0, 42.0),
                    (14.0, 110.0),
                    (135.0, 80.0),
                    (135.0, 17.0),
                    (180.0, 80.0),
                    (274.0, 10.0),
                    (322.0, 80.0),
                ] {
                    assert_eq!(ve(x, y), tinta, "{x},{y} a {escala}");
                }
                // El hueco de la P, el de la d, entre letras y las esquinas.
                for (x, y) in
                    [(55.0, 42.0), (225.0, 80.0), (112.0, 60.0), (-15.0, -15.0), (350.0, 138.0)]
                {
                    assert_eq!(ve(x, y), FONDO, "{x},{y} a {escala}");
                }
                assert_eq!(ve(322.0, 17.0), CHISPA);
            }
        }
    }

    #[test]
    fn ningun_instante_se_sale_del_dibujo() {
        for i in 0..=100 {
            let Some(p) = pose(i as f64 / 100.0) else { break };
            let d = dibujar(&p, 1.3, false, FONDO);
            let (w, h) = medidas(1.3);
            let liso = |i: usize| d[i * 4..i * 4 + 3] == [FONDO[2], FONDO[1], FONDO[0]];
            assert!((0..w).all(|x| liso(x) && liso((h - 1) * w + x)), "cuadro {i}");
            assert!((0..h).all(|y| liso(y * w) && liso(y * w + w - 1)), "cuadro {i}");
        }
    }
}
