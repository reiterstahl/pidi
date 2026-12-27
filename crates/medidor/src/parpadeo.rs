//! Busca parpadeos: graba cada cuadro de la pantalla mientras Pidi abre, se maximiza y vuelve a su
//! tamaño, y guarda los que no se parecen a cómo queda al final. Al abrir no puede haber ninguno; al
//! cambiar de tamaño son los de la animación de Windows, y hay que mirarlos.

use crate::lectores::Lector;
use crate::medir::guardar_bmp;
use crate::pantalla::{Grabacion, grabar, ritmo};
use crate::proceso::Proceso;
use std::path::Path;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{ClientToScreen, UpdateWindow};
use windows::Win32::System::Performance::QueryPerformanceFrequency;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// Un control de texto que solo se pinta de gris.
const SS_GRAYRECT: u32 = 5;
const ESPERA: Duration = Duration::from_millis(900);
/// Menos píxeles distintos que estos no se ven: es la barra de título al tomar el foco, o el cursor.
const TOLERANCIA: usize = 40;
/// Mientras Pidi prepara el tamaño nuevo, Windows ya cambió el dibujo del botón de maximizar.
const BOTONES: usize = 500;

pub fn ejecutar(
    pidi: &Path,
    documento: &Path,
    salida: &Path,
    veces: usize,
    efecto: bool,
) -> Result<(), String> {
    let args = if efecto { "--de-fabrica --efecto" } else { "--de-fabrica" };
    std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
    let lector =
        Lector { nombre: "Pidi".into(), exe: pidi.into(), args: args.into(), aparte: false };
    tapar_escritorio();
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
        deslizar(vez, h);
        drop(proceso);
        std::thread::sleep(Duration::from_millis(300));
    }
    // Lo que pasa pocas veces solo se nota abriendo muchas.
    // Con el efecto, los intermedios son los del vuelo.
    for vez in veces + 1..=if efecto { veces } else { veces * 6 } {
        drop(abrir(format!("{vez}-abrir"))?);
        std::thread::sleep(Duration::from_millis(300));
    }
    tiempos.sort_by(f64::total_cmp);
    println!("Mediana hasta el cuadro definitivo: {:.1} ms", tiempos[tiempos.len() / 2]);
    println!("Cuadros intermedios al abrir: {total}");
    Ok(())
}

/// Graba lo que se ve en la ventana de Pidi mientras otro la usa. Un parpadeo es lo que cambia y enseguida
/// vuelve a ser lo que era. Deja `grabando` en la carpeta cuando ya se puede empezar.
pub fn mirar(salida: &Path) -> Result<(), String> {
    const RATO: Duration = Duration::from_millis(3500);
    /// Lo que tarda más en volver ya no es un parpadeo.
    const PRONTO: f64 = 1000.0;
    unsafe { _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
    let h = unsafe { FindWindowW(w!("Pidi"), None) }.map_err(|_| "Pidi no está abierto")?;
    let g = grabar(RATO, || _ = std::fs::write(salida.join("grabando"), ""));
    let r = marco(h);
    let x = r.left.clamp(0, g.ancho as i32) as usize..r.right.clamp(0, g.ancho as i32) as usize;
    let y = r.top.clamp(0, g.alto as i32) as usize..r.bottom.clamp(0, g.alto as i32) as usize;
    let mut frecuencia = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut frecuencia) };
    let ms = |t: i64| (t - g.inicio) as f64 * 1e3 / frecuencia as f64;
    let recortar = |c: &[u8]| -> Vec<u8> {
        y.clone()
            .flat_map(|y| &c[(y * g.ancho + x.start) * 4..(y * g.ancho + x.end) * 4])
            .copied()
            .collect()
    };
    let cuadros: Vec<_> = g.cuadros.iter().map(|(t, c)| (ms(*t), recortar(c))).collect();
    let mut total = 0;
    for i in 1..cuadros.len() {
        let (t, c) = &cuadros[i];
        let puntos = |c: &Vec<u8>, p: usize| [c[p * 4], c[p * 4 + 1], c[p * 4 + 2]];
        let antes: Vec<_> =
            cuadros[..i - 1].iter().rev().take_while(|a| t - a.0 < PRONTO).collect();
        let (mut cambian, mut vuelven) = (0, 0);
        for p in 0..c.len() / 4 {
            let este = puntos(c, p);
            if este != puntos(&cuadros[i - 1].1, p) {
                cambian += 1;
                vuelven += antes.iter().any(|a| puntos(&a.1, p) == este) as usize;
            }
        }
        if cambian > 0 {
            println!("{t:7.1} ms: cambian {cambian} px, vuelven {vuelven}");
            guardar_bmp(&salida.join(format!("{i:02}-{t:.0}ms.bmp")), x.len(), c)?;
        }
        total += vuelven;
    }
    println!(
        "Vuelven: {total} px en {} cuadros ({}, {} sin ver)",
        cuadros.len(),
        g.metodo,
        g.perdidos
    );
    Ok(())
}

/// Una lámina lisa detrás de Pidi: un fondo animado no cuenta como parpadeo, y lo que haya en el
/// escritorio no queda en las imágenes.
fn tapar_escritorio() {
    let (avisar, lista) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let mut r = RECT::default();
        _ = SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&raw mut r).cast()),
            Default::default(),
        );
        let h = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("STATIC"),
            None,
            WS_POPUP | WINDOW_STYLE(SS_GRAYRECT),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            None,
            None,
        )
        .expect("no se pudo tapar el escritorio");
        _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        _ = UpdateWindow(h);
        _ = avisar.send(());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
    _ = lista.recv();
    std::thread::sleep(Duration::from_millis(500));
}

/// Con la página a todo el ancho, tres pasos de la rueda: cada cuánto sale un cuadro.
fn deslizar(vez: usize, h: HWND) {
    let r = marco(h);
    // Sin los bordes, que pueden tener la sombra de otra cosa.
    let dentro =
        RECT { left: r.left + 40, top: r.top + 200, right: r.right - 40, bottom: r.bottom - 40 };
    let (x, y) = ((r.left + r.right) as isize / 2, (r.top + r.bottom) as isize / 2);
    let medio = LPARAM((y << 16) | x);
    let enviar = |msg: u32, w: usize, l: LPARAM| unsafe {
        _ = PostMessageW(Some(h), msg, WPARAM(w), l);
    };
    enviar(WM_KEYDOWN, b'2' as usize, LPARAM(0));
    std::thread::sleep(Duration::from_millis(500));
    let abajo = (-120i16 as u16 as usize) << 16;
    let pasos = ritmo(ESPERA, dentro, || (0..3).for_each(|_| enviar(WM_MOUSEWHEEL, abajo, medio)));
    // Lo que pasa después de una pausa larga ya no es del deslizamiento.
    let pasos = pasos.unwrap_or_default();
    let mut suyos: Vec<_> = pasos.iter().copied().take_while(|p| *p < 100.0).collect();
    let total: f64 = suyos.iter().sum();
    suyos.sort_by(f64::total_cmp);
    if let Some(peor) = suyos.last() {
        let (n, medio) = (suyos.len() + 1, suyos[suyos.len() / 2]);
        println!(
            "{vez}-deslizar: {n} cuadros en {total:.0} ms; mediana {medio:.1} ms, peor {peor:.1} ms"
        );
    } else {
        println!("{vez}-deslizar: sin cuadros");
    }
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
    let mut origen = POINT::default();
    unsafe { _ = ClientToScreen(h, &mut origen) };
    let titulo = origen.y.max(0) as usize;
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
        if n > TOLERANCIA && caja[3] < titulo {
            // Windows la aclara al activar la ventana, y Pidi la activa después de mostrar la página.
            print!("[{:.1} ms: barra de título] ", ms(c.0));
            hasta = hasta.or(Some(ms(c.0)));
        } else if n > TOLERANCIA {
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
