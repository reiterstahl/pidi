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

    /// Sin los píxeles que ocupa algo por encima de la página.
    pub fn sin_franja(self, alto: u32) -> Self {
        Self { alto: self.alto.saturating_sub(alto), ..self }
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
    // Un PDF defectuoso puede declarar páginas sin tamaño.
    let (hw, hh) = (hoja_ancho.max(1.0), hoja_alto.max(1.0));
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

    pub fn mover(&self, dx: i32, dy: i32) -> Posicion {
        Posicion::En((self.x + dx) as f32, (self.y + dy) as f32)
    }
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
}
