//! Dónde va la página dentro de la ventana. Todo en píxeles, salvo la hoja, que viene en puntos.

/// Aire alrededor de la hoja, en píxeles a 96 ppp.
const MARGEN: f32 = 10.0;
/// Por debajo de este zoom, el texto común de una hoja entera ya no se lee cómodo.
const LEGIBLE: f32 = 0.7;
pub const ZOOM_MINIMO: f32 = 0.05;
pub const ZOOM_MAXIMO: f32 = 32.0;
/// Escalones de los botones de zoom.
const ESCALONES: [f32; 19] = [
    0.05, 0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0,
    16.0, 32.0,
];

/// El papel más grande, en puntos: más de 300 metros. Con el zoom al máximo, las cuentas en píxeles
/// siguen entrando en sus enteros.
const MEDIDA_MAXIMA: f32 = 1e6;

/// El ancho o el alto de una hoja, según el PDF, que puede decir cualquier cosa.
pub(crate) fn medida(v: f32) -> f32 {
    if v.is_finite() { v.clamp(1.0, MEDIDA_MAXIMA) } else { 1.0 }
}

/// Lugar disponible para la página.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub ancho: u32,
    pub alto: u32,
    /// Puntos por pulgada de la pantalla: 96 es la escala normal de Windows.
    pub ppp: u32,
}

impl Area {
    fn margen(self) -> f32 {
        (MARGEN * self.ppp as f32 / 96.0).round()
    }

    /// Lo que separa una fila de la siguiente en las hojas continuas.
    pub fn entre_filas(self) -> i32 {
        self.margen() as i32
    }

    /// Sin los píxeles que ocupa algo por encima de la página.
    pub fn sin_franja(self, alto: u32) -> Self {
        Self { alto: self.alto.saturating_sub(alto), ..self }
    }

    /// Sin los que ocupa algo a su izquierda.
    pub fn sin_costado(self, ancho: u32) -> Self {
        Self { ancho: self.ancho.saturating_sub(ancho).max(1), ..self }
    }

    /// Píxeles por punto al 100 %.
    pub fn natural(self) -> f32 {
        self.ppp as f32 / 72.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ajuste {
    /// La página entera si así se lee bien; si no, todo el ancho.
    Legible,
    Pagina,
    Ancho,
    /// 1.0 es el tamaño real.
    Zoom(f32),
}

/// Qué parte de la página se ve cuando no entra completa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Posicion {
    Inicio,
    Final,
    /// Esquina superior izquierda de la página, medida en la ventana.
    En(f32, f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Encuadre {
    /// Píxeles por punto.
    pub escala: f32,
    /// Lugar y tamaño de la página completa; puede salirse de la ventana.
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

pub fn encuadrar(
    (hoja_ancho, hoja_alto): (f32, f32),
    ajuste: Ajuste,
    posicion: Posicion,
    area: Area,
) -> Encuadre {
    let (hw, hh) = (medida(hoja_ancho), medida(hoja_alto));
    let m = area.margen();
    let (w, h) = (area.ancho as f32, area.alto as f32);
    let a_lo_ancho = (w - 2.0 * m).max(1.0) / hw;
    let entera = a_lo_ancho.min((h - 2.0 * m).max(1.0) / hh);
    let n = area.natural();
    let escala = match ajuste {
        Ajuste::Legible if entera < LEGIBLE * n => a_lo_ancho,
        Ajuste::Legible | Ajuste::Pagina => entera,
        Ajuste::Ancho => a_lo_ancho,
        Ajuste::Zoom(z) => z * n,
    }
    .clamp(ZOOM_MINIMO * n, ZOOM_MAXIMO * n);
    let (ancho, alto) = ((hw * escala).round().max(1.0), (hh * escala).round().max(1.0));
    let (x, y) = match posicion {
        Posicion::Inicio => (f32::MAX, f32::MAX),
        Posicion::Final => (f32::MAX, f32::MIN),
        Posicion::En(x, y) => (x, y),
    };
    Encuadre {
        escala,
        x: ubicar(x, ancho, w, m),
        y: ubicar(y, alto, h, m),
        ancho: ancho as i32,
        alto: alto as i32,
    }
}

/// Centra lo que entra; lo que no, se mueve sin dejar más aire que el margen.
fn ubicar(pos: f32, largo: f32, lugar: f32, margen: f32) -> i32 {
    if largo + 2.0 * margen <= lugar {
        ((lugar - largo) / 2.0).round() as i32
    } else {
        pos.clamp(lugar - margen - largo, margen).round() as i32
    }
}

impl Encuadre {
    /// Parte de la página que se ve: x, y, ancho y alto en la ventana.
    pub fn visible(&self, area: Area) -> (i32, i32, usize, usize) {
        let (x0, y0) = (self.x.max(0), self.y.max(0));
        let x1 = (self.x + self.ancho).min(area.ancho as i32).max(x0);
        let y1 = (self.y + self.alto).min(area.alto as i32).max(y0);
        (x0, y0, (x1 - x0) as usize, (y1 - y0) as usize)
    }

    pub fn zoom(&self, area: Area) -> f32 {
        self.escala / area.natural()
    }

    /// Posición para que lo que está bajo `punto` siga ahí con otro zoom.
    pub fn acercar(&self, (px, py): (f32, f32), zoom: f32, area: Area) -> Posicion {
        let k = zoom * area.natural() / self.escala;
        Posicion::En(px - (px - self.x as f32) * k, py - (py - self.y as f32) * k)
    }

    /// Posición para seguir en la misma parte cuando la ventana pasa de `antes` a `ahora` y la hoja
    /// queda `k` veces más grande.
    pub fn seguir(&self, k: f32, antes: Area, ahora: Area) -> Posicion {
        // El margen no crece con la hoja: arriba del todo se sigue arriba del todo.
        let arriba = self.y == antes.entre_filas();
        let y = if arriba { ahora.entre_filas() as f32 } else { self.y as f32 * k };
        Posicion::En(self.x as f32 * k, y)
    }

    pub fn mover(&self, dx: i32, dy: i32) -> Posicion {
        Posicion::En((self.x + dx) as f32, (self.y + dy) as f32)
    }
}

/// Cómo se acomodan las hojas de un documento.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Presentacion {
    /// Una debajo de la otra, en vez de una por vez.
    pub continua: bool,
    /// De a dos, lado a lado.
    pub doble: bool,
}

/// Espacio entre dos hojas que van lado a lado, en puntos.
const ENTRE_HOJAS: f32 = 8.0;
/// Con el zoom al mínimo y hojas diminutas podrían entrar miles.
const FILAS_MAXIMAS: usize = 200;

impl Presentacion {
    /// La fila de una página se nombra por la primera de sus hojas.
    pub fn fila(self, pagina: usize) -> usize {
        if self.doble { pagina / 2 * 2 } else { pagina }
    }

    pub fn paso(self) -> usize {
        1 + self.doble as usize
    }
}

/// Dónde va una página en la ventana.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puesto {
    pub pagina: usize,
    pub lugar: Encuadre,
}

/// Todo lo que se ve, y un poco más hacia arriba y hacia abajo.
#[derive(Clone, Debug, PartialEq)]
pub struct Disposicion {
    /// La fila que se tomó como referencia, y su lugar definitivo.
    pub fila: usize,
    pub encuadre: Encuadre,
    pub filas: Vec<(usize, Encuadre)>,
    pub puestos: Vec<Puesto>,
}

/// Lo que se dibuja de más alrededor de lo visible, para que al moverse ya esté.
pub fn aire(area: Area) -> (i32, i32) {
    (area.ancho as i32 / 8, area.alto as i32 * 2 / 5)
}

/// Acomoda las hojas alrededor de `fila`. `hoja` da el tamaño de una página, si se conoce; de las
/// que no, se supone que miden lo mismo que la primera de la fila. `None` si ni esa se conoce.
pub fn disponer(
    p: Presentacion,
    paginas: usize,
    ajuste: Ajuste,
    fila: usize,
    posicion: Posicion,
    area: Area,
    hoja: &mut dyn FnMut(usize) -> Option<(f32, f32)>,
) -> Option<Disposicion> {
    let referencia = hoja(fila)?;
    // Una fila es como una hoja más ancha.
    let mut hojas = |f: usize| -> [(f32, f32); 2] {
        let a = hoja(f).unwrap_or(referencia);
        // A la última sin pareja se le deja el lugar: si no, saldría el doble de grande.
        let b = if f + 1 < paginas { hoja(f + 1).unwrap_or(a) } else { a };
        [a, b].map(|(w, h)| (medida(w), medida(h)))
    };
    let doble = p.doble && paginas > 1;
    let mut medir = |f: usize| {
        let [a, b] = hojas(f);
        if doble { (a.0 + ENTRE_HOJAS + b.0, a.1.max(b.1)) } else { a }
    };
    let mut e = encuadrar(medir(fila), ajuste, posicion, area);
    let mut filas = Vec::new();
    if p.continua {
        let m = area.entre_filas();
        let (w, h) = (area.ancho as i32, area.alto as i32);
        let corrida = e.x + e.ancho / 2 - w / 2;
        let paso = p.paso();
        let mut otra = |f: usize| {
            let mut o = encuadrar(medir(f), ajuste, Posicion::Inicio, area);
            o.x =
                ubicar((w / 2 + corrida - o.ancho / 2) as f32, o.ancho as f32, w as f32, m as f32);
            o
        };
        e.y = match posicion {
            Posicion::Inicio => m,
            Posicion::Final => h - m - e.alto,
            // Un número absurdo no debe desbordar las sumas.
            Posicion::En(_, y) => y.clamp(-1e8, 1e8).round() as i32,
        };
        let (mut arriba, mut abajo) = (Vec::new(), Vec::new());
        let aire = aire(area).1;
        // Hacia abajo hasta pasar la ventana, y si el documento termina antes, se baja todo.
        let ultima = p.fila(paginas.saturating_sub(1));
        let (mut f, mut fin) = (fila, e.y + e.alto);
        while f < ultima && fin + m < h + aire && abajo.len() < FILAS_MAXIMAS {
            f += paso;
            let o = otra(f);
            abajo.push((f, Encuadre { y: fin + m, ..o }));
            fin += m + o.alto;
        }
        let mut correr = if f == ultima { (h - m - fin).max(0) } else { 0 };
        // Hacia arriba igual, y el principio manda.
        let (mut f, mut techo) = (fila, e.y);
        while f > 0 && techo + correr - m > -aire && arriba.len() < FILAS_MAXIMAS {
            f = f.saturating_sub(paso);
            let o = otra(f);
            techo -= m + o.alto;
            arriba.push((f, Encuadre { y: techo, ..o }));
        }
        if f == 0 && techo + correr > m {
            correr = m - techo;
        }
        // Si se subió, por debajo pueden entrar más.
        let (mut f, mut fin) =
            abajo.last().map_or((fila, e.y + e.alto), |(f, o)| (*f, o.y + o.alto));
        while f < ultima && fin + correr + m < h + aire && abajo.len() < FILAS_MAXIMAS {
            f += paso;
            let o = otra(f);
            abajo.push((f, Encuadre { y: fin + m, ..o }));
            fin += m + o.alto;
        }
        // Un documento que entra entero va centrado, como una hoja sola.
        let primera = arriba.last().map_or(fila, |(f, _)| *f);
        if primera == 0 && f == ultima && fin - techo + 2 * m <= h {
            correr = (h - (fin - techo)) / 2 - techo;
        }
        filas.extend(arriba.into_iter().rev());
        filas.push((fila, e));
        filas.extend(abajo);
        filas.iter_mut().for_each(|(_, o)| o.y += correr);
        e.y += correr;
        filas.retain(|(f, o)| *f == fila || (o.y < h + aire && o.y + o.alto > -aire));
    } else {
        filas.push((fila, e));
    }
    let mut puestos = Vec::new();
    for (f, e) in &filas {
        let [a, b] = hojas(*f);
        let alto = if doble { a.1.max(b.1) } else { a.1 };
        let mut x = 0.0;
        for (i, (w, h)) in [a, b].into_iter().enumerate().take(p.paso()) {
            if f + i < paginas {
                let px = |v: f32| (v * e.escala).round() as i32;
                let lugar = Encuadre {
                    escala: e.escala,
                    x: e.x + px(x),
                    y: e.y + px((alto - h) / 2.0),
                    ancho: px(w).max(1),
                    alto: px(h).max(1),
                };
                puestos.push(Puesto { pagina: f + i, lugar });
            }
            x += w + ENTRE_HOJAS;
        }
    }
    Some(Disposicion { fila, encuadre: e, filas, puestos })
}

impl Disposicion {
    /// La fila que está en ese punto de la ventana, o la más cercana.
    pub fn fila_en(&self, y: i32) -> (usize, Encuadre) {
        let lejos = |e: &Encuadre| (e.y - y).max(y - e.y - e.alto).max(0);
        self.filas
            .iter()
            .copied()
            .min_by_key(|(_, e)| lejos(e))
            .unwrap_or((self.fila, self.encuadre))
    }

    /// Si algo no entra y se puede arrastrar.
    pub fn se_mueve(&self, area: Area) -> bool {
        let (w, h) = (area.ancho as i32, area.alto as i32);
        self.filas.iter().any(|(_, e)| e.x < 0 || e.y < 0 || e.x + e.ancho > w || e.y + e.alto > h)
    }
}

/// Un pedazo ya dibujado de una página, en píxeles desde la esquina de la página.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pieza {
    pub pagina: usize,
    pub escala: f32,
    pub x: i32,
    pub y: i32,
    pub ancho: i32,
    pub alto: i32,
}

impl Puesto {
    /// Lo que se ve de la página, más ese aire. `None` si no se ve nada.
    pub fn pieza(&self, area: Area, (ax, ay): (i32, i32)) -> Option<Pieza> {
        let l = &self.lugar;
        let (x0, y0) = ((-l.x - ax).max(0), (-l.y - ay).max(0));
        let x1 = (area.ancho as i32 + ax - l.x).min(l.ancho);
        let y1 = (area.alto as i32 + ay - l.y).min(l.alto);
        (x1 > x0 && y1 > y0).then_some(Pieza {
            pagina: self.pagina,
            escala: l.escala,
            x: x0,
            y: y0,
            ancho: x1 - x0,
            alto: y1 - y0,
        })
    }
}

impl Pieza {
    pub fn cubre(&self, o: &Pieza) -> bool {
        self.pagina == o.pagina
            && self.escala == o.escala
            && self.x <= o.x
            && self.y <= o.y
            && self.x + self.ancho >= o.x + o.ancho
            && self.y + self.alto >= o.y + o.alto
    }
}

/// Lo que falta dibujar: primero lo que se ve, después lo de alrededor. Lo de alrededor se renueva
/// cuando ya se gastó la mitad, para no dibujar en cada paso de la rueda.
pub fn faltantes(d: &Disposicion, area: Area, tengo: &[Pieza]) -> (Vec<Pieza>, Vec<Pieza>) {
    let (ax, ay) = aire(area);
    let falta =
        |p: &Puesto, aire| p.pieza(area, aire).filter(|z| !tengo.iter().any(|t| t.cubre(z)));
    let visibles: Vec<Pieza> = d.puestos.iter().filter_map(|p| falta(p, (0, 0))).collect();
    let cerca = |p: &&Puesto| falta(p, (ax / 2, ay / 2)).is_some();
    let resto = d.puestos.iter().filter(cerca).filter_map(|p| p.pieza(area, (ax, ay)));
    // Lo que ya entra completo entre lo visible no se dibuja dos veces.
    let resto = resto.filter(|z| !visibles.iter().any(|v| v.cubre(z))).collect();
    (visibles, resto)
}

/// Lo que hay que saber del papel, en puntos de la impresora.
#[derive(Clone, Copy, Debug)]
pub struct Papel {
    pub ancho: i32,
    pub alto: i32,
    /// Lo que la impresora alcanza a pintar: esquina y tamaño.
    pub util: (i32, i32, i32, i32),
    pub ppp: (i32, i32),
}

/// Dónde imprimir una hoja, desde la esquina de lo útil, y los cuartos de vuelta que lleva. Va
/// centrada y a su tamaño real; si no entra completa, se achica. Nunca se agranda.
pub fn en_papel((w, h): (f32, f32), p: Papel) -> ((i32, i32, i32, i32), i32) {
    let acostada = |a: f32, b: f32| a > b;
    let giro = (acostada(w, h) != acostada(p.ancho as f32, p.alto as f32) && w != h) as i32;
    let (w, h) = if giro == 1 { (h, w) } else { (w, h) };
    let (w, h) = (medida(w) * p.ppp.0 as f32 / 72.0, medida(h) * p.ppp.1 as f32 / 72.0);
    let (ux, uy, uw, uh) = p.util;
    let k = (uw as f32 / w).min(uh as f32 / h).min(1.0);
    let (w, h) = ((w * k).round() as i32, (h * k).round() as i32);
    let x = ((p.ancho - w) / 2 - ux).clamp(0, (uw - w).max(0));
    let y = ((p.alto - h) / 2 - uy).clamp(0, (uh - h).max(0));
    ((x, y, w, h), giro)
}

/// El escalón siguiente al zoom actual.
pub fn escalon(zoom: f32, acercar: bool) -> f32 {
    // Un ajuste casi igual a un escalón cuenta como ese escalón.
    if acercar {
        ESCALONES.into_iter().find(|&e| e > zoom * 1.01).unwrap_or(ZOOM_MAXIMO)
    } else {
        ESCALONES.into_iter().rev().find(|&e| e < zoom * 0.99).unwrap_or(ZOOM_MINIMO)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const A4: (f32, f32) = (595.0, 842.0);
    const GRANDE: Area = Area { ancho: 1200, alto: 1000, ppp: 96 };
    const CHICA: Area = Area { ancho: 1200, alto: 600, ppp: 96 };

    #[test]
    fn la_pagina_entera_queda_centrada() {
        let e = encuadrar(A4, Ajuste::Pagina, Posicion::Inicio, GRANDE);
        assert_eq!((e.y, e.alto), (10, 980));
        assert!((e.x - (1200 - e.ancho - e.x)).abs() <= 1);
        assert!((e.ancho as f32 / e.alto as f32 - 595.0 / 842.0).abs() < 0.002);
    }

    #[test]
    fn si_entera_no_se_lee_usa_el_ancho() {
        let grande = encuadrar(A4, Ajuste::Legible, Posicion::Inicio, GRANDE);
        assert_eq!(grande, encuadrar(A4, Ajuste::Pagina, Posicion::Inicio, GRANDE));
        let chica = encuadrar(A4, Ajuste::Legible, Posicion::Inicio, CHICA);
        assert_eq!((chica.x, chica.y, chica.ancho), (10, 10, 1180));
    }

    #[test]
    fn el_doble_de_ppp_da_el_doble_de_pixeles() {
        let normal = encuadrar(A4, Ajuste::Zoom(1.0), Posicion::Inicio, GRANDE);
        let fina = Area { ppp: 192, ..GRANDE };
        let doble = encuadrar(A4, Ajuste::Zoom(1.0), Posicion::Inicio, fina);
        assert!((normal.ancho - 793).abs() <= 1);
        assert!((doble.ancho - 2 * normal.ancho).abs() <= 1);
        assert_eq!(doble.zoom(fina), 1.0);
    }

    #[test]
    fn no_se_puede_empujar_la_pagina_fuera_de_la_ventana() {
        let e = encuadrar(A4, Ajuste::Zoom(2.0), Posicion::En(5e6, -5e6), GRANDE);
        assert_eq!((e.x, e.y + e.alto), (10, 990));
        let final_ = encuadrar(A4, Ajuste::Zoom(2.0), Posicion::Final, GRANDE);
        assert_eq!(final_.y, e.y);
    }

    #[test]
    fn mas_angosta_y_otra_vez_ancha_no_corre_la_hoja() {
        let angosta = GRANDE.sin_costado(264);
        let arriba = encuadrar(A4, Ajuste::Ancho, Posicion::Inicio, GRANDE);
        let mitad = encuadrar(A4, Ajuste::Ancho, arriba.mover(0, -300), GRANDE);
        for e in [arriba, mitad] {
            let k = |a: Encuadre, area| {
                encuadrar(A4, Ajuste::Ancho, Posicion::Inicio, area).escala / a.escala
            };
            let o = encuadrar(A4, Ajuste::Ancho, e.seguir(k(e, angosta), GRANDE, angosta), angosta);
            assert_eq!(o.y == 10, e.y == 10);
            let v = encuadrar(A4, Ajuste::Ancho, o.seguir(k(o, GRANDE), angosta, GRANDE), GRANDE);
            assert!((v.y - e.y).abs() <= 1 && (e != arriba || v == e), "{e:?} {v:?}");
        }
    }

    #[test]
    fn acercar_conserva_lo_que_esta_bajo_el_cursor() {
        let antes = encuadrar(A4, Ajuste::Zoom(2.0), Posicion::En(-200.0, -300.0), GRANDE);
        let p = (600.0, 400.0);
        let despues = encuadrar(A4, Ajuste::Zoom(4.0), antes.acercar(p, 4.0, GRANDE), GRANDE);
        let punto = |e: &Encuadre| (p.0 - e.x as f32) / e.escala;
        assert!((punto(&antes) - punto(&despues)).abs() < 0.5);
    }

    #[test]
    fn lo_visible_nunca_supera_la_ventana() {
        for zoom in [0.05, 1.0, 32.0] {
            let e = encuadrar(A4, Ajuste::Zoom(zoom), Posicion::Final, GRANDE);
            let (x, y, w, h) = e.visible(GRANDE);
            assert!(x >= 0 && y >= 0 && w > 0 && h > 0);
            assert!(x as usize + w <= 1200 && y as usize + h <= 1000);
        }
        let nada = Area { ancho: 0, alto: 0, ppp: 96 };
        let e = encuadrar((0.0, f32::NAN), Ajuste::Pagina, Posicion::Inicio, nada);
        assert_eq!((e.visible(nada).2, e.visible(nada).3), (0, 0));
    }

    #[test]
    fn los_escalones_avanzan_y_se_detienen() {
        assert_eq!(escalon(1.0, true), 1.1);
        assert_eq!(escalon(1.0, false), 0.9);
        assert_eq!(escalon(0.87, true), 0.9);
        assert_eq!(escalon(32.0, true), 32.0);
        assert_eq!(escalon(0.05, false), 0.05);
    }

    #[test]
    fn al_imprimir_entra_completa_y_no_se_agranda() {
        // Carta a 600 ppp, con un cuarto de pulgada que la impresora no alcanza.
        let carta =
            Papel { ancho: 5100, alto: 6600, util: (150, 150, 4800, 6300), ppp: (600, 600) };
        let ((x, y, w, h), giro) = en_papel(A4, carta);
        assert!(giro == 0 && x >= 0 && y >= 0 && x + w <= 4800 && y + h <= 6300);
        assert!(h == 6300 && (w as f32 / h as f32 - A4.0 / A4.1).abs() < 0.001);
        // Un recibo queda de su tamaño, en el medio del papel.
        let ((x, y, w, h), _) = en_papel((144.0, 288.0), carta);
        assert_eq!((w, h, x + 150, y + 150), (1200, 2400, 1950, 2100));
        // Una hoja acostada se gira para aprovechar el papel.
        let ((.., w, h), giro) = en_papel((A4.1, A4.0), carta);
        assert!(giro == 1 && h > w);
    }

    const HOJA: Presentacion = Presentacion { continua: false, doble: false };
    const CONTINUA: Presentacion = Presentacion { continua: true, doble: false };

    fn iguales(p: Presentacion, n: usize, a: Ajuste, fila: usize, pos: Posicion) -> Disposicion {
        disponer(p, n, a, fila, pos, GRANDE, &mut |_| Some(A4)).unwrap()
    }

    #[test]
    fn una_hoja_sola_queda_como_siempre() {
        for ajuste in [Ajuste::Pagina, Ajuste::Ancho, Ajuste::Zoom(3.0)] {
            for pos in [Posicion::Inicio, Posicion::Final, Posicion::En(-50.0, -70.0)] {
                let d = iguales(HOJA, 9, ajuste, 4, pos);
                let e = encuadrar(A4, ajuste, pos, GRANDE);
                assert_eq!(d.puestos, [Puesto { pagina: 4, lugar: e }]);
                // Con una sola página, continua es lo mismo.
                let c = iguales(CONTINUA, 1, ajuste, 0, pos);
                assert_eq!(c.encuadre, e, "{ajuste:?} {pos:?}");
            }
        }
    }

    #[test]
    fn continuas_van_una_debajo_de_la_otra() {
        let d = iguales(CONTINUA, 50, Ajuste::Zoom(0.5), 20, Posicion::Inicio);
        assert_eq!(d.encuadre.y, 10);
        assert!(
            d.filas.len() > 3
                && d.filas
                    .windows(2)
                    .all(|v| { v[1].0 == v[0].0 + 1 && v[1].1.y == v[0].1.y + v[0].1.alto + 10 })
        );
        // Volver a disponer desde cualquier otra fila que se ve da lo mismo.
        for (f, e) in &d.filas {
            let o =
                iguales(CONTINUA, 50, Ajuste::Zoom(0.5), *f, Posicion::En(e.x as f32, e.y as f32));
            assert_eq!(o.puestos, d.puestos, "desde {f}");
        }
    }

    #[test]
    fn el_documento_continuo_tiene_principio_y_final() {
        let z = Ajuste::Zoom(0.5);
        for fila in [0, 1, 25, 49] {
            let d = iguales(CONTINUA, 50, z, fila, Posicion::En(0.0, 1e9));
            if fila < 2 {
                assert_eq!((d.filas[0].0, d.filas[0].1.y), (0, 10), "desde {fila}");
            }
            let d = iguales(CONTINUA, 50, z, fila, Posicion::En(0.0, -1e9));
            let (f, e) = d.filas.last().unwrap();
            if fila > 47 {
                assert_eq!((*f, e.y + e.alto), (49, 990), "desde {fila}");
            }
        }
        // La última página pedida al principio queda abajo: no hay más con qué llenar.
        let d = iguales(CONTINUA, 50, z, 49, Posicion::Inicio);
        assert_eq!(d.encuadre.y + d.encuadre.alto, 990);
        // Uno corto entra entero y va centrado.
        let d = iguales(CONTINUA, 2, Ajuste::Zoom(0.3), 1, Posicion::Inicio);
        let (a, b) = (d.filas[0].1, d.filas[1].1);
        assert!((a.y - (1000 - b.y - b.alto)).abs() <= 1);
    }

    #[test]
    fn de_a_dos_lado_a_lado() {
        let doble = Presentacion { doble: true, continua: false };
        let d = iguales(doble, 7, Ajuste::Ancho, 2, Posicion::Inicio);
        let [a, b] = [d.puestos[0], d.puestos[1]];
        assert_eq!((a.pagina, b.pagina, a.lugar.y), (2, 3, b.lugar.y));
        assert!(b.lugar.x > a.lugar.x + a.lugar.ancho);
        assert_eq!((a.lugar.x, b.lugar.x + b.lugar.ancho), (10, 1190));
        // La última, sin pareja, mide lo mismo que las demás.
        let sola = iguales(doble, 7, Ajuste::Ancho, 6, Posicion::Inicio);
        assert_eq!((sola.puestos.len(), sola.puestos[0].lugar), (1, a.lugar));
        assert_eq!((doble.fila(3), doble.fila(4)), (2, 4));
    }

    #[test]
    fn con_lo_dibujado_alrededor_no_falta_nada_al_moverse_un_poco() {
        let ver = |y| iguales(CONTINUA, 50, Ajuste::Ancho, 5, Posicion::En(10.0, y));
        let (visibles, resto) = faltantes(&ver(-300.0), GRANDE, &[]);
        assert!(!visibles.is_empty() && !resto.is_empty());
        for y in [-300.0, -200.0, -420.0] {
            assert_eq!(faltantes(&ver(y), GRANDE, &resto), (vec![], vec![]), "{y}");
        }
        let (visibles, mas) = faltantes(&ver(-600.0), GRANDE, &resto);
        assert!(visibles.is_empty() && !mas.is_empty());
        // Una hoja que se ve completa se dibuja una sola vez.
        let (visibles, resto) =
            faltantes(&iguales(HOJA, 9, Ajuste::Pagina, 0, Posicion::Inicio), GRANDE, &[]);
        assert_eq!((visibles.len(), resto.len()), (1, 0));
    }
}
