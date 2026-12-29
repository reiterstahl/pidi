//! La firma dibujada a mano: los trazos, y cómo se convierten en tinta. Se guarda por dónde pasó la
//! mano y no lo que se vio: así la imagen sale nítida aunque se la haya dibujado en chico.

use esign_motor::R;
use esign_motor::aviso::preparar_imagen;
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};

/// Lo que mide el recuadro donde se dibuja, a 96 ppp. Los puntos se guardan con estas medidas.
pub const RECUADRO: (f32, f32) = (520.0, 156.0);
/// Lo que mide la imagen que se guarda, como mucho.
const IMAGEN: (f32, f32) = (1600.0, 480.0);
/// Una firma muy chica no se agranda más que esto.
const AGRANDAR: f32 = 10.0;
/// El trazo lento, que es el más grueso, y cuánto lo afina la velocidad.
const GRUESO: f32 = 1.7;
const FINO: f32 = 0.8;
/// Ninguna firma tiene tantos. Es para que dejar el botón apretado no llene la memoria.
const PUNTOS_MAXIMOS: usize = 50_000;

pub const AZUL: [u8; 3] = [0x1B, 0x3F, 0x94];
pub const NEGRO: [u8; 3] = [0x14, 0x16, 0x1C];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Punto {
    x: f32,
    y: f32,
    /// La mitad del grueso.
    r: f32,
}

impl Punto {
    fn medio(self, o: Self) -> Self {
        self.hacia(o, 0.5)
    }

    fn hacia(self, o: Self, t: f32) -> Self {
        let va = |a: f32, b: f32| a + (b - a) * t;
        Self { x: va(self.x, o.x), y: va(self.y, o.y), r: va(self.r, o.r) }
    }
}

/// Cada vez que se apoyó el lápiz.
#[derive(Clone, Debug, Default)]
pub struct Trazos {
    todos: Vec<Vec<Punto>>,
    /// En milisegundos, el último punto.
    cuando: u32,
    puntos: usize,
}

impl Trazos {
    pub fn vacio(&self) -> bool {
        self.todos.is_empty()
    }

    pub fn empezar(&mut self, (x, y): (f32, f32), cuando: u32) {
        if self.puntos < PUNTOS_MAXIMOS {
            self.todos.push(vec![Punto { x, y, r: GRUESO * 0.8 }]);
            (self.cuando, self.puntos) = (cuando, self.puntos + 1);
        }
    }

    /// Sigue el último trazo. Devuelve si se movió.
    pub fn seguir(&mut self, (x, y): (f32, f32), cuando: u32) -> bool {
        let Some(t) = self.todos.last_mut().filter(|_| self.puntos < PUNTOS_MAXIMOS) else {
            return false;
        };
        let antes = t[t.len() - 1];
        let largo = (x - antes.x).hypot(y - antes.y);
        if largo < 0.7 {
            return false;
        }
        let tardo = cuando.wrapping_sub(self.cuando).clamp(1, 1000) as f32;
        let r = (GRUESO - largo / tardo * 0.45).max(FINO);
        // De a poco: la tinta no cambia de grueso de golpe.
        t.push(Punto { x, y, r: antes.r + (r - antes.r) * 0.3 });
        (self.cuando, self.puntos) = (cuando, self.puntos + 1);
        true
    }

    pub fn deshacer(&mut self) {
        self.puntos -= self.todos.pop().map_or(0, |t| t.len());
    }

    pub fn borrar(&mut self) {
        *self = Self::default();
    }

    /// Lo último que se agregó, para dibujarlo mientras se mueve la mano.
    pub fn pintar_lo_nuevo(&self, tinta: &mut Tinta, escala: f32) {
        if let Some(t) = self.todos.last() {
            tramo(t, t.len() - 1, tinta, &|p| llevar(p, escala, (0.0, 0.0)));
        }
    }

    pub fn pintar(&self, tinta: &mut Tinta, escala: f32) {
        self.pintar_desde(tinta, escala, (0.0, 0.0));
    }

    fn pintar_desde(&self, tinta: &mut Tinta, escala: f32, origen: (f32, f32)) {
        for t in &self.todos {
            let lleva = |p| llevar(p, escala, origen);
            (0..t.len()).for_each(|n| tramo(t, n, tinta, &lleva));
            // Hasta donde se levantó el lápiz.
            if let [.., a, b] = t[..] {
                tinta.linea(lleva(a.medio(b)), lleva(b));
            }
        }
    }

    /// Solo lo dibujado, lo más grande que entre en la imagen.
    pub fn imagen(&self) -> Option<Tinta> {
        let puntos = || self.todos.iter().flatten();
        let borde = |f: fn(f32, f32) -> f32, de: fn(&Punto) -> f32| puntos().map(de).reduce(f);
        const AIRE: f32 = 4.0;
        let (x0, y0) = (borde(f32::min, |p| p.x)? - AIRE, borde(f32::min, |p| p.y)? - AIRE);
        let (x1, y1) = (borde(f32::max, |p| p.x)? + AIRE, borde(f32::max, |p| p.y)? + AIRE);
        let escala = (IMAGEN.0 / (x1 - x0)).min(IMAGEN.1 / (y1 - y0)).min(AGRANDAR);
        // El motor pide que la imagen tenga un tamaño: lo que sobra queda transparente, y lo recorta.
        let mut tinta = Tinta::nueva(IMAGEN.0 as usize, IMAGEN.1 as usize);
        self.pintar_desde(&mut tinta, escala, (x0, y0));
        Some(tinta)
    }
}

fn llevar(p: Punto, escala: f32, origen: (f32, f32)) -> Punto {
    Punto { x: (p.x - origen.0) * escala, y: (p.y - origen.1) * escala, r: p.r * escala }
}

/// Lo que se suma al llegar al punto `n`. Pasa por la mitad entre cada dos puntos, doblando en ellos:
/// así una curva es una curva y no una fila de rectas.
fn tramo(t: &[Punto], n: usize, tinta: &mut Tinta, lleva: &dyn Fn(Punto) -> Punto) {
    const PASOS: usize = 8;
    match n {
        0 => tinta.linea(lleva(t[0]), lleva(t[0])),
        1 => tinta.linea(lleva(t[0]), lleva(t[0].medio(t[1]))),
        _ => {
            let (a, b, c) = (t[n - 2].medio(t[n - 1]), t[n - 1], t[n - 1].medio(t[n]));
            let curva = |t: f32| a.hacia(b, t).hacia(b.hacia(c, t), t);
            let mut antes = a;
            for i in 1..=PASOS {
                let p = curva(i as f32 / PASOS as f32);
                tinta.linea(lleva(antes), lleva(p));
                antes = p;
            }
        }
    }
}

/// Cuánta tinta hay en cada píxel.
#[derive(Clone, Debug, PartialEq)]
pub struct Tinta {
    pub ancho: usize,
    pub alto: usize,
    pub cuanta: Vec<u8>,
}

impl Tinta {
    pub fn nueva(ancho: usize, alto: usize) -> Self {
        Self { ancho, alto, cuanta: vec![0; ancho * alto] }
    }

    /// Un trazo recto con las puntas redondas, que puede cambiar de grueso.
    fn linea(&mut self, a: Punto, b: Punto) {
        let r = a.r.max(b.r) + 1.0;
        let tope = |v: f32, hasta: usize| (v.max(0.0) as usize).min(hasta);
        let columnas = tope(a.x.min(b.x) - r, self.ancho)..tope(a.x.max(b.x) + r + 1.0, self.ancho);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let largo = dx * dx + dy * dy;
        for y in tope(a.y.min(b.y) - r, self.alto)..tope(a.y.max(b.y) + r + 1.0, self.alto) {
            for x in columnas.clone() {
                let (px, py) = (x as f32 + 0.5 - a.x, y as f32 + 0.5 - a.y);
                let t =
                    if largo > 0.0 { ((px * dx + py * dy) / largo).clamp(0.0, 1.0) } else { 0.0 };
                let lejos = (px - dx * t).hypot(py - dy * t);
                let hay = (a.r + (b.r - a.r) * t - lejos + 0.5).clamp(0.0, 1.0);
                let p = &mut self.cuanta[y * self.ancho + x];
                *p = (*p).max((hay * 255.0) as u8);
            }
        }
    }

    /// Como la guarda el motor de eSign: sin márgenes y sin fondo.
    pub fn png(&self, color: [u8; 3]) -> R<Vec<u8>> {
        let [r, g, b] = color;
        let puntos: Vec<u8> = self.cuanta.iter().flat_map(|&a| [r, g, b, a]).collect();
        let mut png = vec![];
        let (ancho, alto) = (self.ancho as u32, self.alto as u32);
        PngEncoder::new(&mut png).write_image(&puntos, ancho, alto, ExtendedColorType::Rgba8)?;
        preparar_imagen(&png)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use esign_motor::aviso::{Ajustes, FirmaPropia};

    fn firma() -> Trazos {
        let mut t = Trazos::default();
        t.empezar((100.0, 80.0), 0);
        for i in 1..60 {
            let v = i as f32;
            t.seguir((100.0 + v * 3.0, 80.0 + (v / 4.0).sin() * 25.0), i * 8);
        }
        t.empezar((90.0, 120.0), 900);
        t.seguir((300.0, 118.0), 960);
        t
    }

    #[test]
    fn la_imagen_sale_grande_y_sin_margenes() {
        let png = firma().imagen().unwrap().png(AZUL).unwrap();
        let (ancho, alto, puntos) =
            FirmaPropia::nueva(png, Ajustes::default()).unwrap().pixeles().unwrap();
        assert!(ancho > 1000 && alto > 300, "{ancho}×{alto}");
        let tinta: Vec<_> = puntos.as_chunks::<4>().0.iter().filter(|p| p[3] > 200).collect();
        // El motor oscurece apenas los bordes; adentro, el color es el que se eligió.
        let exactos = tinta.iter().filter(|p| p[..3] == AZUL).count();
        assert!(exactos > 5000 && exactos * 100 > tinta.len() * 95, "{exactos} de {}", tinta.len());
        assert!(tinta.iter().all(|p| (0..3).all(|i| p[i] <= AZUL[i])));
    }

    #[test]
    fn lo_que_se_ve_es_lo_que_queda() {
        let t = firma();
        let (mut de_a_poco, mut junto) = (Tinta::nueva(520, 156), Tinta::nueva(520, 156));
        let mut va = Trazos::default();
        for trazo in &t.todos {
            va.todos.push(vec![]);
            for p in trazo {
                va.todos.last_mut().unwrap().push(*p);
                va.pintar_lo_nuevo(&mut de_a_poco, 1.0);
            }
        }
        t.pintar(&mut junto, 1.0);
        let distintos = |a: &Tinta, b: &Tinta| {
            a.cuanta.iter().zip(&b.cuanta).filter(|(a, b)| a.abs_diff(**b) > 40).count()
        };
        // Solo falta la punta de cada trazo.
        assert!(distintos(&de_a_poco, &junto) < 400, "{}", distintos(&de_a_poco, &junto));
    }

    #[test]
    fn deshacer_borrar_y_limites() {
        let mut t = firma();
        t.deshacer();
        assert_eq!(t.todos.len(), 1);
        t.deshacer();
        t.deshacer();
        assert!(t.vacio() && t.imagen().is_none() && t.puntos == 0);
        // Un punto es un punto, y no alcanza para una firma.
        t.empezar((10.0, 10.0), 0);
        assert!(!t.seguir((10.1, 10.0), 5));
        assert!(t.imagen().unwrap().png(NEGRO).is_err());
        // Dejar el botón apretado no llena la memoria, y salirse del recuadro no rompe nada.
        for i in 0..PUNTOS_MAXIMOS as u32 * 2 {
            t.seguir((if i % 2 == 0 { -1e6 } else { 1e6 }, 0.0), i);
        }
        assert_eq!(t.puntos, PUNTOS_MAXIMOS);
        t.pintar_lo_nuevo(&mut Tinta::nueva(20, 20), 1.0);
        t.borrar();
        assert!(t.vacio());
    }
}
