//! Busca parpadeos: graba cada cuadro de la pantalla mientras Pidi abre, se maximiza y vuelve a su
//! tamaño, y guarda los que no se parecen a cómo queda al final. Al abrir no puede haber ninguno; al
//! cambiar de tamaño son los de la animación de Windows, y hay que mirarlos.

use crate::lectores::Lector;
use crate::medir::guardar_bmp;
use crate::pantalla::{Grabacion, grabar};
use crate::proceso::Proceso;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Performance::QueryPerformanceFrequency;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const ESPERA: Duration = Duration::from_millis(900);
/// Menos píxeles distintos que estos no se ven: es la barra de título al tomar el foco, o el cursor.
const TOLERANCIA: usize = 40;
/// Mientras Pidi prepara el tamaño nuevo, Windows ya cambió el dibujo del botón de maximizar.
const BOTONES: usize = 500;

pub fn ejecutar(pidi: &Path, documento: &Path, salida: &Path, veces: usize) -> Result<(), String> {
    std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
    let lector =
        Lector { nombre: "Pidi".into(), exe: pidi.into(), args: String::new(), aparte: false };
    let (mut total, mut tiempos) = (0, vec![]);
    let mut abrir = |nombre: String| -> Result<_, String> {
        let mut proceso = None;
        let g = grabar(ESPERA, || proceso = Proceso::abrir(&lector, documento).ok());
        let h = unsafe { FindWindowW(w!("Pidi"), None) }.map_err(|_| "Pidi no abrió su ventana")?;
        let (intermedios, listo) = contar(&nombre, &g, h, salida)?;
        total += intermedios;
        tiempos.push(listo);
        Ok((proceso, h))
    };
    for vez in 1..=veces {
        let (proceso, h) = abrir(format!("{vez}-abrir"))?;
        for (nombre, orden) in [("maximizar", SC_MAXIMIZE), ("restaurar", SC_RESTORE)] {
            let g = grabar(ESPERA, || unsafe {
                _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(orden as usize), LPARAM(0));
            });
            contar(&format!("{vez}-{nombre}"), &g, h, salida)?;
        }
        drop(proceso);
        std::thread::sleep(Duration::from_millis(300));
    }
    // Lo que pasa pocas veces solo se nota abriendo muchas.
    for vez in veces + 1..=veces * 6 {
        drop(abrir(format!("{vez}-abrir"))?);
        std::thread::sleep(Duration::from_millis(300));
    }
    tiempos.sort_by(f64::total_cmp);
    println!("Mediana hasta el cuadro definitivo: {:.1} ms", tiempos[tiempos.len() / 2]);
    println!("Cuadros intermedios al abrir: {total}");
    Ok(())
}

fn marco(h: HWND) -> RECT {
    let mut r = RECT::default();
    let largo = size_of::<RECT>() as u32;
    unsafe {
        let cual = DWMWA_EXTENDED_FRAME_BOUNDS;
        if DwmGetWindowAttribute(h, cual, (&raw mut r).cast(), largo).is_err() {
            _ = GetWindowRect(h, &mut r);
        }
    }
    r
}

/// Compara cada cuadro con el último, solo donde quedó la ventana. Devuelve cuántos son distintos y a
/// los cuántos milisegundos quedó como va.
fn contar(nombre: &str, g: &Grabacion, h: HWND, salida: &Path) -> Result<(usize, f64), String> {
    let r = marco(h);
    let x = r.left.clamp(0, g.ancho as i32) as usize..r.right.clamp(0, g.ancho as i32) as usize;
    let y = r.top.clamp(0, g.alto as i32) as usize..r.bottom.clamp(0, g.alto as i32) as usize;
    let fila = |y: usize| (y * g.ancho + x.start) * 4..(y * g.ancho + x.end) * 4;
    let distintos = |a: &[u8], b: &[u8]| {
        let (mut n, mut caja) = (0, [usize::MAX, usize::MAX, 0, 0]);
        for y in y.clone() {
            let (fa, fb) = (&a[fila(y)], &b[fila(y)]);
            if fa == fb {
                continue;
            }
            for (i, (p, q)) in fa.as_chunks::<4>().0.iter().zip(fb.as_chunks::<4>().0).enumerate() {
                if p[..3].iter().zip(&q[..3]).any(|(p, q)| p.abs_diff(*q) > 8) {
                    n += 1;
                    caja = [caja[0].min(i), caja[1].min(y), caja[2].max(i), caja[3].max(y)];
                }
            }
        }
        (n, caja)
    };
    let mut frecuencia = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut frecuencia) };
    let ms = |t: i64| (t - g.inicio) as f64 * 1e3 / frecuencia as f64;
    let (Some(antes), Some(final_)) = (g.cuadros.first(), g.cuadros.last()) else {
        return Err("la pantalla no dio ningún cuadro".into());
    };
    // Un cuadro igual al de antes todavía no muestra nada, y puede tener el escritorio: no se guarda.
    let utiles: Vec<_> =
        g.cuadros[1..].iter().filter(|c| distintos(&c.1, &antes.1).0 > BOTONES).collect();
    let mut intermedios = 0;
    let mut hasta = None;
    print!("{nombre}: ");
    for (i, c) in utiles.iter().enumerate() {
        let (n, caja) = distintos(&c.1, &final_.1);
        if n > TOLERANCIA {
            intermedios += 1;
            print!("[{:.1} ms: {n} px en {caja:?}] ", ms(c.0));
            hasta = None;
        } else {
            hasta = hasta.or(Some(ms(c.0)));
        }
        if n > TOLERANCIA || i + 1 == utiles.len() {
            let mut puntos = Vec::with_capacity(x.len() * y.len() * 4);
            y.clone().for_each(|y| puntos.extend(&c.1[fila(y)]));
            guardar_bmp(&salida.join(format!("{nombre}-{i:02}.bmp")), x.len(), &puntos)?;
        }
    }
    let primero = utiles.first().map_or(0.0, |c| ms(c.0));
    println!(
        "{intermedios} intermedios; cambia a los {primero:.1} ms y queda a los {:.1} ms ({}{})",
        hasta.unwrap_or(primero),
        g.metodo,
        if g.perdidos > 0 { format!(", {} sin ver", g.perdidos) } else { String::new() },
    );
    Ok((intermedios, hasta.unwrap_or(primero)))
}
