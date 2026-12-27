//! Mide el motor sin ventana, y opcionalmente guarda la página como BMP.
//!
//! dibujar <pdfium> <pdf> [página] [ancho alto ppp] [salida.bmp]

use pidi_nucleo::vista::{Ajuste, Area, Posicion, Puesto, encuadrar};
use pidi_nucleo::{Mapa, Motor};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: u32| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let area = Area { ancho: n(3, 1000), alto: n(4, 1000), ppp: n(5, 96) };
    let pagina = n(2, 1) as usize - 1;
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1e3;

    let t = Instant::now();
    let motor = Motor::cargar(a[0].as_ref()).unwrap();
    let cargar = ms(t);
    for vuelta in 1..=5 {
        let t = Instant::now();
        let mut d = motor.abrir(a[1].as_ref(), None).unwrap();
        let abrir = ms(t);
        let t = Instant::now();
        let hoja = d.hoja(pagina).unwrap();
        let interpretar = ms(t);
        let lugar = encuadrar(hoja, Ajuste::Legible, Posicion::Inicio, area);
        let puesto = Puesto { pagina, lugar };
        let pieza = puesto.pieza(area, (0, 0)).unwrap();
        let t = Instant::now();
        let m = d.dibujar(&puesto, &pieza, &|| false).unwrap().unwrap();
        println!(
            "{vuelta}: motor {cargar:.1} · abrir {abrir:.2} · interpretar {interpretar:.2} · dibujar {:.2} ms ({}×{})",
            ms(t),
            m.ancho,
            m.alto
        );
        if let (5, Some(salida)) = (vuelta, a.get(6)) {
            std::fs::write(salida, bmp(&m)).unwrap();
        }
    }
}

fn bmp(m: &Mapa) -> Vec<u8> {
    let mut b = b"BM".to_vec();
    for v in [
        54 + m.pixeles.len() as u32,
        0,
        54,
        40,
        m.ancho as u32,
        (m.alto as i32).wrapping_neg() as u32,
    ] {
        b.extend(v.to_le_bytes());
    }
    b.extend([1, 0, 32, 0]);
    b.extend([0; 24]);
    b.extend(&m.pixeles);
    b
}
