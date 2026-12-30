use crate::lectores::{self, Lector};
use crate::pantalla::{Vigia, reloj};
use crate::parpadeo;
use crate::{equipo, proceso::Proceso};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::System::Performance::QueryPerformanceFrequency;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

const LIMITE: Duration = Duration::from_secs(10);
const PAUSA: Duration = Duration::from_millis(250);
/// Con `--detalle`, cuánto se sigue mirando después de aparecer la página.
const SEGUIR: Duration = Duration::from_secs(2);
/// Fallos seguidos que alcanzan para dejar de esperar a un lector.
const FALLOS: usize = 2;
/// Por debajo de este zoom, lo que se ve es una miniatura.
const MINIATURA: f64 = 0.4;
const CORRIDAS_MARCAS: usize = 5;

const RAPIDAS: [&str; 2] = ["factura.pdf", "escaneo.pdf"];
const TODAS: [&str; 5] =
    ["factura.pdf", "factura-sin-fuentes.pdf", "escaneo.pdf", "informe.pdf", "largo.pdf"];

const USO: &str = "Uso: medidor [--corridas 8] [--completo] [--detalle] [--documento archivo.pdf]... \
[--solo Nombre] [--cuadros] [--lector \"Nombre=C:\\ruta.exe|opciones\"]...\n\
       medidor --parpadeo [--corridas 3] [--documento archivo.pdf] [--efecto]\n\
       medidor --mirar carpeta";

#[derive(Clone, Copy, Default)]
struct Vista {
    /// Milisegundos hasta que se ve el patrón, y hasta que además se lee.
    visible: Option<f64>,
    legible: Option<f64>,
    /// 1.0 es tamaño real.
    zoom: Option<f64>,
    /// Con `--detalle`: desde cuándo ya no cambió, y memoria máxima en MB.
    definitiva: Option<f64>,
    memoria: Option<f64>,
}

struct Medida {
    lector: usize,
    documento: usize,
    corrida: usize,
    vista: Vista,
    /// Por qué no hay tiempo, si no lo hay.
    motivo: Option<String>,
}

pub fn ejecutar(args: &[String]) -> Result<(), String> {
    let carpeta = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .ok_or("no se pudo ubicar el medidor")?;
    let mut lista = lectores::encontrar(&carpeta);
    let (mut corridas, mut elegidas) = (None, false);
    let (mut completo, mut detalle, mut cuadros) = (false, false, false);
    let (mut parpadeo, mut efecto) = (false, false);
    let mut documentos: Vec<PathBuf> = Vec::new();
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let mut valor = || args.next().ok_or(format!("falta el valor de {a}\n\n{USO}"));
        match a.as_str() {
            "--corridas" => {
                let n: usize = valor()?.parse().map_err(|_| "--corridas espera un número")?;
                corridas = Some(n.max(1));
            }
            "--completo" => completo = true,
            "--detalle" => detalle = true,
            "--cuadros" => cuadros = true,
            "--parpadeo" => parpadeo = true,
            "--efecto" => efecto = true,
            "--mirar" => return parpadeo::mirar(Path::new(valor()?)),
            "--documento" => documentos.push(PathBuf::from(valor()?)),
            "--solo" => {
                let parte = valor()?;
                lista.retain(|v| v.nombre.contains(parte.as_str()));
                elegidas = true;
            }
            "--lector" => {
                let v = valor()?;
                let (nombre, exe) =
                    v.split_once('=').ok_or("--lector espera Nombre=C:\\ruta.exe")?;
                // Una ruta no puede llevar «|»: lo que sigue son opciones para el lector. Con «@Clase» se abre por
                // la asociación de Windows, como con un doble clic.
                let (exe, args) = exe.split_once('|').unwrap_or((exe, ""));
                let (nombre, exe, args) = (nombre.into(), exe.into(), args.into());
                lista.push(Lector { nombre, exe, args, aparte: false });
            }
            _ => return Err(format!("opción desconocida: {a}\n\n{USO}")),
        }
    }
    // Una corrida de más: la primera va aparte.
    let corridas = corridas.unwrap_or(if completo { 21 } else { 8 });
    if documentos.is_empty() {
        let nombres: &[&str] = if completo { &TODAS } else { &RAPIDAS };
        documentos = nombres.iter().map(|n| carpeta.join("muestras").join(n)).collect();
    }

    if parpadeo {
        unsafe {
            _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            // De ahí sale la página con el efecto.
            _ = if efecto { SetCursorPos(220, 420) } else { SetCursorPos(2, 2) }
        };
        let (pidi, salida) = (carpeta.join("pidi.exe"), carpeta.join("resultados/parpadeo"));
        return parpadeo::ejecutar(&pidi, &documentos[0], &salida, corridas.min(5), efecto);
    }

    let mut avisos = Vec::new();
    lista.retain(|l| {
        let abierto = !l.aparte && lectores::ya_abierto(&l.exe);
        if abierto {
            avisos.push(format!("{}: no se midió porque ya estaba abierto.", l.nombre));
            println!("Se omite {}: ya está abierto. Cerralo para medirlo.", l.nombre);
        }
        !abierto
    });
    if lista.is_empty() {
        return Err(format!(
            "no hay lectores para medir{}",
            if elegidas { " con ese nombre" } else { "" }
        ));
    }

    unsafe {
        _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        // Los lectores suelen abrir donde está el cursor, y se vigila la pantalla principal.
        _ = SetCursorPos(40, 40);
    }
    let mut vigia = Vigia::nuevo();
    println!(
        "Lectores: {}",
        lista.iter().map(|l| l.nombre.as_str()).collect::<Vec<_>>().join(", ")
    );
    println!("No uses el equipo mientras mide.\n");

    let salida = carpeta.join("resultados");
    std::fs::create_dir_all(&salida).map_err(|e| e.to_string())?;
    let mut medidas: Vec<Medida> = Vec::new();
    let mut seguidos = vec![0; lista.len()];
    for (d, documento) in documentos.iter().enumerate() {
        // Una lectura previa deja a todos con el archivo en la caché de Windows.
        std::fs::read(documento).map_err(|e| format!("{}: {e}", documento.display()))?;
        for corrida in 0..corridas {
            // Se rota el orden para que nadie salga siempre primero.
            for i in 0..lista.len() {
                let l = (i + corrida) % lista.len();
                if seguidos[l] >= FALLOS {
                    continue;
                }
                let guardar = cuadros.then(|| {
                    let n = format!("{}-{}-{}", nombre(documento), lista[l].nombre, corrida + 1);
                    salida.join(n)
                });
                let r = medir(&lista[l], documento, &mut vigia, detalle, guardar.as_deref());
                let (vista, motivo) = match r {
                    Ok(v) if v.legible.is_some() => (v, None),
                    Ok(v) if v.visible.is_some() => {
                        (v, Some("se vio la página, pero nunca legible".to_string()))
                    }
                    Ok(v) => (v, Some(format!("no apareció en {} s", LIMITE.as_secs()))),
                    Err(e) => (Vista::default(), Some(e)),
                };
                println!(
                    "{} · {}/{corridas} · {}: {}",
                    nombre(documento),
                    corrida + 1,
                    lista[l].nombre,
                    match (&motivo, vista.legible) {
                        (None, Some(ms)) => format!("{ms:.1} ms"),
                        (m, _) => m.clone().unwrap_or_default(),
                    }
                );
                seguidos[l] = if motivo.is_some() { seguidos[l] + 1 } else { 0 };
                if seguidos[l] == FALLOS {
                    avisos.push(format!(
                        "{}: se dejó de medir en {} tras {FALLOS} fallos seguidos.",
                        lista[l].nombre,
                        nombre(documento)
                    ));
                }
                medidas.push(Medida { lector: l, documento: d, corrida, vista, motivo });
            }
        }
    }

    let mut informe = informe(&lista, &documentos, &medidas, corridas, detalle, vigia.metodo());
    for a in &avisos {
        _ = writeln!(informe, "\n- {a}");
    }
    informe += &marcas_de_pidi(&carpeta, &documentos, &salida)?;
    println!("\n{informe}");
    guardar(&salida.join("medidas.csv"), &csv(&lista, &documentos, &medidas))?;
    guardar(&salida.join("resumen.md"), &informe)?;
    println!("Guardado en {}", salida.display());
    Ok(())
}

fn guardar(ruta: &Path, texto: &str) -> Result<(), String> {
    std::fs::write(ruta, texto).map_err(|e| format!("{}: {e}", ruta.display()))
}

/// La zona del patrón, tal como estaba en pantalla.
pub fn guardar_bmp(ruta: &Path, ancho: usize, puntos: &[u8]) -> Result<(), String> {
    let alto = puntos.len() / 4 / ancho.max(1);
    let mut b = b"BM".to_vec();
    for v in [54 + puntos.len() as u32, 0, 54, 40, ancho as u32, (alto as u32).wrapping_neg()] {
        b.extend(v.to_le_bytes());
    }
    b.extend([1, 0, 32, 0]);
    b.extend([0; 24]);
    b.extend(puntos);
    std::fs::write(ruta, b).map_err(|e| format!("{}: {e}", ruta.display()))
}

fn nombre(documento: &Path) -> String {
    documento.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

/// Abre el documento y espera a que se pueda leer.
fn medir(
    l: &Lector,
    documento: &Path,
    vigia: &mut Vigia,
    detalle: bool,
    cuadros: Option<&Path>,
) -> Result<Vista, String> {
    esperar_pantalla_limpia(vigia)?;
    std::thread::sleep(PAUSA);
    // Lo que haya cambiado en la pausa ya no cuenta.
    while matches!(vigia, Vigia::Duplicacion(_)) && vigia.mirar().is_some() {}
    let mut por_segundo = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut por_segundo) };
    let natural = unsafe { GetDpiForSystem() } as f64 / 72.0;

    let mut v = Vista::default();
    let inicio = reloj();
    let limite = Instant::now() + LIMITE;
    let proceso = Proceso::abrir(l, documento).map_err(|e| format!("no se pudo abrir: {e}"))?;
    let ms = |t: i64| (t - inicio) as f64 * 1e3 / por_segundo as f64;
    let mut ultimo = None;
    let mut vistos = Vec::new();
    while v.legible.is_none() && Instant::now() < limite {
        let Some(c) = vigia.mirar().filter(|c| c.momento >= inicio) else { continue };
        // Una miniatura no es la página: SumatraPDF las muestra en su pantalla de inicio.
        let Some(p) = c.patron.filter(|p| p.escala as f64 >= MINIATURA * natural) else { continue };
        v.visible.get_or_insert(ms(c.momento));
        if let Some(base) = cuadros {
            vistos.push((base, ms(c.momento), p, c.recorte.clone()));
        }
        if p.legible {
            v.legible = Some(ms(c.momento));
            v.zoom = Some(p.escala as f64 / natural);
            ultimo = Some((ms(c.momento), c.recorte));
        }
    }
    // Se escriben al final: guardar por el camino demoraría la medición.
    for (base, ms, p, recorte) in vistos {
        let ancho = recorte.len() / 4 / ((80.0 * p.escala) as usize).max(1);
        let estado = if p.legible { "legible" } else { "visible" };
        let ruta = format!("{}-{ms:07.1}-{estado}.bmp", base.display());
        guardar_bmp(Path::new(&ruta), ancho, &recorte)?;
    }
    if let (true, Some(mut u)) = (detalle, ultimo) {
        let limite = Instant::now() + SEGUIR;
        while Instant::now() < limite {
            if let Some(c) = vigia.mirar()
                && c.patron.is_some()
                && diferencia(&c.recorte, &u.1) > 1.0
            {
                u = (ms(c.momento), c.recorte);
            }
        }
        v.definitiva = Some(u.0);
        v.memoria = proceso.memoria();
    }
    Ok(v)
}

/// Diferencia media entre dos recortes, de 0 a 255. Si cambió el tamaño, es total.
fn diferencia(a: &[u8], b: &[u8]) -> f64 {
    if a.len() != b.len() {
        return 255.0;
    }
    let suma: u64 = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b) as u64).sum();
    suma as f64 / a.len().max(1) as f64
}

fn esperar_pantalla_limpia(vigia: &mut Vigia) -> Result<(), String> {
    let limite = Instant::now() + Duration::from_secs(5);
    // Sin cambios en pantalla no llegan cuadros: vale el último que se vio.
    let mut limpia = Instant::now();
    let mut hay = false;
    while Instant::now() < limite {
        if let Some(c) = vigia.mirar() {
            if c.patron.is_some() || hay {
                limpia = Instant::now();
            }
            hay = c.patron.is_some();
        }
        if !hay && limpia.elapsed() > Duration::from_millis(150) {
            return Ok(());
        }
    }
    Err("el documento anterior seguía en pantalla".into())
}

fn mediana(v: &[f64]) -> Option<f64> {
    (!v.is_empty()).then(|| (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0)
}

fn informe(
    lista: &[Lector],
    documentos: &[PathBuf],
    medidas: &[Medida],
    corridas: usize,
    detalle: bool,
    metodo: &str,
) -> String {
    let mut t = String::from("# Medición de apertura\n\n");
    t += &equipo::describir();
    _ = writeln!(
        t,
        "- Método: {metodo}; proceso nuevo, con el archivo en la caché de Windows\n- Corridas: {corridas}; la primera va aparte porque puede incluir cargar el programa del disco"
    );
    for l in lista {
        let v = equipo::version(&l.exe).unwrap_or_else(|| "versión desconocida".into());
        _ = writeln!(t, "- {}: {v}", l.nombre);
    }
    t += "\nMilisegundos desde que se lanza el lector hasta que la página se puede leer.\n";
    for (d, documento) in documentos.iter().enumerate() {
        _ = write!(
            t,
            "\n## {}\n\n| Lector | Mediana | P95 | Mínimo | Máximo | Primera | Zoom | Fallos |",
            nombre(documento)
        );
        t += if detalle { " Definitiva | Memoria (MB) |\n" } else { "\n" };
        t += "|---|---:|---:|---:|---:|---:|---:|---:|";
        t += if detalle { "---:|---:|\n" } else { "\n" };
        let mut filas: Vec<(f64, String)> = Vec::new();
        for (l, lector) in lista.iter().enumerate() {
            let suyas = || medidas.iter().filter(|m| m.documento == d && m.lector == l);
            let de = |que: fn(&Vista) -> Option<f64>| {
                let mut v: Vec<f64> = suyas()
                    .filter(|m| m.corrida > 0 || corridas == 1)
                    .filter_map(|m| que(&m.vista))
                    .collect();
                v.sort_by(f64::total_cmp);
                v
            };
            let n = |x: Option<f64>| x.map_or("—".into(), |x| format!("{x:.1}"));
            let ms = de(|v| v.legible);
            // Con pocas corridas sería casi el máximo: no diría nada.
            let p95 = (ms.len() >= 20).then(|| ms[(ms.len() * 95).div_ceil(100) - 1]);
            let primera = suyas().find(|m| m.corrida == 0).and_then(|m| m.vista.legible);
            let zoom =
                mediana(&de(|v| v.zoom)).map_or("—".into(), |z| format!("{:.0} %", z * 100.0));
            let mut fila = format!(
                "| {} | {} | {} | {} | {} | {} | {zoom} | {} |",
                lector.nombre,
                n(mediana(&ms)),
                n(p95),
                n(ms.first().copied()),
                n(ms.last().copied()),
                n(primera),
                match suyas().count() {
                    0 => "no se midió".into(),
                    _ => suyas().filter(|m| m.motivo.is_some()).count().to_string(),
                }
            );
            if detalle {
                let (definitiva, memoria) = (de(|v| v.definitiva), de(|v| v.memoria));
                _ = write!(fila, " {} | {} |", n(mediana(&definitiva)), n(mediana(&memoria)));
            }
            filas.push((mediana(&ms).unwrap_or(f64::MAX), fila));
        }
        filas.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, fila) in filas {
            t += &fila;
            t.push('\n');
        }
    }
    t
}

fn csv(lista: &[Lector], documentos: &[PathBuf], medidas: &[Medida]) -> String {
    let mut t = String::from(
        "documento;lector;corrida;visible_ms;legible_ms;zoom;definitiva_ms;memoria_mb;motivo\n",
    );
    let n = |x: Option<f64>| x.map_or(String::new(), |x| format!("{x:.2}"));
    for m in medidas {
        let v = &m.vista;
        _ = writeln!(
            t,
            "{};{};{};{};{};{};{};{};{}",
            nombre(&documentos[m.documento]),
            lista[m.lector].nombre,
            m.corrida + 1,
            n(v.visible),
            n(v.legible),
            n(v.zoom),
            n(v.definitiva),
            n(v.memoria),
            m.motivo.as_deref().unwrap_or_default().replace(['\n', '\r', ';'], " ")
        );
    }
    t
}

/// Pide a Pidi sus propias marcas, para saber en qué se va el tiempo.
fn marcas_de_pidi(carpeta: &Path, documentos: &[PathBuf], salida: &Path) -> Result<String, String> {
    let pidi = carpeta.join("pidi.exe");
    if !pidi.exists() || lectores::ya_abierto(&pidi) {
        return Ok(String::new());
    }
    let mut t = String::from(
        "\n## Por dentro de Pidi\n\nMediana de sus propias marcas, en ms desde que Windows creó el proceso.\n",
    );
    for documento in documentos {
        let archivo = salida.join(format!("marcas-{}.jsonl", nombre(documento)));
        _ = std::fs::remove_file(&archivo);
        for _ in 0..CORRIDAS_MARCAS {
            let mut p = std::process::Command::new(&pidi)
                .arg("--tiempos")
                .arg(&archivo)
                .arg("--salir")
                .arg("--de-fabrica")
                .arg(documento)
                .spawn()
                .map_err(|e| e.to_string())?;
            let limite = Instant::now() + LIMITE;
            while p.try_wait().map_err(|e| e.to_string())?.is_none() {
                if Instant::now() > limite {
                    _ = p.kill();
                    _ = p.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            std::thread::sleep(PAUSA);
        }
        let lineas = std::fs::read_to_string(&archivo).unwrap_or_default();
        _ = writeln!(t, "\n{}: {}", nombre(documento), resumir_marcas(&lineas));
    }
    Ok(t)
}

/// De varias líneas JSON con las mismas marcas, la mediana de cada una, en orden.
fn resumir_marcas(lineas: &str) -> String {
    let mut marcas: Vec<(String, Vec<f64>)> = Vec::new();
    for l in lineas.lines() {
        let Some((_, m)) = l.split_once("\"marcas_ms\":{") else { continue };
        for par in m.trim_end_matches('}').split(',') {
            let Some((nombre, ms)) = par.split_once(':') else { continue };
            let (nombre, Ok(ms)) = (nombre.trim_matches('"'), ms.parse()) else { continue };
            match marcas.iter_mut().find(|m| m.0 == nombre) {
                Some(m) => m.1.push(ms),
                None => marcas.push((nombre.into(), vec![ms])),
            }
        }
    }
    let mut medianas: Vec<(f64, String)> = marcas
        .into_iter()
        .filter_map(|(n, mut v)| {
            v.sort_by(f64::total_cmp);
            mediana(&v).map(|m| (m, n))
        })
        .collect();
    medianas.sort_by(|a, b| a.0.total_cmp(&b.0));
    if medianas.is_empty() {
        return "sin marcas".into();
    }
    medianas.iter().map(|(ms, n)| format!("{n} {ms:.1}")).collect::<Vec<_>>().join(" · ")
}
