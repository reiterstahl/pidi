//! Imprimir, del lado de la ventana. Cada impresión tiene su propio motor encerrado, que dibuja las
//! hojas; acá se revisan y se le pasan a la impresora.

use crate::aislado::{Avisar, Fabrica, tomar, traer};
use crate::complemento::Edicion;
use crate::mensajes::{Dicho, Orden, mandar, recibir};
use crate::papel::{Como, Dibujo, Marco, PESO_DE_HOJA, PIXELES_DE_HOJA};
use crate::trabajador::{Apertura, Respuesta};
use crate::vista::{Papel, en_papel};
use std::fs::File;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, OnceLock, PoisonError};
use std::time::Duration;

/// Páginas que esperan para salir por una impresora.
pub struct Impresion {
    /// Se abre aparte: así se puede pasar a otro documento mientras sale.
    pub documento: Apertura,
    /// La que se estaba leyendo. Si el archivo ya es otro, no se imprime.
    pub edicion: Edicion,
    pub paginas: Vec<usize>,
    pub impresora: Box<dyn Impresora>,
}

/// Lo que cada sistema hace con su impresora.
pub trait Impresora: Send {
    fn papel(&self) -> Papel;
    /// Saca una hoja, con el dibujo en ese lugar de lo que se puede pintar.
    fn hoja(&mut self, dibujo: &Dibujo, lugar: Marco) -> bool;
    /// Entrega el trabajo o, si algo salió mal, lo descarta.
    fn cerrar(self: Box<Self>, bien: bool);
}

/// Cómo terminó una impresión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Salida {
    Bien,
    /// El archivo ya no es el que se estaba leyendo.
    Cambio,
    Mal,
}

/// El hilo que imprime, desde que hace falta.
pub(crate) struct Imprenta {
    fabrica: Arc<Fabrica>,
    avisar: Avisar,
    cola: OnceLock<Sender<Impresion>>,
    faltan: Arc<Faltan>,
}

#[derive(Default)]
struct Faltan {
    /// Contando la que está saliendo.
    cuantas: Mutex<usize>,
    cambio: Condvar,
}

impl Imprenta {
    pub fn nueva(fabrica: Arc<Fabrica>, avisar: Avisar) -> Self {
        Self { fabrica, avisar, cola: OnceLock::new(), faltan: Arc::default() }
    }

    pub fn encargar(&self, i: Impresion) {
        *tomar(&self.faltan.cuantas) += 1;
        let cola = self.cola.get_or_init(|| {
            let (cola, llegan) = mpsc::channel();
            let (fabrica, avisar) = (self.fabrica.clone(), self.avisar.clone());
            let faltan = self.faltan.clone();
            std::thread::Builder::new()
                .name("imprenta".into())
                .spawn(move || trabajar(&llegan, &fabrica, &avisar, &faltan))
                .expect("no se pudo crear el hilo que imprime");
            cola
        });
        // El hilo vive tanto como esto.
        _ = cola.send(i);
    }

    /// Vuelve cuando ya salió todo.
    pub fn esperar(&self) {
        let n = tomar(&self.faltan.cuantas);
        let n = self.faltan.cambio.wait_while(n, |n| *n > 0);
        drop(n.unwrap_or_else(PoisonError::into_inner));
    }
}

fn trabajar(llegan: &Receiver<Impresion>, fabrica: &Fabrica, avisar: &Avisar, faltan: &Faltan) {
    for Impresion { documento, edicion, paginas, mut impresora } in llegan {
        // Si algo se cae, que no se lleve a las que siguen.
        let sale = || {
            imprimir(fabrica, &documento, edicion, &paginas, &mut *impresora)
                .unwrap_or_else(|como| como)
        };
        let como = catch_unwind(AssertUnwindSafe(sale)).unwrap_or(Salida::Mal);
        _ = catch_unwind(AssertUnwindSafe(|| impresora.cerrar(como == Salida::Bien)));
        *tomar(&faltan.cuantas) -= 1;
        faltan.cambio.notify_all();
        avisar(Respuesta::Impresa { como });
    }
}

/// Lo más que se espera por una hoja. Sin esto, una que no termina nunca dejaría a Pidi trabajando a
/// escondidas después de cerrarlo.
const PACIENCIA: Duration = Duration::from_secs(300);

/// Termina el motor al salir, sea como sea, o si pasa mucho tiempo sin que conteste.
struct Guardia {
    terminar: Arc<dyn Fn() + Send + Sync>,
    /// Si se está esperando al motor. Lo que tarde la impresora no es culpa suya.
    esperando: Sender<bool>,
}

impl Guardia {
    fn nueva(terminar: Box<dyn Fn() + Send + Sync>, paciencia: Duration) -> Self {
        let terminar: Arc<dyn Fn() + Send + Sync> = terminar.into();
        let (esperando, llega) = mpsc::channel();
        let suyo = terminar.clone();
        std::thread::spawn(move || {
            let mut espera = true;
            loop {
                espera = match espera {
                    true => match llega.recv_timeout(paciencia) {
                        Ok(e) => e,
                        Err(RecvTimeoutError::Timeout) => return suyo(),
                        Err(RecvTimeoutError::Disconnected) => return,
                    },
                    false => match llega.recv() {
                        Ok(e) => e,
                        Err(_) => return,
                    },
                }
            }
        });
        Self { terminar, esperando }
    }

    fn esperar(&self, si: bool) {
        _ = self.esperando.send(si);
    }
}

impl Drop for Guardia {
    fn drop(&mut self) {
        (self.terminar)()
    }
}

fn imprimir(
    fabrica: &Fabrica,
    documento: &Apertura,
    edicion: Edicion,
    paginas: &[usize],
    impresora: &mut dyn Impresora,
) -> Result<Salida, Salida> {
    let mal = |_: io::Error| Salida::Mal;
    let archivo = File::open(&documento.ruta).map_err(mal)?;
    // Se mira antes de cada hoja, y también después de la última.
    let es_el_mismo = || match Edicion::del_archivo(&archivo) {
        Ok(e) if e == edicion => Ok(()),
        _ => Err(Salida::Cambio),
    };
    es_el_mismo()?;
    let p = fabrica.otro().map_err(mal)?;
    let (ordenes, pizarra, mut dichos) = (Mutex::new(p.ordenes), p.pizarra, p.dichos);
    let guardia = Guardia::nueva(p.terminar, PACIENCIA);
    let numero = (p.prestar)(&archivo).map_err(mal)?;
    // Si ya no está, se sabe al esperar lo que contesta.
    let decir = |o: &Orden| _ = mandar(&mut **tomar(&ordenes), o);
    const TURNO: u64 = 1;
    let clave = documento.clave.clone();
    decir(&Orden::Abrir { turno: TURNO, archivo: numero, clave, pedido: None });
    let hay = loop {
        match recibir(&mut *dichos).map_err(mal)? {
            Dicho::Cargado { fallo: None } => {}
            Dicho::Abierto { paginas, .. } => break paginas,
            _ => return Err(Salida::Mal),
        }
    };
    let papel = impresora.papel();
    for &pagina in paginas {
        es_el_mismo()?;
        if pagina >= hay {
            return Err(Salida::Mal);
        }
        decir(&Orden::Hoja { pagina, papel });
        let (medida, ancho, alto, trazos) = match recibir(&mut *dichos).map_err(mal)? {
            Dicho::Hoja { pagina: p, medida, ancho, alto, trazos, .. } if p == pagina => {
                (medida, ancho, alto, trazos)
            }
            _ => return Err(Salida::Mal),
        };
        // El lugar lo decide la ventana. El dibujo puede ser más chico, si no entraba en memoria.
        let ((x, y, w, h), _) = en_papel(medida, papel);
        let lugar = Marco { x, y, ancho: w, alto: h };
        if !(1..=w).contains(&ancho) || !(1..=h).contains(&alto) {
            return Err(Salida::Mal);
        }
        let (largo, maximo) = match trazos {
            Some(n) => (n, PESO_DE_HOJA),
            None => ((ancho as usize * alto as usize).saturating_mul(4), PIXELES_DE_HOJA),
        };
        if largo > maximo {
            return Err(Salida::Mal);
        }
        let b = traer(&mut *dichos, &pizarra, largo, &decir).map_err(mal)?;
        let dibujo = match trazos {
            Some(_) => Dibujo::de_trazos(ancho, alto, b).map_err(|_| Salida::Mal)?,
            None => Dibujo { ancho, alto, como: Como::Puntos(b) },
        };
        guardia.esperar(false);
        if !impresora.hoja(&dibujo, lugar) {
            return Err(Salida::Mal);
        }
        guardia.esperar(true);
    }
    es_el_mismo()?;
    Ok(Salida::Bien)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn al_que_no_contesta_se_lo_termina() {
        let veces = Arc::new(AtomicUsize::new(0));
        let cuenta = veces.clone();
        let terminar = Box::new(move || _ = cuenta.fetch_add(1, Ordering::SeqCst));
        let g = Guardia::nueva(terminar, Duration::from_millis(400));
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(100));
            g.esperar(true);
        }
        g.esperar(false);
        std::thread::sleep(Duration::from_millis(600));
        g.esperar(true);
        assert_eq!(veces.load(Ordering::SeqCst), 0, "seguía contestando");
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(veces.load(Ordering::SeqCst), 1);
        drop(g);
        assert_eq!(veces.load(Ordering::SeqCst), 2, "al salir, siempre");
    }
}
