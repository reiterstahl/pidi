//! El hilo dueño de PDFium. La ventana le deja pedidos y sigue; las respuestas llegan solas.
//!
//! No hay cola: se guarda una apertura y una página, y lo nuevo reemplaza a lo que todavía no
//! empezó. Un dibujo que ya empezó se abandona en cuanto PDFium pregunta si hay que seguir.

use crate::complemento::Edicion;
use crate::firmas::Firma;
use crate::imprenta::Salida;
use crate::motor::{Documento, Fallo, Mapa, Motor};
use crate::papel::Dibujo;
use crate::texto::{Lugar, Plegado, Texto};
use crate::tiempos::marcar;
use crate::vista::{
    Ajuste, Area, Encuadre, Papel, Pieza, Posicion, Presentacion, disponer, en_papel, faltantes,
};
use std::collections::VecDeque;
use std::fs::File;
use std::ops::Range;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};

/// De cuántas páginas para cada lado se informa el tamaño.
const CERCA: usize = 24;
/// Cuántas letras se recuerdan para que la búsqueda siguiente sea inmediata: unos 64 MB.
const LETRAS_RECORDADAS: usize = 8 << 20;

/// Cuánto se copia de una vez, en bytes. Miles de páginas pueden compartir el mismo texto: el archivo
/// es chico y la copia, no.
const COPIA_MAXIMA: usize = 32 << 20;
/// Lo que se recuerda de una búsqueda.
const HALLAZGOS_MAXIMOS: usize = 200_000;

/// Un documento por abrir. La contraseña no se guarda ni se anota en ningún lado.
#[derive(Clone)]
pub struct Apertura {
    pub ruta: PathBuf,
    pub clave: Option<String>,
}

impl From<PathBuf> for Apertura {
    fn from(ruta: PathBuf) -> Self {
        Self { ruta, clave: None }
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

pub enum Respuesta {
    Abierto {
        turno: u64,
        paginas: usize,
        firmado: bool,
        imprimible: bool,
        copiable: bool,
        edicion: Edicion,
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
        contrasena: String,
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
    /// El texto elegido, listo para copiar. `None` si es demasiado.
    Copia {
        turno: u64,
        texto: Option<String>,
    },
    Fallo {
        turno: u64,
        fallo: Fallo,
    },
    /// Una página lista para el papel, y cuánto mide en puntos. Solo la pide la imprenta.
    Hoja {
        turno: u64,
        pagina: usize,
        medida: (f32, f32),
        dibujo: Dibujo,
    },
    /// Terminó una impresión.
    Impresa {
        como: Salida,
    },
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
            | Self::Texto { turno, .. }
            | Self::Hallado { turno, .. }
            | Self::Copia { turno, .. }
            | Self::Hoja { turno, .. }
            | Self::Fallo { turno, .. } => *turno,
            Self::Impresa { .. } => u64::MAX,
        }
    }
}

/// De dónde sale un documento: el motor aislado no ve rutas, solo el archivo que le prestan.
enum Origen {
    Ruta(PathBuf),
    Archivo(File),
}

#[derive(Default)]
struct Pendiente {
    abrir: Option<(Origen, Option<String>)>,
    /// Lo que se abre es para el papel: no hay que mostrar nada.
    para_papel: bool,
    /// Las páginas que faltan imprimir.
    hojas: VecDeque<(usize, Papel)>,
    pintar: Option<Pedido>,
    /// Las páginas de las que se quiere el texto.
    textos: VecDeque<usize>,
    copiar: Option<Range<Lugar>>,
    /// Una búsqueda nueva, o dejar la que hay.
    buscar: Option<Option<Busqueda>>,
    fin: bool,
}

impl Pendiente {
    fn otro_documento(&mut self, origen: Origen, clave: Option<String>, pedido: Option<Pedido>) {
        self.abrir = Some((origen, clave));
        self.para_papel = pedido.is_none();
        self.pintar = pedido;
        // Lo que faltaba del anterior ya no interesa.
        self.textos.clear();
        self.hojas.clear();
        (self.copiar, self.buscar) = (None, None);
    }

    /// Si no hay nada que mostrar. Eso va siempre antes que todo lo demás.
    fn sin_apuro(&self) -> bool {
        self.abrir.is_none() && self.pintar.is_none()
    }

    fn quieto(&self) -> bool {
        self.sin_apuro()
            && self.textos.is_empty()
            && self.copiar.is_none()
            && self.buscar.is_none()
            && self.hojas.is_empty()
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
        Self::con_noticia(pdfium, |_| {}, avisar)
    }

    /// `cargado` recibe por qué no se pudo cargar PDFium, o nada si salió bien.
    pub(crate) fn con_noticia(
        pdfium: PathBuf,
        cargado: impl Fn(Option<String>) + Send + 'static,
        avisar: impl Fn(Respuesta) + Send + 'static,
    ) -> Self {
        let mesa = Arc::new(Mesa::default());
        let suya = mesa.clone();
        let hilo = std::thread::Builder::new()
            .name("pdfium".into())
            // Los PDF pueden anidar formas muy adentro.
            .stack_size(8 << 20)
            .spawn(move || insistir(&suya, &pdfium, &cargado, &avisar))
            .expect("no se pudo crear el hilo de PDFium");
        Self { mesa, hilo: Some(hilo) }
    }

    /// Cambia de documento y pide su primera página. Devuelve el turno de las respuestas.
    pub fn abrir(&self, documento: impl Into<Apertura>, pedido: Pedido) -> u64 {
        let Apertura { ruta, clave } = documento.into();
        self.encargar(None, |p| p.otro_documento(Origen::Ruta(ruta), clave, Some(pedido)))
    }

    /// Lo mismo, con el turno que ya eligió la ventana. Sin pedido, es para imprimirlo.
    pub(crate) fn abrir_archivo(
        &self,
        turno: u64,
        archivo: File,
        clave: Option<String>,
        pedido: Option<Pedido>,
    ) {
        self.encargar(Some(turno), |p| p.otro_documento(Origen::Archivo(archivo), clave, pedido));
    }

    pub(crate) fn pedir_en(&self, turno: u64, pedido: Pedido) {
        self.encargar(Some(turno), |p| p.pintar = Some(pedido));
    }

    /// Otra página u otro encuadre del documento abierto.
    pub fn pedir(&self, pedido: Pedido) -> u64 {
        self.encargar(None, |p| p.pintar = Some(pedido))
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

    pub(crate) fn hoja(&self, pagina: usize, papel: Papel) {
        self.agregar(|p| p.hojas.push_back((pagina, papel)));
    }

    /// Algo que no cambia lo que se está mostrando.
    fn agregar(&self, cambio: impl FnOnce(&mut Pendiente)) {
        cambio(&mut self.mesa.pendiente.lock().unwrap());
        self.mesa.hay.notify_all();
    }

    fn encargar(&self, turno: Option<u64>, cambio: impl FnOnce(&mut Pendiente)) -> u64 {
        let mut p = self.mesa.pendiente.lock().unwrap();
        cambio(&mut p);
        // Con el candado puesto: así el turno siempre corresponde a lo que hay en la mesa.
        let turno = turno.unwrap_or_else(|| self.mesa.turno.load(Ordering::SeqCst) + 1);
        self.mesa.turno.store(turno, Ordering::SeqCst);
        self.mesa.hay.notify_all();
        turno
    }
}

impl Drop for Trabajador {
    fn drop(&mut self) {
        self.encargar(None, |p| p.fin = true);
        _ = self.hilo.take().map(|h| h.join());
    }
}

/// Un documento que haga caer a este hilo no puede dejar a la ventana esperando para siempre: se dice
/// que no se pudo abrir y se empieza de nuevo.
fn insistir(
    mesa: &Mesa,
    pdfium: &Path,
    cargado: &impl Fn(Option<String>),
    avisar: &impl Fn(Respuesta),
) {
    let intento = || trabajar(mesa, pdfium, cargado, avisar);
    while std::panic::catch_unwind(AssertUnwindSafe(intento)).is_err() {
        let turno = mesa.turno.load(Ordering::SeqCst);
        avisar(Respuesta::Fallo { turno, fallo: Fallo::Danado });
    }
}

fn trabajar(
    mesa: &Mesa,
    pdfium: &Path,
    cargado: &impl Fn(Option<String>),
    avisar: &impl Fn(Respuesta),
) {
    marcar("motor_inicio");
    let motor = Motor::cargar(pdfium);
    marcar("motor_listo");
    cargado(motor.as_ref().err().map(|f| match f {
        Fallo::Motor(que) => que.clone(),
        otro => format!("{otro:?}"),
    }));
    let mut abierto: Option<Documento> = None;
    // Lo entregado hace poco, y el último pedido que había en ese momento.
    let mut entregado: Vec<(u64, Pieza)> = Vec::new();
    let mut buscando: Option<Buscando> = None;
    let mut copiando: Option<Copiando> = None;
    let mut recordado = Recordado::default();
    loop {
        let (abrir, para_papel, pintar, turno, tarea) = {
            let mut p = mesa.pendiente.lock().unwrap();
            let ocupado = buscando.is_some() || copiando.is_some();
            while !p.fin && !ocupado && p.quieto() {
                p = mesa.hay.wait(p).unwrap();
            }
            if p.fin {
                return;
            }
            // Si hay algo por abrir, lo buscado es de ese documento: tiene que esperarlo.
            if p.sin_apuro() {
                if let Some(b) = p.buscar.take() {
                    buscando = b.map(Buscando::nueva);
                }
                if let Some(c) = p.copiar.take() {
                    copiando = Some(Copiando { que: c, texto: String::new() });
                }
            }
            // Lo que se está leyendo va primero. De lo demás, un paso por vuelta.
            let tarea = if !p.sin_apuro() {
                Tarea::Leer
            } else if let Some(n) = p.textos.pop_front() {
                Tarea::Texto(n)
            } else if copiando.is_some() {
                Tarea::Copiar
            } else if buscando.is_some() {
                Tarea::Buscar
            } else if let Some((n, papel)) = p.hojas.pop_front() {
                Tarea::Hoja(n, papel)
            } else {
                continue;
            };
            let turno = mesa.turno.load(Ordering::SeqCst);
            (p.abrir.take(), p.para_papel, p.pintar.take(), turno, tarea)
        };
        match tarea {
            Tarea::Leer => {}
            Tarea::Texto(pagina) => {
                if let Some(texto) = abierto.as_mut().and_then(|d| d.texto_y_enlaces(pagina).ok()) {
                    avisar(Respuesta::Texto { turno, pagina, texto });
                }
                continue;
            }
            Tarea::Copiar => {
                let c = copiando.as_mut().unwrap();
                if abierto.as_mut().is_none_or(|d| c.otra(d)) {
                    let texto = copiando.take().and_then(|c| c.entero());
                    avisar(Respuesta::Copia { turno, texto });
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
            Tarea::Hoja(pagina, papel) => {
                let hecha = abierto.as_mut().ok_or(Fallo::Danado).and_then(|d| {
                    let medida = d.hoja(pagina)?;
                    let ((_, _, ancho, alto), giro) = en_papel(medida, papel);
                    Ok((medida, d.para_papel(pagina, (ancho, alto), giro)?))
                });
                avisar(match hecha {
                    Ok((medida, dibujo)) => Respuesta::Hoja { turno, pagina, medida, dibujo },
                    Err(fallo) => Respuesta::Fallo { turno, fallo },
                });
                continue;
            }
        }
        let mut recien_abierto = false;
        if let Some((origen, clave)) = abrir {
            // Primero se cierra el anterior: nunca hay dos en memoria.
            abierto = None;
            (buscando, copiando, recordado) = (None, None, Recordado::default());
            entregado.clear();
            marcar("documento_inicio");
            let motor = motor.as_ref().map_err(Clone::clone);
            if para_papel {
                // Ahí no se puede corregir una fuente después: se empieza con todas a mano.
                _ = motor.as_ref().map(|m| m.listar_fuentes());
            }
            let documento = motor.and_then(|m| match origen {
                Origen::Ruta(ruta) => m.abrir(&ruta, clave.as_deref()),
                Origen::Archivo(archivo) => m.abrir_archivo(archivo, clave.as_deref()),
            });
            match documento {
                Ok(d) => {
                    marcar("documento_abierto");
                    let firmado = d.firmado();
                    let (paginas, imprimible, copiable) =
                        (d.paginas(), d.imprimible(), d.copiable());
                    avisar(Respuesta::Abierto {
                        turno,
                        paginas,
                        firmado,
                        imprimible,
                        copiable,
                        edicion: d.edicion(),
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
        if let Some(d) = abierto.as_ref().filter(|d| recien_abierto && !para_papel && d.firmado()) {
            let ((firmas, archivo), contrasena) = (d.firmas(), d.contrasena());
            avisar(Respuesta::Firmas { turno, firmas, archivo, contrasena });
        }
    }
}

enum Tarea {
    /// Abrir o dibujar.
    Leer,
    Texto(usize),
    Copiar,
    Buscar,
    Hoja(usize, Papel),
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
    texto: String,
}

impl Copiando {
    /// Un pedazo sin avisar sería peor que nada.
    fn entero(self) -> Option<String> {
        (self.texto.len() <= COPIA_MAXIMA).then_some(self.texto)
    }

    /// Agrega una página. Devuelve si era la última.
    fn otra(&mut self, d: &mut Documento) -> bool {
        let (n, desde) = self.que.start;
        let ultima = self.que.end.0.min(d.paginas() - 1);
        if n > ultima || self.texto.len() > COPIA_MAXIMA {
            return true;
        }
        if let Ok(t) = d.texto(n) {
            let hasta = if n == self.que.end.0 { self.que.end.1 } else { t.largo() };
            self.texto.push_str(&t.copiar(desde..hasta));
        }
        if n < ultima && !self.texto.is_empty() && !self.texto.ends_with('\n') {
            self.texto.push_str("\r\n");
        }
        self.que.start = (n + 1, 0);
        n == ultima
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
