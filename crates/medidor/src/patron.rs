//! Reconoce en una captura el patrón que llevan los PDF de prueba y decide si ya se puede leer.
//!
//! Medidas en puntos, desde la esquina superior izquierda del bloque (ver tools/muestras.py):
//! un bloque magenta de 150 × 50; desde x = 160, quince barras negras de 2 puntos separadas por
//! otros 2; y debajo, con la base en y = 78, un texto en negrita de 18 puntos.

const ANCHO: f32 = 150.0;
const ALTO: f32 = 50.0;
/// Cada cuántos píxeles se busca el bloque.
const PASO: usize = 8;

/// Una captura de pantalla en BGRX.
#[derive(Clone, Copy)]
pub struct Captura<'a> {
    pub datos: &'a [u8],
    /// Bytes por fila.
    pub paso: usize,
    pub ancho: usize,
    pub alto: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patron {
    pub x: usize,
    pub y: usize,
    /// Píxeles por punto: dice con qué zoom abrió cada lector.
    pub escala: f32,
    /// Las barras se distinguen y el texto está. Una vista previa borrosa no alcanza.
    pub legible: bool,
}

impl Captura<'_> {
    fn punto(&self, x: usize, y: usize) -> [u8; 3] {
        let i = y * self.paso + x * 4;
        [self.datos[i], self.datos[i + 1], self.datos[i + 2]]
    }

    fn magenta(&self, x: usize, y: usize) -> bool {
        let [b, g, r] = self.punto(x, y);
        b > 190 && g < 90 && r > 190
    }

    fn luz(&self, x: f32, y: f32) -> Option<f32> {
        let (x, y) = (x as usize, y as usize);
        (x < self.ancho && y < self.alto).then(|| {
            let [b, g, r] = self.punto(x, y).map(f32::from);
            0.114 * b + 0.587 * g + 0.299 * r
        })
    }

    pub fn buscar(&self) -> Option<Patron> {
        for y in (PASO / 2..self.alto).step_by(PASO) {
            for x in (PASO / 2..self.ancho).step_by(PASO) {
                if self.magenta(x, y) {
                    // Si lo primero magenta que aparece no es el bloque, no hay patrón.
                    return self.medir(x, y);
                }
            }
        }
        None
    }

    /// Mide el bloque al que pertenece un punto magenta.
    fn medir(&self, x: usize, y: usize) -> Option<Patron> {
        let x0 = (0..=x).rev().take_while(|&i| self.magenta(i, y)).last()?;
        let x1 = (x..self.ancho).take_while(|&i| self.magenta(i, y)).last()?;
        let y0 = (0..=y).rev().take_while(|&i| self.magenta(x, i)).last()?;
        let y1 = (y..self.alto).take_while(|&i| self.magenta(x, i)).last()?;
        let (w, h) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
        let proporcion = (w / h) / (ANCHO / ALTO);
        if w < 40.0 || !(0.9..1.1).contains(&proporcion) {
            return None;
        }
        let mut p = Patron { x: x0, y: y0, escala: w / ANCHO, legible: false };
        p.legible = self.barras(&p) && self.texto(&p);
        Some(p)
    }

    /// Se distinguen las quince barras. Se cuentan los pasos de claro a oscuro, sin depender de la
    /// posición exacta de cada una: medio píxel de error en el bloque alcanza para correrlas.
    fn barras(&self, p: &Patron) -> bool {
        let en = |puntos: f32| p.x as f32 + puntos * p.escala;
        let y = p.y as f32 + ALTO / 2.0 * p.escala;
        let (mut barras, mut oscuro) = (0, false);
        for x in en(155.0) as usize..=en(223.0) as usize {
            match self.luz(x as f32, y) {
                Some(luz) if luz < 80.0 => {
                    barras += !oscuro as usize;
                    oscuro = true;
                }
                Some(luz) if luz > 170.0 => oscuro = false,
                Some(_) => {}
                None => return false,
            }
        }
        barras == 15
    }

    /// Donde va el total hay trazos: ni vacío ni un bloque macizo.
    fn texto(&self, p: &Patron) -> bool {
        let (ancho, alto) = ((190.0 * p.escala) as usize, (12.0 * p.escala) as usize);
        let (x0, y0) = (p.x as f32, p.y as f32 + 65.5 * p.escala);
        let (mut oscuros, mut cambios) = (0, 0);
        for j in 0..alto {
            let mut antes = false;
            for i in 0..ancho {
                let Some(luz) = self.luz(x0 + i as f32, y0 + j as f32) else { return false };
                let ahora = luz < 110.0;
                oscuros += ahora as usize;
                cambios += (ahora && !antes) as usize;
                antes = ahora;
            }
        }
        let tinta = oscuros as f32 / (ancho * alto).max(1) as f32;
        // Dieciocho caracteres: una fila cruza unos veinte trazos.
        (0.12..0.6).contains(&tinta) && cambios >= 12 * alto
    }
}
