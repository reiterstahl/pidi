//! El hilo dueño de PDFium. La ventana le deja pedidos y sigue; las respuestas llegan solas.
//!
//! No hay cola: se guarda una apertura y una página, y lo nuevo reemplaza a lo que todavía no
//! empezó. Un dibujo que ya empezó se abandona en cuanto PDFium pregunta si hay que seguir.

use crate::complemento::Edicion;
use crate::firmas::Firma;
use crate::formato::Copiado;
use crate::indice::Marcador;
use crate::motor::{Documento, Fallo, LeyendoIndice, Mapa, Motor};
use crate::texto::{Lugar, Plegado, Texto};
use crate::tiempos::marcar;
use crate::vista::{Ajuste, Area, Encuadre, Pieza, Posicion, Presentacion, disponer, faltantes};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::fs::File;
use std::ops::Range;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// De cuántas páginas para cada lado se informa el tamaño.
const CERCA: usize = 24;
/// Cuántas letras se recuerdan para que la búsqueda siguiente sea inmediata: unos 64 MB.
const LETRAS_RECORDADAS: usize = 8 << 20;

/// Cuánto se copia de una vez, en bytes. Miles de páginas pueden compartir el mismo texto: el archivo
/// es chico y la copia, no.
const COPIA_MAXIMA: usize = 32 << 20;
const CON_FORMATO_MAXIMO: usize = 64 << 20;
/// Cuánto se lee del índice de una vez: menos que un cuadro, para no demorar lo que se está leyendo.
const TRAMO_DE_INDICE: Duration = Duration::from_millis(4);
/// Lo que se recuerda de una búsqueda.
const HALLAZGOS_MAXIMOS: usize = 200_000;

/// Un documento por abrir. La contraseña no se guarda ni se anota en ningún lado.
#[derive(Clone)]
pub struct Apertura {
    pub ruta: PathBuf,
    pub clave: Option<String>,
    /// Ya abierto, cuando la ruta no alcanza para leerlo: en Android los documentos los entrega otra
    /// aplicación. La ruta queda solo para el nombre.
    pub archivo: Option<Arc<File>>,
}

impl From<PathBuf> for Apertura {
    fn from(ruta: PathBuf) -> Self {
        Self { ruta, clave: None, archivo: None }
    }
}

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
    /// Y cuánto del ancho ocupa el índice, si trae uno.
    pub indice: u32,
    /// Lo que ya está dibujado y no hace falta repetir.
    pub tengo: Vec<Pieza>,
    /// Si conviene dibujar también lo que rodea a lo visible.
    pub alrededor: bool,
}

impl Pedido {
    fn area_libre(&self, firmado: bool, con_indice: bool) -> Area {
        let area = self.area.sin_franja(if firmado { self.franja } else { 0 });
        area.sin_costado(if con_indice { self.indice } else { 0 })
    }

    /// Si lo que se dibuja para un pedido anterior también sirve para este.
    fn aprovecha(&self, anterior: &Pedido, pagina: usize) -> bool {
        (self.ajuste, self.presentacion, self.area, self.indice)
            == (anterior.ajuste, anterior.presentacion, anterior.area, anterior.indice)
            && self.pagina.abs_diff(pagina) <= if self.presentacion.continua { 3 } else { 1 }
    }
}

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
        con_indice: bool,
        imprimible: bool,
        copiable: bool,
        edicion: Edicion,
        /// Para guardar una copia.
        archivo: Option<File>,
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
        archivo: std::io::Result<File>,
        contrasena: String,
    },
    /// El índice, después de la primera página. Solo si trae uno.
    Indice {
        turno: u64,
        marcadores: Vec<Marcador>,
    },
    /// El texto de una página que se ve.
    Texto {
        turno: u64,
        pagina: usize,
        texto: Texto,
    },
    /// Dónde está lo buscado en una página. Al terminar llega una más, con `fin`.
    Hallado {
        turno: u64,
        busqueda: u64,
        pagina: usize,
        letras: Vec<Range<usize>>,
        fin: Option<Fin>,
    },
    /// Lo elegido, listo para copiar. `None` si es demasiado.
    Copia {
        turno: u64,
        copiado: Option<Copiado>,
    },
    Fallo {
        turno: u64,
        fallo: Fallo,
    },
    /// Terminó una impresión.
    Impresa {
        como: Salida,
    },
}

/// Cómo terminó una impresión.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Salida {
    Bien,
    /// El archivo ya no es el que se estaba leyendo.
    Cambio,
    Mal,
}

/// Cómo terminó una búsqueda.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fin {
    /// Un documento escaneado no tiene: no es que no se haya encontrado.
    pub hay_texto: bool,
    /// Si se llegó a revisar todo el documento. Con una letra suelta puede haber demasiados.
    pub entera: bool,
}

impl Respuesta {
    pub fn turno(&self) -> u64 {
        match self {
            Self::Abierto { turno, .. }
            | Self::Lugar { turno, .. }
            | Self::Pagina { turno, .. }
            | Self::Firmas { turno, .. }
            | Self::Indice { turno, .. }
            | Self::Texto { turno, .. }
            | Self::Hallado { turno, .. }
            | Self::Copia { turno, .. }
            | Self::Fallo { turno, .. } => *turno,
            Self::Impresa { .. } => u64::MAX,
        }
    }
}

#[derive(Default)]
struct Pendiente {
    abrir: Option<Apertura>,
    pintar: Option<Pedido>,
    /// Las páginas de las que se quiere el texto.
    textos: VecDeque<usize>,
    copiar: Option<Range<Lugar>>,
    /// Una búsqueda nueva, o dejar la que hay.
    buscar: Option<Option<Busqueda>>,
    imprimir: VecDeque<Impresion>,
    /// Contando la que está saliendo.
    impresiones: usize,
    fin: bool,
}

impl Pendiente {
    /// Si no hay nada que mostrar. Eso va siempre antes que todo lo demás.
    fn sin_apuro(&self) -> bool {
        self.abrir.is_none() && self.pintar.is_none()
    }

    fn quieto(&self) -> bool {
        self.sin_apuro()
            && self.textos.is_empty()
            && self.copiar.is_none()
            && self.buscar.is_none()
            && self.imprimir.is_empty()
    }
}

struct Busqueda {
    numero: u64,
    que: String,
    /// Se empieza por la página que se está leyendo, y se da la vuelta.
    desde: usize,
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
            .spawn(move || insistir(&suya, &pdfium, &avisar))
            .expect("no se pudo crear el hilo de PDFium");
        Self { mesa, hilo: Some(hilo) }
    }

    /// Cambia de documento y pide su primera página. Devuelve el turno de las respuestas.
    pub fn abrir(&self, documento: impl Into<Apertura>, pedido: Pedido) -> u64 {
        self.encargar(|p| {
            p.abrir = Some(documento.into());
            p.pintar = Some(pedido);
            // Lo que faltaba del anterior ya no interesa.
            p.textos.clear();
            (p.copiar, p.buscar) = (None, None);
        })
    }

    /// Otra página u otro encuadre del documento abierto.
    pub fn pedir(&self, pedido: Pedido) -> u64 {
        self.encargar(|p| p.pintar = Some(pedido))
    }

    /// Pide el texto de esas páginas. Reemplaza a lo que se haya pedido antes.
    pub fn textos(&self, paginas: impl IntoIterator<Item = usize>) {
        self.agregar(|p| p.textos = paginas.into_iter().collect());
    }

    pub fn copiar(&self, que: Range<Lugar>) {
        self.agregar(|p| p.copiar = Some(que));
    }

    /// Busca en todo el documento, empezando por una página. Reemplaza a la búsqueda anterior.
    pub fn buscar(&self, numero: u64, que: &str, desde: usize) {
        self.agregar(|p| p.buscar = Some(Some(Busqueda { numero, que: que.into(), desde })));
    }

    pub fn dejar_de_buscar(&self) {
        self.agregar(|p| p.buscar = Some(None));
    }

    /// Lo manda página por página, sin demorar lo que se está leyendo.
    pub fn imprimir(&self, i: Impresion) {
        self.agregar(|p| {
            p.impresiones += 1;
            p.imprimir.push_back(i);
        });
    }

    /// Algo que no cambia lo que se está mostrando.
    fn agregar(&self, cambio: impl FnOnce(&mut Pendiente)) {
        cambio(&mut self.mesa.pendiente.lock().unwrap());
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

/// Un documento que haga caer a este hilo no puede dejar a la ventana esperando para siempre: se dice
/// que no se pudo abrir y se empieza de nuevo.
fn insistir(mesa: &Mesa, pdfium: &Path, avisar: &impl Fn(Respuesta)) {
    let intento = || trabajar(mesa, pdfium, avisar);
    while std::panic::catch_unwind(AssertUnwindSafe(intento)).is_err() {
        let turno = mesa.turno.load(Ordering::SeqCst);
        let mut p = mesa.pendiente.lock().unwrap_or_else(PoisonError::into_inner);
        // La impresión que estaba saliendo se perdió.
        let perdida = p.impresiones > p.imprimir.len();
        p.impresiones = p.imprimir.len();
        drop(p);
        mesa.hay.notify_all();
        if perdida {
            avisar(Respuesta::Impresa { como: Salida::Mal });
        }
        avisar(Respuesta::Fallo { turno, fallo: Fallo::Danado });
    }
}

fn trabajar(mesa: &Mesa, pdfium: &Path, avisar: &impl Fn(Respuesta)) {
    marcar("motor_inicio");
    let motor = Motor::cargar(pdfium);
    marcar("motor_listo");
    let mut abierto: Option<Documento> = None;
    // Lo entregado hace poco, y el último pedido que había en ese momento.
    let mut entregado: Vec<(u64, Pieza)> = Vec::new();
    let mut imprimiendo: Option<Saliendo> = None;
    let mut buscando: Option<Buscando> = None;
    let mut copiando: Option<Copiando> = None;
    let mut indice: Option<LeyendoIndice> = None;
    let mut recordado = Recordado::default();
    loop {
        let ocupado =
            imprimiendo.is_some() || buscando.is_some() || copiando.is_some() || indice.is_some();
        // Entre una cosa y la siguiente, PDFium queda libre para los otros documentos. La mesa se
        // suelta antes de volver a la fila: si no, la ventana tendría que esperar para pedir algo.
        let esperar = || {
            let p = mesa.pendiente.lock().unwrap();
            drop(mesa.hay.wait_while(p, |p| !p.fin && !ocupado && p.quieto()).unwrap());
        };
        match &motor {
            Ok(m) => m.descansar(esperar),
            Err(_) => esperar(),
        }
        let (abrir, pintar, turno, tarea) = {
            let mut p = mesa.pendiente.lock().unwrap();
            if p.fin {
                return;
            }
            // Si hay algo por abrir, lo buscado es de ese documento: tiene que esperarlo.
            if p.sin_apuro() {
                if let Some(b) = p.buscar.take() {
                    buscando = b.map(Buscando::nueva);
                }
                if let Some(c) = p.copiar.take() {
                    copiando =
                        Some(Copiando { que: c, copiado: Copiado::default(), con_formato: true });
                }
            }
            // Lo que se está leyendo va primero. De lo demás, un paso por vuelta.
            let tarea = if !p.sin_apuro() {
                Tarea::Leer
            } else if let Some(n) = p.textos.pop_front() {
                Tarea::Texto(n)
            } else if indice.is_some() {
                Tarea::Indice
            } else if copiando.is_some() {
                Tarea::Copiar
            } else if buscando.is_some() {
                Tarea::Buscar
            } else if imprimiendo.is_some() {
                Tarea::Imprimir(None)
            } else if let Some(i) = p.imprimir.pop_front() {
                Tarea::Imprimir(Some(i))
            } else {
                continue;
            };
            let turno = mesa.turno.load(Ordering::SeqCst);
            (p.abrir.take(), p.pintar.take(), turno, tarea)
        };
        match tarea {
            Tarea::Leer => {}
            Tarea::Texto(pagina) => {
                if let Some(texto) = abierto.as_mut().and_then(|d| d.texto_y_enlaces(pagina).ok()) {
                    avisar(Respuesta::Texto { turno, pagina, texto });
                }
                continue;
            }
            Tarea::Indice => {
                let l = indice.as_mut().unwrap();
                let plazo = Instant::now() + TRAMO_DE_INDICE;
                if abierto.as_ref().is_none_or(|d| d.leer_indice(l, plazo)) {
                    let marcadores = indice.take().unwrap().entero();
                    avisar(Respuesta::Indice { turno, marcadores });
                }
                continue;
            }
            Tarea::Copiar => {
                let c = copiando.as_mut().unwrap();
                if abierto.as_mut().is_none_or(|d| c.otra(d)) {
                    let copiado = copiando.take().and_then(|c| c.entero());
                    avisar(Respuesta::Copia { turno, copiado });
                }
                continue;
            }
            Tarea::Buscar => {
                let b = buscando.as_mut().unwrap();
                let Some(d) = &mut abierto else {
                    buscando = None;
                    continue;
                };
                let (busqueda, (pagina, letras, fin)) = (b.numero, b.otra(d, &mut recordado));
                if fin.is_some() {
                    buscando = None;
                }
                if fin.is_some() || !letras.is_empty() {
                    avisar(Respuesta::Hallado { turno, busqueda, pagina, letras, fin });
                }
                continue;
            }
            Tarea::Imprimir(nueva) => {
                if let Some(i) = nueva {
                    imprimiendo = Some(Saliendo::nueva(motor.as_ref().ok(), i));
                }
                if let Some(s) = &mut imprimiendo
                    && let Some(como) = s.otra()
                {
                    imprimiendo.take().unwrap().impresora.cerrar(como == Salida::Bien);
                    mesa.pendiente.lock().unwrap().impresiones -= 1;
                    mesa.hay.notify_all();
                    avisar(Respuesta::Impresa { como });
                }
                continue;
            }
        }
        let mut recien_abierto = false;
        if let Some(apertura) = abrir {
            // Primero se cierra el anterior: nunca hay dos en memoria.
            abierto = None;
            (buscando, copiando, recordado) = (None, None, Recordado::default());
            indice = None;
            entregado.clear();
            marcar("documento_inicio");
            let motor = motor.as_ref().map_err(Clone::clone);
            match motor.and_then(|m| m.abrir_una(&apertura)) {
                Ok(d) => {
                    marcar("documento_abierto");
                    let firmado = d.firmado();
                    let (paginas, imprimible, copiable) =
                        (d.paginas(), d.imprimible(), d.copiable());
                    avisar(Respuesta::Abierto {
                        turno,
                        paginas,
                        firmado,
                        con_indice: d.con_indice(),
                        imprimible,
                        copiable,
                        edicion: d.edicion(),
                        archivo: d.archivo(),
                    });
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
            atender(mesa, d, &p, turno, avisar, &mut entregado);
        }
        if abierto.as_ref().is_some_and(|d| recien_abierto && d.con_indice()) {
            indice = Some(LeyendoIndice::default());
        }
        if let Some(d) = abierto.as_ref().filter(|d| recien_abierto && d.firmado()) {
            let ((firmas, archivo), contrasena) = (d.firmas(), d.contrasena());
            avisar(Respuesta::Firmas { turno, firmas, archivo, contrasena });
        }
    }
}

enum Tarea {
    /// Abrir o dibujar.
    Leer,
    Texto(usize),
    Indice,
    Copiar,
    Buscar,
    /// Otra página de lo que está saliendo, o empezar con esto.
    Imprimir(Option<Impresion>),
}

/// El texto ya leído de cada página, listo para buscar otra vez.
#[derive(Default)]
struct Recordado {
    paginas: Vec<Option<Plegado>>,
    letras: usize,
}

impl Recordado {
    /// Usa el texto de una página, que se lee si no se recuerda.
    fn con<R>(&mut self, d: &mut Documento, n: usize, f: impl FnOnce(&Plegado) -> R) -> R {
        self.paginas.resize_with(d.paginas(), || None);
        if let Some(p) = &self.paginas[n] {
            return f(p);
        }
        // Una página dañada es como una sin texto.
        let p = d.texto(n).map(|t| t.plegar()).unwrap_or_default();
        let r = f(&p);
        if self.letras + p.largo() <= LETRAS_RECORDADAS {
            self.letras += p.largo();
            self.paginas[n] = Some(p);
        }
        r
    }
}

struct Buscando {
    numero: u64,
    que: Plegado,
    desde: usize,
    revisadas: usize,
    hallazgos: usize,
    hay_texto: bool,
}

impl Buscando {
    fn nueva(b: Busqueda) -> Self {
        let que = Plegado::de(&b.que);
        Self { numero: b.numero, que, desde: b.desde, revisadas: 0, hallazgos: 0, hay_texto: false }
    }

    /// Busca en una página más.
    fn otra(
        &mut self,
        d: &mut Documento,
        recordado: &mut Recordado,
    ) -> (usize, Vec<Range<usize>>, Option<Fin>) {
        let paginas = d.paginas();
        let n = (self.desde.min(paginas - 1) + self.revisadas) % paginas;
        let letras = recordado.con(d, n, |p| {
            self.hay_texto |= !p.en_blanco();
            if self.que.en_blanco() { vec![] } else { p.buscar(&self.que) }
        });
        self.revisadas += 1;
        self.hallazgos += letras.len();
        let entera = self.revisadas == paginas;
        let fin = (entera || self.hallazgos >= HALLAZGOS_MAXIMOS)
            .then_some(Fin { hay_texto: self.hay_texto, entera });
        (n, letras, fin)
    }
}

struct Copiando {
    /// Lo que falta.
    que: Range<Lugar>,
    copiado: Copiado,
    con_formato: bool,
}

impl Copiando {
    /// Un pedazo sin avisar sería peor que nada.
    fn entero(self) -> Option<Copiado> {
        (self.copiado.texto.len() <= COPIA_MAXIMA).then_some(self.copiado)
    }

    /// Agrega una página. Devuelve si era la última.
    fn otra(&mut self, d: &mut Documento) -> bool {
        let (n, desde) = self.que.start;
        let ultima = self.que.end.0.min(d.paginas() - 1);
        let Copiado { texto, html } = &mut self.copiado;
        if n > ultima || texto.len() > COPIA_MAXIMA {
            return true;
        }
        let hasta = |largo| if n == self.que.end.0 { self.que.end.1 } else { largo };
        if self.con_formato {
            if let Ok(e) = d.escrito(n) {
                let suyo = e.copiar(desde..hasta(e.texto.largo()));
                texto.push_str(&suyo.texto);
                html.push_str(&suyo.html);
            }
        } else if let Ok(t) = d.texto(n) {
            texto.push_str(&t.copiar(desde..hasta(t.largo())));
        }
        // El formato pesa varias veces más que el texto: si es demasiado, queda solo el texto.
        if html.len() > CON_FORMATO_MAXIMO {
            (self.con_formato, *html) = (false, String::new());
        }
        if n < ultima && !texto.is_empty() && !texto.ends_with('\n') {
            texto.push_str("\r\n");
        }
        self.que.start = (n + 1, 0);
        n == ultima
    }
}

struct Saliendo {
    documento: Option<Documento>,
    edicion: Edicion,
    paginas: std::vec::IntoIter<usize>,
    impresora: Box<dyn Impresora>,
}

impl Saliendo {
    fn nueva(motor: Option<&Motor>, i: Impresion) -> Self {
        // En el papel no se puede corregir una fuente después: se empieza con todas a mano.
        motor.inspect(|m| m.listar_fuentes());
        Self {
            documento: motor.and_then(|m| m.abrir_una(&i.documento).ok()),
            edicion: i.edicion,
            paginas: i.paginas.into_iter(),
            impresora: i.impresora,
        }
    }

    /// Manda una página más. Al terminar, dice si salió todo bien.
    fn otra(&mut self) -> Option<Salida> {
        let Some(d) = &mut self.documento else { return Some(Salida::Mal) };
        // Se mira en cada hoja, y también después de la última.
        if d.edicion() != self.edicion || d.cambio() {
            return Some(Salida::Cambio);
        }
        let Some(n) = self.paginas.next() else { return Some(Salida::Bien) };
        let bien = d.hoja(n).ok().and_then(|h| self.impresora.empezar(h)).is_some_and(|h| {
            // SAFETY: la impresora acaba de empezar esta hoja.
            unsafe { d.imprimir(n, h.dc, h.lugar, h.giro) }.is_ok()
        });
        if bien && self.impresora.terminar() { None } else { Some(Salida::Mal) }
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
    let area = p.area_libre(d.firmado(), d.con_indice());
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
