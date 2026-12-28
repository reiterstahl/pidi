//! El motor detrás de una tubería. Acá es un hilo, para probar lo que se dicen; el proceso de verdad y
//! su encierro se prueban en Windows. Antes: tools/pdfium.sh

use pidi_nucleo::aislado::{Aislado, Encierro, Pizarra, Proceso, servir};
use pidi_nucleo::complemento::Edicion;
use pidi_nucleo::papel::{Dibujo, Marco, Trazo};
use pidi_nucleo::vista::{Ajuste, Area, Papel, Posicion, Presentacion};
use pidi_nucleo::{
    Apertura, Fallo, Impresion, Impresora, Mapa, Pedido, Respuesta, Salida, Trabajador,
};
use std::fs::File;
use std::io::{self, PipeReader, PipeWriter, Read, Write, pipe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Chica a propósito: cada página tiene que pasar en varios trozos.
const PIZARRA: usize = 300_000;

fn raiz() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn pdfium() -> PathBuf {
    raiz().join(if cfg!(windows) {
        "terceros/pdfium/win-x64/bin/pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "terceros/pdfium/mac-arm64/lib/libpdfium.dylib"
    } else {
        "terceros/pdfium/linux-x64/lib/libpdfium.so"
    })
}

fn muestra(nombre: &str) -> PathBuf {
    raiz().join("muestras").join(nombre)
}

/// La punta de la ventana. Terminar el motor es cortarla.
#[derive(Clone)]
struct Cortable(Arc<Mutex<Option<PipeWriter>>>);

impl Write for Cortable {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().as_mut().ok_or(io::ErrorKind::BrokenPipe)?.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Un motor que es un hilo: `f` hace lo que haría el proceso.
fn crear(f: impl FnOnce(PipeReader, PipeWriter, Pizarra, Prestados) + Send + 'static) -> Proceso {
    let (lee_motor, escribe_ventana) = pipe().unwrap();
    let (lee_ventana, escribe_motor) = pipe().unwrap();
    let memoria = Arc::new(Memoria(Box::leak(vec![0u8; PIZARRA].into_boxed_slice()).as_mut_ptr()));
    // SAFETY: la memoria vive hasta que nadie la tiene.
    let pizarra = |m: &Arc<Memoria>| unsafe { Pizarra::nueva(m.0, PIZARRA, Box::new(m.clone())) };
    let prestados = Prestados::default();
    let (suya, suyos) = (pizarra(&memoria), prestados.clone());
    std::thread::spawn(move || f(lee_motor, escribe_motor, suya, suyos));
    let ordenes = Cortable(Arc::new(Mutex::new(Some(escribe_ventana))));
    let corte = ordenes.clone();
    Proceso {
        ordenes: Box::new(ordenes),
        dichos: Box::new(lee_ventana),
        pizarra: pizarra(&memoria),
        prestar: Box::new(move |f| {
            let mut p = prestados.0.lock().unwrap();
            p.push(Some(f.try_clone()?));
            Ok(p.len() as u64 - 1)
        }),
        terminar: Box::new(move || _ = corte.0.lock().unwrap().take()),
    }
}

struct Memoria(*mut u8);
unsafe impl Send for Memoria {}
unsafe impl Sync for Memoria {}
impl Drop for Memoria {
    fn drop(&mut self) {
        // SAFETY: sale de un `Box` de ese largo, y ya no la usa nadie.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(self.0, PIZARRA)) });
    }
}

#[derive(Clone, Default)]
struct Prestados(Arc<Mutex<Vec<Option<File>>>>);

impl Prestados {
    fn tomar(&self, n: u64) -> File {
        self.0.lock().unwrap()[n as usize].take().unwrap()
    }
}

/// PDFium de verdad. Devuelve también cuántos motores se crearon.
fn aislado() -> (Aislado, Receiver<Respuesta>, Arc<AtomicUsize>) {
    let (tx, rx) = mpsc::channel();
    let creados = Arc::new(AtomicUsize::new(0));
    let cuenta = creados.clone();
    let otro = move |_| {
        cuenta.fetch_add(1, Ordering::SeqCst);
        Ok(crear(|lee, escribe, pizarra, p| {
            servir(lee, escribe, pizarra, pdfium(), move |n| p.tomar(n))
        }))
    };
    (Aislado::nuevo(otro, move |r| _ = tx.send(r)), rx, creados)
}

fn pedido(pagina: usize) -> Pedido {
    Pedido {
        pagina,
        presentacion: Presentacion::default(),
        ajuste: Ajuste::Pagina,
        posicion: Posicion::Inicio,
        area: Area { ancho: 900, alto: 900, ppp: 96 },
        franja: 0,
        tengo: vec![],
        alrededor: false,
    }
}

fn hasta<T>(rx: &Receiver<Respuesta>, que: &str, f: impl Fn(Respuesta) -> Option<T>) -> T {
    let plazo = Instant::now() + Duration::from_secs(20);
    loop {
        let r = rx.recv_timeout(plazo.saturating_duration_since(Instant::now()));
        let r = r.unwrap_or_else(|_| panic!("{que}: no contestó"));
        if let Some(t) = f(r) {
            return t;
        }
    }
}

fn mapa(rx: &Receiver<Respuesta>, turno: u64, que: &str) -> Mapa {
    hasta(rx, que, |r| match r {
        Respuesta::Pagina { turno: t, mapa, .. } if t == turno => Some(mapa.expect("sin mapa")),
        Respuesta::Fallo { turno: t, fallo } if t == turno => panic!("{que}: {fallo:?}"),
        _ => None,
    })
}

#[test]
fn se_ve_igual_que_sin_aislar() {
    let nombres = ["factura.pdf", "formulario.pdf", "tamanos.pdf"];
    let directos: Vec<Mapa> = {
        let (tx, rx) = mpsc::channel();
        let t = Trabajador::nuevo(pdfium(), move |r| _ = tx.send(r));
        let uno = |n: &&str| mapa(&rx, t.abrir(muestra(n), pedido(0)), n);
        nombres.iter().map(uno).collect()
    };
    let (t, rx, creados) = aislado();
    for (n, directo) in nombres.iter().zip(&directos) {
        let m = mapa(&rx, t.abrir(muestra(n), pedido(0)), n);
        assert_eq!(
            (m.x, m.y, m.ancho, m.alto),
            (directo.x, directo.y, directo.ancho, directo.alto)
        );
        assert!(m.pixeles.len() > PIZARRA, "{n}: entró en un solo trozo");
        assert!(m.pixeles == directo.pixeles, "{n}: se ve distinto");
    }
    // Uno para cada documento.
    assert_eq!(creados.load(Ordering::SeqCst), nombres.len());
}

#[test]
fn hace_todo_lo_demas() {
    let (t, rx, _) = aislado();
    let turno = t.abrir(muestra("largo.pdf"), pedido(0));
    let paginas = hasta(&rx, "abrir", |r| match r {
        Respuesta::Abierto { paginas, edicion, .. } => {
            assert_eq!(edicion.largo(), muestra("largo.pdf").metadata().unwrap().len());
            Some(paginas)
        }
        _ => None,
    });
    mapa(&rx, turno, "la primera");
    // De una ráfaga, la última.
    let turno = (1..paginas.min(30)).map(|n| t.pedir(pedido(n))).last().unwrap();
    mapa(&rx, turno, "la última");
    t.textos([0]);
    let largo = hasta(&rx, "texto", |r| match r {
        Respuesta::Texto { pagina: 0, texto, .. } => Some(texto.largo()),
        _ => None,
    });
    assert!(largo > 0);
    t.copiar((0, 0)..(0, largo));
    let copiado = hasta(&rx, "copiar", |r| match r {
        Respuesta::Copia { texto, .. } => texto,
        _ => None,
    });
    let palabra = copiado.split_whitespace().max_by_key(|p| p.len()).unwrap();
    t.buscar(5, palabra, 0);
    let veces = std::cell::Cell::new(0);
    hasta(&rx, "buscar", |r| match r {
        Respuesta::Hallado { busqueda: 5, letras, fin, .. } => {
            veces.set(veces.get() + letras.len());
            fin.map(|f| assert!(f.hay_texto))
        }
        _ => None,
    });
    assert!(veces.get() > 0, "no encontró «{palabra}»");
}

#[test]
fn cada_problema_sigue_teniendo_su_nombre() {
    let (t, rx, _) = aislado();
    let fallo = |ruta: PathBuf| {
        let turno = t.abrir(ruta, pedido(0));
        hasta(&rx, "fallar", |r| match r {
            Respuesta::Fallo { turno: n, fallo } if n == turno => Some(fallo),
            _ => None,
        })
    };
    assert_eq!(fallo(muestra("no-existe.pdf")), Fallo::NoExiste);
    assert_eq!(fallo(muestra("protegido.pdf")), Fallo::Protegido);
    assert_eq!(fallo(raiz().join("Cargo.toml")), Fallo::Danado);
    let documento =
        pidi_nucleo::Apertura { ruta: muestra("protegido.pdf"), clave: Some("pidi".into()) };
    mapa(&rx, t.abrir(documento, pedido(0)), "con contraseña");
}

/// Lo que mandaría un motor tomado por un documento.
fn trama(b: &[u8]) -> Vec<u8> {
    [&(b.len() as u32).to_le_bytes()[..], b].concat()
}

const CARGADO: [u8; 2] = [0, 0];

fn abierto(turno: u64, paginas: u64) -> Vec<u8> {
    trama(&[&[1][..], &turno.to_le_bytes(), &paginas.to_le_bytes(), &[0, 1, 1]].concat())
}

fn pagina(turno: u64, numero: u64, ancho: i32, alto: i32) -> Vec<u8> {
    let lugar = [1f32.to_bits() as i32, 0, 0, ancho, alto].map(i32::to_le_bytes).concat();
    trama(&[&[3][..], &turno.to_le_bytes(), &numero.to_le_bytes(), &lugar, &[1]].concat())
}

fn trozo(largo: u64) -> Vec<u8> {
    trama(&[&[4][..], &largo.to_le_bytes()].concat())
}

#[test]
fn un_motor_tomado_no_engana_ni_deja_esperando() {
    let copia = |turno: u64| trama(&[&[8][..], &turno.to_le_bytes(), &[0]].concat());
    let casos: Vec<(&str, Vec<u8>)> = vec![
        ("se calla y se va", vec![]),
        ("basura", vec![7; 5000]),
        ("un mensaje enorme", vec![0xFF; 16]),
        ("cero páginas", abierto(1, 0)),
        ("demasiadas páginas", abierto(1, u64::MAX)),
        ("un turno que nadie pidió", [abierto(1, 3), copia(999)].concat()),
        ("una página que no hay", [abierto(1, 3), pagina(1, 3, 10, 10)].concat()),
        ("una página antes de abrir", pagina(1, 0, 10, 10)),
        ("medidas negativas", [abierto(1, 3), pagina(1, 0, -10, 10)].concat()),
        ("medidas enormes", [abierto(1, 3), pagina(1, 0, i32::MAX, i32::MAX)].concat()),
        ("un trozo de más", [abierto(1, 3), pagina(1, 0, 10, 10), trozo(401)].concat()),
        ("un trozo que no entra", [abierto(1, 3), pagina(1, 0, 900, 900), trozo(300_001)].concat()),
        ("un trozo vacío", [abierto(1, 3), pagina(1, 0, 10, 10), trozo(0)].concat()),
        ("un trozo suelto", [abierto(1, 3), trozo(4)].concat()),
    ];
    for (nombre, dice) in casos {
        let (tx, rx) = mpsc::channel();
        let dice = Mutex::new(Some(dice));
        let otro = move |_| {
            let dice = dice.lock().unwrap().take();
            Ok(crear(move |mut lee, mut escribe, pizarra, p| match dice {
                Some(dice) => {
                    _ = escribe.write_all(&trama(&CARGADO));
                    // Espera el pedido, y miente.
                    _ = lee.read(&mut [0; 4]);
                    _ = escribe.write_all(&dice);
                }
                None => servir(lee, escribe, pizarra, pdfium(), move |n| p.tomar(n)),
            }))
        };
        let t = Aislado::nuevo(otro, move |r| _ = tx.send(r));
        let turno = t.abrir(muestra("factura.pdf"), pedido(0));
        let fallo = hasta(&rx, nombre, |r| match r {
            Respuesta::Fallo { turno: n, fallo } if n == turno => Some(fallo),
            Respuesta::Pagina { .. } | Respuesta::Copia { .. } => panic!("{nombre}: le creyó"),
            _ => None,
        });
        assert_eq!(fallo, Fallo::Danado, "{nombre}");
        // Seguir pidiéndole tampoco deja esperando.
        let turno = t.pedir(pedido(1));
        hasta(&rx, nombre, |r| {
            matches!(r, Respuesta::Fallo { turno: n, .. } if n == turno).then_some(())
        });
        mapa(&rx, t.abrir(muestra("factura.pdf"), pedido(0)), nombre);
    }
}

#[test]
fn uno_que_no_contesta_no_demora_al_siguiente() {
    let (tx, rx) = mpsc::channel();
    let primero = Mutex::new(true);
    let otro = move |_| {
        let mudo = std::mem::replace(&mut *primero.lock().unwrap(), false);
        Ok(crear(move |lee, mut escribe, pizarra, p| {
            if mudo {
                _ = escribe.write_all(&trama(&CARGADO));
                // Ni lee ni contesta, hasta que lo terminen.
                std::thread::sleep(Duration::from_secs(60));
                drop(lee);
            } else {
                servir(lee, escribe, pizarra, pdfium(), move |n| p.tomar(n));
            }
        }))
    };
    let t = Aislado::nuevo(otro, move |r| _ = tx.send(r));
    t.abrir(muestra("largo.pdf"), pedido(0));
    std::thread::sleep(Duration::from_millis(200));
    let antes = Instant::now();
    mapa(&rx, t.abrir(muestra("factura.pdf"), pedido(0)), "el siguiente");
    assert!(antes.elapsed() < Duration::from_secs(10));
}

#[test]
fn si_no_se_puede_encerrar_abre_igual() {
    // No se crea; o se crea, pero desde adentro no puede leer PDFium.
    for se_crea in [false, true] {
        let (tx, rx) = mpsc::channel();
        let otro = move |e| match (e, se_crea) {
            (Encierro::Completo, false) => Err(io::ErrorKind::Unsupported.into()),
            (e, _) => Ok(crear(move |lee, escribe, pizarra, p| {
                let donde = if e == Encierro::Completo { "no-existe".into() } else { pdfium() };
                servir(lee, escribe, pizarra, donde, move |n| p.tomar(n));
            })),
        };
        let t = Aislado::nuevo(otro, move |r| _ = tx.send(r));
        mapa(&rx, t.abrir(muestra("factura.pdf"), pedido(0)), "sin encierro");
    }
    // Y si no hay forma, lo dice.
    let (tx, rx) = mpsc::channel();
    let nunca = |_| Err(io::Error::other("sin motor"));
    let t = Aislado::nuevo(nunca, move |r| _ = tx.send(r));
    let turno = t.abrir(muestra("factura.pdf"), pedido(0));
    let fallo = hasta(&rx, "sin motor", |r| match r {
        Respuesta::Fallo { turno: n, fallo } if n == turno => Some(fallo),
        _ => None,
    });
    assert_eq!(fallo, Fallo::Motor("sin motor".into()));
}

/// Una impresora que no imprime: anota qué hojas le llegaron, y cómo terminó.
struct DePapel(mpsc::Sender<Sale>, bool);

#[derive(Debug, PartialEq)]
enum Sale {
    /// Dónde, y si trae algo oscuro.
    Hoja(Marco, bool),
    Fin(bool),
}

impl Impresora for DePapel {
    fn papel(&self) -> Papel {
        Papel { ancho: 1240, alto: 1754, util: (20, 20, 1200, 1714), ppp: (150, 150) }
    }
    fn hoja(&mut self, dibujo: &Dibujo, lugar: Marco) -> bool {
        assert!(!self.1, "a propósito: tiene que hacer caer al hilo");
        let mut escrita = false;
        let entera = dibujo.recorrer(lugar, &mut |t| {
            escrita |= match t {
                Trazo::Imagen { que, .. } => que.datos.iter().any(|b| *b < 100),
                _ => true,
            }
        });
        self.0.send(Sale::Hoja(lugar, escrita)).unwrap();
        entera
    }
    fn cerrar(self: Box<Self>, bien: bool) {
        _ = self.0.send(Sale::Fin(bien));
    }
}

/// Lo que llegó a la impresora, y lo que se le dice a la persona.
fn imprimir(
    (t, rx): (&Aislado, &Receiver<Respuesta>),
    documento: impl Into<Apertura>,
    edicion: Option<Edicion>,
    paginas: &[usize],
    cae: bool,
) -> (Vec<Sale>, Salida) {
    let (tx, papel) = mpsc::channel();
    let documento = documento.into();
    let edicion = edicion.unwrap_or_else(|| Edicion::de(&documento.ruta.metadata().unwrap()));
    let impresora = Box::new(DePapel(tx, cae));
    t.imprimir(Impresion { documento, edicion, paginas: paginas.into(), impresora });
    t.esperar_impresiones();
    let como = |r| if let Respuesta::Impresa { como } = r { Some(como) } else { None };
    (papel.try_iter().collect(), hasta(rx, "imprimir", como))
}

#[test]
fn imprime_con_un_motor_aparte() {
    // Acá los motores comparten el proceso, y PDFium va de a uno: el primero, que es para leer, no lo
    // carga. Leer mientras se imprime se prueba en Windows.
    let (tx, rx) = mpsc::channel();
    let creados = Arc::new(AtomicUsize::new(0));
    let cuenta = creados.clone();
    let otro = move |_| {
        let primero = cuenta.fetch_add(1, Ordering::SeqCst) == 0;
        Ok(crear(move |mut lee, escribe, pizarra, p| match primero {
            true => _ = lee.read(&mut [0; 4]),
            false => servir(lee, escribe, pizarra, pdfium(), move |n| p.tomar(n)),
        }))
    };
    let t = Aislado::nuevo(otro, move |r| _ = tx.send(r));
    while creados.load(Ordering::SeqCst) == 0 {
        std::thread::yield_now();
    }
    let a = (&t, &rx);
    let (hojas, como) = imprimir(a, muestra("tamanos.pdf"), None, &[0, 2, 0], false);
    assert_eq!((hojas.len(), como), (4, Salida::Bien));
    let escrita = |s: &Sale| matches!(s, Sale::Hoja(m, true) if m.x >= 0 && m.ancho <= 1200);
    assert!(hojas[..3].iter().all(escrita), "{hojas:?}");
    assert_eq!((&hojas[0], &hojas[3]), (&hojas[2], &Sale::Fin(true)));
    let documento = Apertura { ruta: muestra("protegido.pdf"), clave: Some("pidi".into()) };
    assert_eq!(imprimir(a, documento, None, &[0], false).1, Salida::Bien);
    // Uno para cada impresión.
    assert_eq!(creados.load(Ordering::SeqCst), 3);

    let nada = (vec![Sale::Fin(false)], Salida::Mal);
    assert_eq!(imprimir(a, muestra("protegido.pdf"), None, &[0], false), nada, "sin contraseña");
    assert_eq!(imprimir(a, muestra("danado.pdf"), None, &[0], false), nada);
    assert_eq!(imprimir(a, muestra("factura.pdf"), None, &[99], false), nada);
    let otra = Edicion::de(&muestra("largo.pdf").metadata().unwrap());
    let cambio = (vec![Sale::Fin(false)], Salida::Cambio);
    assert_eq!(imprimir(a, muestra("factura.pdf"), Some(otra), &[0], false), cambio);
    // Si la impresora hace caer al hilo, la siguiente sale igual.
    assert_eq!(imprimir(a, muestra("factura.pdf"), None, &[0], true), nada);
    assert_eq!(imprimir(a, muestra("factura.pdf"), None, &[0], false).1, Salida::Bien);
}

fn hoja(numero: u64, ancho: i32, alto: i32, trazos: Option<u64>) -> Vec<u8> {
    let medida = [595f32, 842.0].map(f32::to_le_bytes).concat();
    let lado = [ancho, alto].map(i32::to_le_bytes).concat();
    let mut b = [&[11][..], &1u64.to_le_bytes(), &numero.to_le_bytes(), &medida, &lado].concat();
    b.push(trazos.is_some() as u8);
    trazos.iter().for_each(|n| b.extend(n.to_le_bytes()));
    trama(&b)
}

#[test]
fn un_motor_tomado_no_llega_a_la_impresora() {
    let casos: Vec<(&str, Vec<u8>)> = vec![
        ("se va", vec![]),
        ("basura", vec![9; 5000]),
        ("otra página", hoja(1, 10, 10, None)),
        ("más grande que su lugar", hoja(0, 1201, 10, None)),
        ("medidas negativas", hoja(0, -10, -10, None)),
        ("nada", hoja(0, 0, 0, None)),
        ("trazos enormes", hoja(0, 10, 10, Some(u64::MAX))),
        // La pizarra está en cero, y eso no es un metarchivo.
        ("trazos que no son", [hoja(0, 10, 10, Some(400)), trozo(400)].concat()),
        ("sin trazos", hoja(0, 10, 10, Some(0))),
        ("un trozo de más", [hoja(0, 10, 10, None), trozo(401)].concat()),
        ("otra cosa", pagina(1, 0, 10, 10)),
    ];
    for (nombre, dice) in casos {
        let (tx, rx) = mpsc::channel();
        let otro = move |_| {
            let dice = dice.clone();
            Ok(crear(move |mut lee, mut escribe, _pizarra, _| {
                _ = escribe.write_all(&[trama(&CARGADO), abierto(1, 3)].concat());
                // Espera el pedido, y miente.
                _ = lee.read(&mut [0; 4]);
                _ = escribe.write_all(&dice);
            }))
        };
        let t = Aislado::nuevo(otro, move |r| _ = tx.send(r));
        let sale = imprimir((&t, &rx), muestra("factura.pdf"), None, &[0], false);
        assert_eq!(sale, (vec![Sale::Fin(false)], Salida::Mal), "{nombre}");
    }
}
