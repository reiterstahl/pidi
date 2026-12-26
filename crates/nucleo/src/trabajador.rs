//! El hilo dueño de PDFium. La ventana le deja pedidos y sigue; las respuestas llegan solas.
//!
//! No hay cola: se guarda una apertura y una página, y lo nuevo reemplaza a lo que todavía no
//! empezó. Un dibujo que ya empezó se abandona en cuanto PDFium pregunta si hay que seguir.

use crate::firmas::Firma;
use crate::motor::{Documento, Fallo, Mapa, Motor};
use crate::tiempos::marcar;
use crate::vista::{Ajuste, Area, Encuadre, Pieza, Posicion, Presentacion, disponer, faltantes};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// De cuántas páginas para cada lado se informa el tamaño.
const CERCA: usize = 24;

/// Qué mostrar. El hilo conoce el tamaño de cada hoja y decide dónde va cada una.
#[derive(Clone, Debug, PartialEq)]
pub struct Pedido {
    pub pagina: usize,
    pub presentacion: Presentacion,
    pub ajuste: Ajuste,
    pub posicion: Posicion,
    /// Lo que hay debajo de la barra.
    pub area: Area,
    /// Cuánto de ese alto ocupa la franja de la firma, si el documento trae una.
    pub franja: u32,
    /// Lo que ya está dibujado y no hace falta repetir.
    pub tengo: Vec<Pieza>,
    /// Si conviene dibujar también lo que rodea a lo visible.
    pub alrededor: bool,
}

impl Pedido {
    fn area_libre(&self, firmado: bool) -> Area {
        self.area.sin_franja(if firmado { self.franja } else { 0 })
    }

    /// Si lo que se dibuja para un pedido anterior también sirve para este.
    fn aprovecha(&self, anterior: &Pedido, pagina: usize) -> bool {
        (self.ajuste, self.presentacion, self.area)
            == (anterior.ajuste, anterior.presentacion, anterior.area)
            && self.pagina.abs_diff(pagina) <= if self.presentacion.continua { 3 } else { 1 }
    }
}

/// Páginas que esperan para salir por una impresora.
pub struct Impresion {
    /// Se abre aparte: así se puede pasar a otro documento mientras sale.
    pub ruta: PathBuf,
    pub paginas: Vec<usize>,
    pub impresora: Box<dyn Impresora>,
}

/// Lo que cada sistema hace con su impresora.
pub trait Impresora: Send {
    /// Empieza una hoja para una página de ese tamaño. Devuelve dónde dibujarla y con qué giro.
    fn empezar(&mut self, hoja: (f32, f32)) -> Option<Hoja>;
    fn terminar(&mut self) -> bool;
    /// Entrega el trabajo o, si algo salió mal, lo descarta.
    fn cerrar(self: Box<Self>, bien: bool);
}

pub struct Hoja {
    pub dc: *mut c_void,
    pub lugar: (i32, i32, i32, i32),
    pub giro: i32,
}

pub enum Respuesta {
    Abierto {
        turno: u64,
        paginas: usize,
        firmado: bool,
        imprimible: bool,
    },
    /// Dónde va la página pedida, y cuánto miden las que tiene cerca.
    Lugar {
        turno: u64,
        fila: usize,
        encuadre: Encuadre,
        hojas: Vec<(usize, (f32, f32))>,
    },
    /// Una pieza ya dibujada. Sin mapa, si la página no se pudo mostrar.
    Pagina {
        turno: u64,
        pieza: Pieza,
        mapa: Option<Mapa>,
    },
    /// Después de la primera página: comprobar las firmas no la demora.
    Firmas {
        turno: u64,
        firmas: Vec<Firma>,
        archivo: std::io::Result<std::fs::File>,
    },
    Fallo {
        turno: u64,
        fallo: Fallo,
    },
    /// Terminó una impresión.
    Impresa {
        bien: bool,
    },
}

impl Respuesta {
    pub fn turno(&self) -> u64 {
        match self {
            Self::Abierto { turno, .. }
            | Self::Lugar { turno, .. }
            | Self::Pagina { turno, .. }
            | Self::Firmas { turno, .. }
            | Self::Fallo { turno, .. } => *turno,
            Self::Impresa { .. } => u64::MAX,
        }
    }
}

#[derive(Default)]
struct Pendiente {
    abrir: Option<PathBuf>,
    pintar: Option<Pedido>,
    imprimir: VecDeque<Impresion>,
    /// Contando la que está saliendo.
    impresiones: usize,
    fin: bool,
}

#[derive(Default)]
struct Mesa {
    pendiente: Mutex<Pendiente>,
    hay: Condvar,
    /// El último pedido. Todo lo que tenga un número menor ya no interesa.
    turno: AtomicU64,
}

pub struct Trabajador {
    mesa: Arc<Mesa>,
    hilo: Option<std::thread::JoinHandle<()>>,
}

impl Trabajador {
    /// Empieza a cargar PDFium de inmediato. `avisar` se llama desde el otro hilo.
    pub fn nuevo(pdfium: PathBuf, avisar: impl Fn(Respuesta) + Send + 'static) -> Self {
        let mesa = Arc::new(Mesa::default());
        let suya = mesa.clone();
        let hilo = std::thread::Builder::new()
            .name("pdfium".into())
            // Los PDF pueden anidar formas muy adentro.
            .stack_size(8 << 20)
            .spawn(move || trabajar(&suya, pdfium, avisar))
            .expect("no se pudo crear el hilo de PDFium");
        Self { mesa, hilo: Some(hilo) }
    }

    /// Cambia de documento y pide su primera página. Devuelve el turno de las respuestas.
    pub fn abrir(&self, ruta: PathBuf, pedido: Pedido) -> u64 {
        self.encargar(|p| {
            p.abrir = Some(ruta);
            p.pintar = Some(pedido);
        })
    }

    /// Otra página u otro encuadre del documento abierto.
    pub fn pedir(&self, pedido: Pedido) -> u64 {
        self.encargar(|p| p.pintar = Some(pedido))
    }

    /// Lo manda página por página, sin demorar lo que se está leyendo.
    pub fn imprimir(&self, i: Impresion) {
        let mut p = self.mesa.pendiente.lock().unwrap();
        p.impresiones += 1;
        p.imprimir.push_back(i);
        self.mesa.hay.notify_all();
    }

    /// Vuelve cuando ya salió todo.
    pub fn esperar_impresiones(&self) {
        let p = self.mesa.pendiente.lock().unwrap();
        drop(self.mesa.hay.wait_while(p, |p| p.impresiones > 0).unwrap());
    }

    fn encargar(&self, cambio: impl FnOnce(&mut Pendiente)) -> u64 {
        let mut p = self.mesa.pendiente.lock().unwrap();
        cambio(&mut p);
        // Con el candado puesto: así el turno siempre corresponde a lo que hay en la mesa.
        let turno = self.mesa.turno.fetch_add(1, Ordering::SeqCst) + 1;
        self.mesa.hay.notify_all();
        turno
    }
}

impl Drop for Trabajador {
    fn drop(&mut self) {
        self.encargar(|p| p.fin = true);
        _ = self.hilo.take().map(|h| h.join());
    }
}

fn trabajar(mesa: &Mesa, pdfium: PathBuf, avisar: impl Fn(Respuesta)) {
    marcar("motor_inicio");
    let motor = Motor::cargar(&pdfium);
    marcar("motor_listo");
    let mut abierto: Option<Documento> = None;
    // Lo entregado hace poco, y el último pedido que había en ese momento.
    let mut entregado: Vec<(u64, Pieza)> = Vec::new();
    let mut imprimiendo: Option<Saliendo> = None;
    loop {
        let (abrir, pintar, turno, imprimir) = {
            let mut p = mesa.pendiente.lock().unwrap();
            let quieto =
                |p: &Pendiente| p.abrir.is_none() && p.pintar.is_none() && p.imprimir.is_empty();
            while !p.fin && imprimiendo.is_none() && quieto(&p) {
                p = mesa.hay.wait(p).unwrap();
            }
            if p.fin {
                return;
            }
            // Lo que se está leyendo va primero.
            let toca = p.abrir.is_none() && p.pintar.is_none();
            let nueva = if toca && imprimiendo.is_none() { p.imprimir.pop_front() } else { None };
            let turno = mesa.turno.load(Ordering::SeqCst);
            (p.abrir.take(), p.pintar.take(), turno, toca.then_some(nueva))
        };
        if let Some(nueva) = imprimir {
            if let Some(i) = nueva {
                imprimiendo = Some(Saliendo::nueva(motor.as_ref().ok(), i));
            }
            if let Some(s) = &mut imprimiendo
                && let Some(bien) = s.otra()
            {
                imprimiendo.take().unwrap().impresora.cerrar(bien);
                mesa.pendiente.lock().unwrap().impresiones -= 1;
                mesa.hay.notify_all();
                avisar(Respuesta::Impresa { bien });
            }
            continue;
        }
        let mut recien_abierto = false;
        if let Some(ruta) = abrir {
            // Primero se cierra el anterior: nunca hay dos en memoria.
            abierto = None;
            entregado.clear();
            marcar("documento_inicio");
            match motor.as_ref().map_err(Clone::clone).and_then(|m| m.abrir(&ruta)) {
                Ok(d) => {
                    marcar("documento_abierto");
                    let firmado = d.firmado();
                    let (paginas, imprimible) = (d.paginas(), d.imprimible());
                    avisar(Respuesta::Abierto { turno, paginas, firmado, imprimible });
                    recien_abierto = true;
                    abierto = Some(d);
                }
                Err(fallo) => {
                    avisar(Respuesta::Fallo { turno, fallo });
                    continue;
                }
            }
        }
        if let (Some(d), Some(mut p)) = (&mut abierto, pintar) {
            // Quien pidió esto todavía no sabía de lo que se entregó después.
            entregado.retain(|(t, _)| *t >= turno);
            p.tengo.extend(entregado.iter().map(|(_, z)| *z));
            atender(mesa, d, &p, turno, &avisar, &mut entregado);
        }
        if let Some(d) = abierto.as_ref().filter(|d| recien_abierto && d.firmado()) {
            let (firmas, archivo) = d.firmas();
            avisar(Respuesta::Firmas { turno, firmas, archivo });
        }
    }
}

struct Saliendo {
    documento: Option<Documento>,
    paginas: std::vec::IntoIter<usize>,
    impresora: Box<dyn Impresora>,
}

impl Saliendo {
    fn nueva(motor: Option<&Motor>, i: Impresion) -> Self {
        // En el papel no se puede corregir una fuente después: se empieza con todas a mano.
        motor.inspect(|m| m.listar_fuentes());
        Self {
            documento: motor.and_then(|m| m.abrir(&i.ruta).ok()),
            paginas: i.paginas.into_iter(),
            impresora: i.impresora,
        }
    }

    /// Manda una página más. Al terminar, dice si salió todo bien.
    fn otra(&mut self) -> Option<bool> {
        let Some(d) = &mut self.documento else { return Some(false) };
        let Some(n) = self.paginas.next() else { return Some(true) };
        let bien = d.hoja(n).ok().and_then(|h| self.impresora.empezar(h)).is_some_and(|h| {
            // SAFETY: la impresora acaba de empezar esta hoja.
            unsafe { d.imprimir(n, h.dc, h.lugar, h.giro) }.is_ok()
        });
        if bien && self.impresora.terminar() { None } else { Some(false) }
    }
}

fn atender(
    mesa: &Mesa,
    d: &mut Documento,
    p: &Pedido,
    turno: u64,
    avisar: &impl Fn(Respuesta),
    entregado: &mut Vec<(u64, Pieza)>,
) {
    let area = p.area_libre(d.firmado());
    let paginas = d.paginas();
    let fila = p.presentacion.fila(p.pagina);
    let mut hoja = |n| if n < paginas { d.tamano(n) } else { None };
    let lugar = disponer(p.presentacion, paginas, p.ajuste, fila, p.posicion, area, &mut hoja);
    let Some(lugar) = lugar else {
        return avisar(Respuesta::Fallo { turno, fallo: Fallo::Pagina(p.pagina) });
    };
    let cerca = fila.saturating_sub(CERCA)..(fila + CERCA).min(paginas);
    let hojas = cerca.filter_map(|n| Some((n, d.tamano(n)?))).collect();
    avisar(Respuesta::Lugar { turno, fila, encuadre: lugar.encuadre, hojas });

    let (visibles, resto) = faltantes(&lugar, area, &p.tengo);
    let resto = if p.alrededor { resto } else { vec![] };
    for z in visibles.into_iter().chain(resto) {
        // Un pedido nuevo casi siempre es el mismo un poco más abajo: lo empezado sirve igual.
        let parar = || {
            mesa.turno.load(Ordering::SeqCst) != turno && {
                let nuevo = mesa.pendiente.lock().unwrap();
                nuevo.fin
                    || nuevo.abrir.is_some()
                    || !nuevo.pintar.as_ref().is_some_and(|n| n.aprovecha(p, z.pagina))
            }
        };
        if parar() {
            return;
        }
        let puesto = lugar.puestos.iter().find(|q| q.pagina == z.pagina).unwrap();
        let mapa = match d.dibujar(puesto, &z, &parar) {
            Ok(None) => return,
            Ok(mapa) => mapa,
            Err(fallo) if lugar.puestos.len() == 1 => {
                return avisar(Respuesta::Fallo { turno, fallo });
            }
            Err(_) => None,
        };
        entregado.push((mesa.turno.load(Ordering::SeqCst), z));
        avisar(Respuesta::Pagina { turno, pieza: z, mapa });
        // Lo que se ve de un pedido más nuevo va antes que lo que rodea a este.
        if mesa.turno.load(Ordering::SeqCst) != turno {
            return;
        }
    }
}
