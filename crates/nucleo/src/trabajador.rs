//! El hilo dueño de PDFium. La ventana le deja pedidos y sigue; las respuestas llegan solas.
//!
//! No hay cola: se guarda una apertura y una página, y lo nuevo reemplaza a lo que todavía no
//! empezó. Un dibujo que ya empezó se abandona en cuanto PDFium pregunta si hay que seguir.

use crate::firmas::Firma;
use crate::motor::{Documento, Fallo, Mapa, Motor};
use crate::tiempos::{marcar, marcar_en};
use crate::vista::{Ajuste, Area, Encuadre, Posicion, encuadrar};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// Qué mostrar. El encuadre lo calcula el hilo, que es quien conoce el tamaño de cada hoja.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pedido {
    pub pagina: usize,
    pub ajuste: Ajuste,
    pub posicion: Posicion,
    /// Lo que hay debajo de la barra.
    pub area: Area,
    /// Cuánto de ese alto ocupa la franja de la firma, si el documento trae una.
    pub franja: u32,
}

impl Pedido {
    fn area_libre(&self, firmado: bool) -> Area {
        self.area.sin_franja(if firmado { self.franja } else { 0 })
    }
}

pub enum Respuesta {
    Abierto {
        turno: u64,
        paginas: usize,
        firmado: bool,
    },
    Pagina {
        turno: u64,
        pagina: usize,
        hoja: (f32, f32),
        encuadre: Encuadre,
        mapa: Mapa,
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
}

impl Respuesta {
    pub fn turno(&self) -> u64 {
        match self {
            Self::Abierto { turno, .. }
            | Self::Pagina { turno, .. }
            | Self::Firmas { turno, .. }
            | Self::Fallo { turno, .. } => *turno,
        }
    }
}

#[derive(Default)]
struct Pendiente {
    abrir: Option<PathBuf>,
    pintar: Option<Pedido>,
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

    fn encargar(&self, cambio: impl FnOnce(&mut Pendiente)) -> u64 {
        let mut p = self.mesa.pendiente.lock().unwrap();
        cambio(&mut p);
        // Con el candado puesto: así el turno siempre corresponde a lo que hay en la mesa.
        let turno = self.mesa.turno.fetch_add(1, Ordering::SeqCst) + 1;
        self.mesa.hay.notify_one();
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
    loop {
        let (abrir, pintar, turno) = {
            let mut p = mesa.pendiente.lock().unwrap();
            while !p.fin && p.abrir.is_none() && p.pintar.is_none() {
                p = mesa.hay.wait(p).unwrap();
            }
            if p.fin {
                return;
            }
            (p.abrir.take(), p.pintar.take(), mesa.turno.load(Ordering::SeqCst))
        };
        let mut recien_abierto = false;
        if let Some(ruta) = abrir {
            // Primero se cierra el anterior: nunca hay dos en memoria.
            abierto = None;
            marcar("documento_inicio");
            match motor.as_ref().map_err(Clone::clone).and_then(|m| m.abrir(&ruta)) {
                Ok(d) => {
                    marcar("documento_abierto");
                    let firmado = d.firmado();
                    avisar(Respuesta::Abierto { turno, paginas: d.paginas(), firmado });
                    recien_abierto = true;
                    abierto = Some(d);
                }
                Err(fallo) => {
                    avisar(Respuesta::Fallo { turno, fallo });
                    continue;
                }
            }
        }
        if let (Some(d), Some(p)) = (&mut abierto, pintar) {
            let parar = || mesa.turno.load(Ordering::SeqCst) != turno;
            match pagina(d, &p, turno, &parar) {
                Ok(Some(r)) => avisar(r),
                Ok(None) => {}
                Err(fallo) => avisar(Respuesta::Fallo { turno, fallo }),
            }
        }
        if let Some(d) = abierto.as_ref().filter(|d| recien_abierto && d.firmado()) {
            let (firmas, archivo) = d.firmas();
            avisar(Respuesta::Firmas { turno, firmas, archivo });
        }
    }
}

fn pagina(
    d: &mut Documento,
    p: &Pedido,
    turno: u64,
    parar: &dyn Fn() -> bool,
) -> Result<Option<Respuesta>, Fallo> {
    let hoja = d.hoja(p.pagina)?;
    if parar() {
        return Ok(None);
    }
    marcar("pagina_interpretada");
    let area = p.area_libre(d.firmado());
    let encuadre = encuadrar(hoja, p.ajuste, p.posicion, area);
    let inicio = Instant::now();
    let mapa = d.dibujar(p.pagina, &encuadre, area, parar)?;
    Ok(mapa.map(|mapa| {
        // Recién ahora se sabe que este dibujo se terminó.
        marcar_en("dibujo_inicio", Some(inicio));
        marcar("dibujo_fin");
        Respuesta::Pagina { turno, pagina: p.pagina, hoja, encuadre, mapa }
    }))
}
