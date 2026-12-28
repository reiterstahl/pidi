//! PDFium en otro proceso, para que un documento que lo engañe no llegue a nada de la persona.
//!
//! La ventana abre el archivo y se lo presta al motor, que no conoce rutas ni puede abrir otros. Cada
//! documento tiene su propio motor: el que leyó uno no vuelve a usarse. Lo que contesta el motor se
//! revisa como si lo hubiera escrito el documento.
//!
//! Cómo se crea y se encierra ese proceso lo sabe cada sistema. Acá está lo que se dicen.

use crate::complemento::Edicion;
use crate::imprenta::{Imprenta, Impresion};
use crate::mensajes::{Dicho, Enlaces, Orden, mandar, recibir};
use crate::motor::{Fallo, Mapa, de_lectura};
use crate::papel::{Como, Dibujo};
use crate::texto::{Lugar, Texto};
use crate::tiempos::{self, marcar_en};
use crate::trabajador::{Apertura, Pedido, Respuesta, Trabajador};
use crate::vista::Pieza;
use std::any::Any;
use std::fs::File;
use std::io::{self, Read, Write};
use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Lo que puede hacer el proceso del motor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encierro {
    /// Nada más que leer lo que se le presta y contestar.
    Completo,
    /// Solo aparte. Es lo que queda si el sistema no pudo encerrarlo: Pidi tiene que abrir igual.
    Parcial,
}

pub type Prestar = Box<dyn Fn(&File) -> io::Result<u64> + Send + Sync>;

/// El proceso de un motor, visto desde la ventana.
pub struct Proceso {
    pub ordenes: Box<dyn Write + Send>,
    pub dichos: Box<dyn Read + Send>,
    pub pizarra: Pizarra,
    /// Le presta un archivo, y dice con qué número lo conoce.
    pub prestar: Prestar,
    /// Lo termina ya, esté haciendo lo que esté haciendo.
    pub terminar: Box<dyn Fn() + Send + Sync>,
}

/// Memoria que ven los dos procesos, por donde pasan los píxeles.
pub struct Pizarra {
    donde: *mut u8,
    largo: usize,
    _duenio: Box<dyn Any + Send>,
}

// SAFETY: es memoria sin formato, y solo se copia desde y hacia ella.
unsafe impl Send for Pizarra {}

impl Pizarra {
    /// # Safety
    /// `donde` tiene que poder leerse y escribirse, a lo largo de `largo` bytes, mientras exista
    /// `duenio`.
    pub unsafe fn nueva(donde: *mut u8, largo: usize, duenio: Box<dyn Any + Send>) -> Self {
        Self { donde, largo, _duenio: duenio }
    }

    fn escribir(&self, que: &[u8]) {
        assert!(que.len() <= self.largo);
        // SAFETY: entra, y no se crea ninguna referencia a esa memoria: el otro lado también la usa.
        unsafe { std::ptr::copy_nonoverlapping(que.as_ptr(), self.donde, que.len()) }
    }

    /// Agrega lo primero que hay. El motor podría cambiarlo justo ahora, y no importa: son píxeles.
    fn leer(&self, largo: usize, a: &mut Vec<u8>) {
        assert!(largo <= self.largo);
        a.reserve(largo);
        // SAFETY: entra en los dos lados, y después de copiar ya está inicializado.
        unsafe {
            std::ptr::copy_nonoverlapping(self.donde, a.as_mut_ptr().add(a.len()), largo);
            a.set_len(a.len() + largo);
        }
    }
}

pub(crate) type Avisar = Arc<dyn Fn(Respuesta) + Send + Sync>;

/// Cómo se hace un motor, y con qué encierro.
pub(crate) struct Fabrica {
    crear: Box<dyn Fn(Encierro) -> io::Result<Proceso> + Send + Sync>,
    /// En este sistema no se pudo encerrar del todo.
    parcial: AtomicBool,
}

impl Fabrica {
    pub fn encierro(&self) -> Encierro {
        let parcial = self.parcial.load(Ordering::SeqCst);
        if parcial { Encierro::Parcial } else { Encierro::Completo }
    }

    /// De acá en más, solo aparte.
    fn ceder(&self) {
        self.parcial.store(true, Ordering::SeqCst);
    }

    pub fn otro(&self) -> io::Result<Proceso> {
        let encierro = self.encierro();
        match (self.crear)(encierro) {
            Err(_) if encierro == Encierro::Completo => {
                self.ceder();
                (self.crear)(Encierro::Parcial)
            }
            p => p,
        }
    }
}

pub(crate) fn tomar<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Se usa igual que `Trabajador`, con el motor en otro proceso.
pub struct Aislado {
    comun: Arc<Comun>,
    pasos: Sender<Paso>,
    imprenta: Imprenta,
}

struct Comun {
    avisar: Avisar,
    turno: AtomicU64,
    /// El turno del último documento que se pidió abrir.
    apertura: AtomicU64,
    actual: Mutex<Option<Arc<Motor>>>,
}

enum Paso {
    Abrir(Reciente),
    Orden(Orden),
    /// Ese motor terminó sin haber podido cargar PDFium.
    NoCargo(Arc<Motor>, String),
    Fin,
}

/// Lo último que se pidió, por si hay que repetírselo a otro motor.
struct Reciente {
    turno: u64,
    documento: Apertura,
    pedido: Pedido,
}

/// Lo que se sabe del documento sin preguntarle al motor.
struct Prestado {
    archivo: File,
    edicion: Edicion,
    clave: String,
}

/// Un proceso, y lo que se le mandó.
struct Motor {
    ordenes: Mutex<Box<dyn Write + Send>>,
    prestar: Prestar,
    terminar: Box<dyn Fn() + Send + Sync>,
    prestado: Mutex<Option<Prestado>>,
    /// Ya tuvo su documento.
    usado: AtomicBool,
    vive: AtomicBool,
    /// El último turno que conoce: si nombra uno mayor, miente.
    hasta: AtomicU64,
}

impl Motor {
    fn decir(&self, o: &Orden) {
        // Si ya no está, lo cuenta quien lo escucha.
        _ = mandar(&mut **tomar(&self.ordenes), o);
    }

    /// Devuelve si todavía vivía.
    fn matar(&self) -> bool {
        let vivia = self.vive.swap(false, Ordering::SeqCst);
        (self.terminar)();
        vivia
    }
}

impl Aislado {
    /// Empieza a crear el motor de inmediato. `avisar` se llama desde otro hilo.
    pub fn nuevo(
        crear: impl Fn(Encierro) -> io::Result<Proceso> + Send + Sync + 'static,
        avisar: impl Fn(Respuesta) + Send + Sync + 'static,
    ) -> Self {
        let fabrica = Arc::new(Fabrica { crear: Box::new(crear), parcial: AtomicBool::new(false) });
        let comun = Arc::new(Comun {
            avisar: Arc::new(avisar),
            turno: AtomicU64::new(0),
            apertura: AtomicU64::new(0),
            actual: Mutex::new(None),
        });
        let (pasos, llegan) = mpsc::channel();
        let (suyo, suya, vuelta) = (comun.clone(), fabrica.clone(), pasos.clone());
        std::thread::Builder::new()
            .name("motores".into())
            .spawn(move || Encargado::nuevo(suyo, suya, vuelta).trabajar(&llegan))
            .expect("no se pudo crear el hilo de los motores");
        let imprenta = Imprenta::nueva(fabrica, comun.avisar.clone());
        Self { comun, pasos, imprenta }
    }

    /// Cambia de documento y pide su primera página. Devuelve el turno de las respuestas.
    pub fn abrir(&self, documento: impl Into<Apertura>, pedido: Pedido) -> u64 {
        // El anterior se corta acá mismo: aunque se haya quedado pensando, no demora a este.
        let actual = tomar(&self.comun.actual);
        if let Some(m) = actual.as_ref().filter(|m| m.usado.load(Ordering::SeqCst)) {
            m.matar();
        }
        let turno = self.otro_turno();
        self.comun.apertura.store(turno, Ordering::SeqCst);
        self.pasar(Paso::Abrir(Reciente { turno, documento: documento.into(), pedido }));
        turno
    }

    /// Otra página u otro encuadre del documento abierto.
    pub fn pedir(&self, pedido: Pedido) -> u64 {
        let turno = self.otro_turno();
        self.pasar(Paso::Orden(Orden::Pintar { turno, pedido }));
        turno
    }

    /// Pide el texto de esas páginas. Reemplaza a lo que se haya pedido antes.
    pub fn textos(&self, paginas: impl IntoIterator<Item = usize>) {
        self.pasar(Paso::Orden(Orden::Textos { paginas: paginas.into_iter().collect() }));
    }

    pub fn copiar(&self, que: Range<Lugar>) {
        self.pasar(Paso::Orden(Orden::Copiar { que }));
    }

    /// Busca en todo el documento, empezando por una página. Reemplaza a la búsqueda anterior.
    pub fn buscar(&self, numero: u64, que: &str, desde: usize) {
        self.pasar(Paso::Orden(Orden::Buscar { numero, que: que.into(), desde }));
    }

    pub fn dejar_de_buscar(&self) {
        self.pasar(Paso::Orden(Orden::DejarDeBuscar {}));
    }

    /// Lo manda página por página, sin demorar lo que se está leyendo.
    pub fn imprimir(&self, i: Impresion) {
        self.imprenta.encargar(i);
    }

    /// Vuelve cuando ya salió todo.
    pub fn esperar_impresiones(&self) {
        self.imprenta.esperar();
    }

    fn otro_turno(&self) -> u64 {
        self.comun.turno.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn pasar(&self, p: Paso) {
        // El encargado vive tanto como esto.
        _ = self.pasos.send(p);
    }
}

impl Drop for Aislado {
    fn drop(&mut self) {
        self.pasar(Paso::Fin);
        if let Some(m) = &*tomar(&self.comun.actual) {
            m.matar();
        }
    }
}

/// El hilo que crea los motores y les pasa los pedidos.
struct Encargado {
    comun: Arc<Comun>,
    fabrica: Arc<Fabrica>,
    pasos: Sender<Paso>,
    reciente: Option<Reciente>,
    /// Por qué no hay motor, si ya se probó todo.
    sin_motor: Option<String>,
}

impl Encargado {
    fn nuevo(comun: Arc<Comun>, fabrica: Arc<Fabrica>, pasos: Sender<Paso>) -> Self {
        Self { comun, fabrica, pasos, reciente: None, sin_motor: None }
    }

    fn trabajar(mut self, llegan: &Receiver<Paso>) {
        // El primero se prepara sin esperar a que haya un documento.
        let mut motor = self.otro();
        for paso in llegan {
            match paso {
                Paso::Abrir(r) => {
                    // Si ya se pidió otro, este no llegó a interesar.
                    if r.turno < self.comun.apertura.load(Ordering::SeqCst) {
                        continue;
                    }
                    let sirve = |m: &&Arc<Motor>| {
                        m.vive.load(Ordering::SeqCst) && !m.usado.load(Ordering::SeqCst)
                    };
                    if motor.as_ref().filter(sirve).is_none() {
                        motor.inspect(|m| _ = m.matar());
                        motor = self.otro();
                    }
                    self.reciente = Some(r);
                    self.entregar(motor.as_deref());
                }
                Paso::Orden(o) => {
                    let Some(m) = &motor else { continue };
                    if let Orden::Pintar { turno, pedido } = &o {
                        m.hasta.store(*turno, Ordering::SeqCst);
                        if let Some(r) = &mut self.reciente {
                            (r.turno, r.pedido) = (*turno, pedido.clone());
                        }
                        // Nadie va a contestar.
                        if m.usado.load(Ordering::SeqCst) && !m.vive.load(Ordering::SeqCst) {
                            self.fallar(*turno, Fallo::Danado);
                        }
                    }
                    m.decir(&o);
                }
                Paso::NoCargo(cual, motivo) => {
                    if !motor.as_ref().is_some_and(|m| Arc::ptr_eq(m, &cual)) {
                        continue;
                    }
                    cual.matar();
                    motor = if self.fabrica.encierro() == Encierro::Completo {
                        self.fabrica.ceder();
                        self.otro()
                    } else {
                        self.sin_motor = Some(motivo);
                        None
                    };
                    if cual.usado.load(Ordering::SeqCst) {
                        self.entregar(motor.as_deref());
                    }
                }
                Paso::Fin => break,
            }
        }
        motor.inspect(|m| _ = m.matar());
    }

    fn fallar(&self, turno: u64, fallo: Fallo) {
        (self.comun.avisar)(Respuesta::Fallo { turno, fallo });
    }

    /// Crea un motor y se pone a escucharlo.
    fn otro(&mut self) -> Option<Arc<Motor>> {
        if self.sin_motor.is_some() {
            return None;
        }
        let p = self.fabrica.otro().map_err(|e| self.sin_motor = Some(e.to_string())).ok()?;
        let motor = Arc::new(Motor {
            ordenes: Mutex::new(p.ordenes),
            prestar: p.prestar,
            terminar: p.terminar,
            prestado: Mutex::new(None),
            usado: AtomicBool::new(false),
            vive: AtomicBool::new(true),
            hasta: AtomicU64::new(0),
        });
        *tomar(&self.comun.actual) = Some(motor.clone());
        let o = Oyente {
            motor: motor.clone(),
            avisar: self.comun.avisar.clone(),
            dichos: p.dichos,
            pizarra: p.pizarra,
            paginas: 0,
        };
        let pasos = self.pasos.clone();
        std::thread::spawn(move || o.escuchar(&pasos));
        Some(motor)
    }

    /// Le da a un motor nuevo el último documento que se pidió.
    fn entregar(&self, motor: Option<&Motor>) {
        let Some(Reciente { turno, documento, pedido }) = &self.reciente else { return };
        let turno = *turno;
        let Some(motor) = motor else {
            let motivo = self.sin_motor.clone().unwrap_or_default();
            return self.fallar(turno, Fallo::Motor(motivo));
        };
        let prestar = || {
            let archivo = File::open(&documento.ruta)?;
            let datos = archivo.metadata()?;
            if !datos.is_file() {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let numero = (motor.prestar)(&archivo)?;
            Ok((numero, archivo, Edicion::de(&datos)))
        };
        motor.hasta.store(turno, Ordering::SeqCst);
        let (numero, archivo, edicion) = match prestar() {
            Ok(p) => p,
            Err(e) => return self.fallar(turno, de_lectura(e)),
        };
        let clave = documento.clave.clone();
        *tomar(&motor.prestado) =
            Some(Prestado { archivo, edicion, clave: clave.clone().unwrap_or_default() });
        motor.usado.store(true, Ordering::SeqCst);
        motor.decir(&Orden::Abrir { turno, archivo: numero, clave, pedido: Some(pedido.clone()) });
    }
}

/// Ningún pedazo de página se acerca a esto: es una pantalla de 8K, con lo que la rodea.
const PIXELES_MAXIMOS: usize = 512 << 20;

/// El hilo que recibe lo que dice un motor.
struct Oyente {
    motor: Arc<Motor>,
    avisar: Avisar,
    dichos: Box<dyn Read + Send>,
    pizarra: Pizarra,
    /// Cuántas dijo que tiene el documento.
    paginas: usize,
}

impl Oyente {
    fn escuchar(mut self, pasos: &Sender<Paso>) {
        let mut cargo = false;
        let motivo = loop {
            match recibir(&mut *self.dichos) {
                Ok(Dicho::Cargado { fallo: None }) => cargo = true,
                Ok(Dicho::Cargado { fallo: Some(motivo) }) => break motivo,
                Ok(d) => {
                    if let Err(e) = self.atender(d) {
                        break e.to_string();
                    }
                }
                Err(e) => break e.to_string(),
            }
        };
        if !self.motor.vive.load(Ordering::SeqCst) {
            return;
        }
        if !cargo {
            _ = pasos.send(Paso::NoCargo(self.motor, motivo));
        } else if self.motor.matar() && self.motor.usado.load(Ordering::SeqCst) {
            // Se cayó, o dijo algo que no puede ser. Con su turno: si ya se pidió otro documento, a
            // nadie le importa.
            let turno = self.motor.hasta.load(Ordering::SeqCst);
            (self.avisar)(Respuesta::Fallo { turno, fallo: Fallo::Danado });
        }
    }

    fn atender(&mut self, d: Dicho) -> io::Result<()> {
        let mal = || Err(io::Error::from(io::ErrorKind::InvalidData));
        let hasta = self.motor.hasta.load(Ordering::SeqCst);
        let hay = self.paginas;
        let r = match d {
            Dicho::Abierto { turno, paginas, firmado, imprimible, copiable } => {
                if paginas == 0 || paginas > i32::MAX as usize {
                    return mal();
                }
                self.paginas = paginas;
                let prestado = tomar(&self.motor.prestado);
                let Some(Prestado { edicion, .. }) = *prestado else { return mal() };
                Respuesta::Abierto { turno, paginas, firmado, imprimible, copiable, edicion }
            }
            Dicho::Lugar { turno, fila, encuadre, hojas } => {
                if fila >= hay || hojas.iter().any(|(n, _)| *n >= hay) {
                    return mal();
                }
                Respuesta::Lugar { turno, fila, encuadre, hojas }
            }
            Dicho::Pagina { turno, pieza, hay: dibujada } => {
                if pieza.pagina >= hay || turno > hasta {
                    return mal();
                }
                let mapa = if dibujada { Some(self.mapa(&pieza)?) } else { None };
                Respuesta::Pagina { turno, pieza, mapa }
            }
            Dicho::Firmas { turno, firmas } => {
                let prestado = tomar(&self.motor.prestado);
                let Some(p) = prestado.as_ref() else { return mal() };
                let (archivo, contrasena) = (p.archivo.try_clone(), p.clave.clone());
                Respuesta::Firmas { turno, firmas, archivo, contrasena }
            }
            Dicho::Texto { turno, pagina, hoja, letras, enlaces } => {
                if pagina >= hay {
                    return mal();
                }
                let texto = Texto::nuevo(hoja, letras).con_enlaces(enlaces.0);
                Respuesta::Texto { turno, pagina, texto }
            }
            Dicho::Hallado { turno, busqueda, pagina, letras, fin } => {
                if pagina >= hay {
                    return mal();
                }
                Respuesta::Hallado { turno, busqueda, pagina, letras, fin }
            }
            Dicho::Copia { turno, texto } => Respuesta::Copia { turno, texto },
            Dicho::Fallo { turno, fallo } => Respuesta::Fallo { turno, fallo },
            Dicho::Marcas { cuales } => {
                let ahora = Instant::now();
                for (n, hace) in cuales {
                    let hace = Duration::from_nanos(hace);
                    if let (Some(n), Some(t)) = (MARCAS.get(n as usize), ahora.checked_sub(hace)) {
                        marcar_en(n, Some(t));
                    }
                }
                return Ok(());
            }
            // Nada de esto se le pidió a este motor.
            Dicho::Cargado { .. } | Dicho::Trozo { .. } | Dicho::Hoja { .. } => return mal(),
        };
        if r.turno() > hasta {
            return mal();
        }
        (self.avisar)(r);
        Ok(())
    }

    /// Los píxeles de una pieza, que llegan por la pizarra.
    fn mapa(&mut self, p: &Pieza) -> io::Result<Mapa> {
        let mal = || io::Error::from(io::ErrorKind::InvalidData);
        let lado = |v: i32| usize::try_from(v).map_err(|_| mal());
        let (ancho, alto) = (lado(p.ancho)?, lado(p.alto)?);
        let largo = ancho.checked_mul(alto).and_then(|n| n.checked_mul(4));
        let largo = largo.filter(|n| *n <= PIXELES_MAXIMOS).ok_or_else(mal)?;
        let Self { motor, dichos, pizarra, .. } = self;
        let pixeles = traer(&mut **dichos, pizarra, largo, &|o| motor.decir(o))?;
        Ok(Mapa { x: p.x, y: p.y, ancho, alto, pixeles })
    }
}

/// Junta lo que el motor va dejando en la pizarra. Quien llama ya revisó que ese largo sea posible.
pub(crate) fn traer(
    dichos: &mut dyn Read,
    pizarra: &Pizarra,
    largo: usize,
    decir: &dyn Fn(&Orden),
) -> io::Result<Vec<u8>> {
    let mut todo = Vec::with_capacity(largo.min(64 << 20));
    while todo.len() < largo {
        match recibir(dichos)? {
            Dicho::Trozo { largo: n } if n > 0 && n <= pizarra.largo && n <= largo - todo.len() => {
                pizarra.leer(n, &mut todo);
                decir(&Orden::Siga {});
            }
            _ => return Err(io::ErrorKind::InvalidData.into()),
        }
    }
    Ok(todo)
}

/// Las que interesan de lo que pasa en el motor. Entre procesos se nombran por su lugar.
const MARCAS: [&str; 9] = [
    "motor_inicio",
    "motor_en_memoria",
    "motor_listo",
    "documento_inicio",
    "documento_abierto",
    "pagina_interpretada",
    "dibujo_inicio",
    "dibujo_fin",
    "lista_de_fuentes_pedida",
];

/// Lo que hace el proceso del motor, de principio a fin. Vuelve cuando la ventana ya no está.
/// `archivo` convierte el número de uno prestado en el archivo.
pub fn servir(
    mut ordenes: impl Read,
    dichos: impl Write + Send + 'static,
    pizarra: Pizarra,
    pdfium: PathBuf,
    archivo: impl Fn(u64) -> File,
) {
    let boca = Arc::new(Boca {
        dichos: Mutex::new(Box::new(dichos)),
        leido: Mutex::new(Some(false)),
        hay: Condvar::new(),
    });
    let (una, otra) = (boca.clone(), boca.clone());
    let t = Trabajador::con_noticia(
        pdfium,
        move |fallo| una.decir(&Dicho::Cargado { fallo }),
        move |r| otra.contestar(r, &pizarra),
    );
    while let Ok(o) = recibir(&mut ordenes) {
        match o {
            Orden::Abrir { turno, archivo: n, clave, pedido } => {
                t.abrir_archivo(turno, archivo(n), clave, pedido)
            }
            Orden::Pintar { turno, pedido } => t.pedir_en(turno, pedido),
            Orden::Textos { paginas } => t.textos(paginas),
            Orden::Copiar { que } => t.copiar(que),
            Orden::Buscar { numero, que, desde } => t.buscar(numero, &que, desde),
            Orden::DejarDeBuscar {} => t.dejar_de_buscar(),
            Orden::Siga {} => boca.siga(Some(true)),
            Orden::Hoja { pagina, papel } => t.hoja(pagina, papel),
        }
    }
    // Que nadie se quede esperando a que lean.
    boca.siga(None);
}

/// Por donde contesta el motor.
struct Boca {
    dichos: Mutex<Box<dyn Write + Send>>,
    /// Si la ventana ya leyó la pizarra. `None` cuando no va a leer más.
    leido: Mutex<Option<bool>>,
    hay: Condvar,
}

impl Boca {
    fn decir(&self, d: &Dicho) {
        // Si la ventana ya no está, este proceso está por terminar.
        _ = mandar(&mut **tomar(&self.dichos), d);
    }

    fn siga(&self, como: Option<bool>) {
        let mut l = tomar(&self.leido);
        if l.is_some() {
            *l = como;
        }
        self.hay.notify_all();
    }

    fn contestar(&self, r: Respuesta, pizarra: &Pizarra) {
        self.decir(&match r {
            Respuesta::Abierto { turno, paginas, firmado, imprimible, copiable, edicion: _ } => {
                Dicho::Abierto { turno, paginas, firmado, imprimible, copiable }
            }
            Respuesta::Lugar { turno, fila, encuadre, hojas } => {
                Dicho::Lugar { turno, fila, encuadre, hojas }
            }
            Respuesta::Pagina { turno, pieza, mapa } => {
                if tiempos::encendido() {
                    let marca = |(n, hace): (&str, Duration)| {
                        let lugar = MARCAS.iter().position(|m| *m == n)?;
                        Some((lugar as u8, hace.as_nanos() as u64))
                    };
                    let cuales = tiempos::hace().into_iter().filter_map(marca).collect();
                    self.decir(&Dicho::Marcas { cuales });
                }
                self.decir(&Dicho::Pagina { turno, pieza, hay: mapa.is_some() });
                if let Some(m) = mapa {
                    self.mostrar(&m.pixeles, pizarra);
                }
                return;
            }
            Respuesta::Firmas { turno, firmas, .. } => {
                // Con más que esto no entran en un mensaje, y ninguna firma pesa tanto.
                let peso: usize = firmas.iter().map(|f| f.contenido.len()).sum();
                Dicho::Firmas { turno, firmas: if peso <= 64 << 20 { firmas } else { vec![] } }
            }
            Respuesta::Texto { turno, pagina, texto } => {
                let (hoja, letras) = (texto.hoja, texto.letras().to_vec());
                Dicho::Texto { turno, pagina, hoja, letras, enlaces: Enlaces(texto.enlaces) }
            }
            Respuesta::Hallado { turno, busqueda, pagina, letras, fin } => {
                Dicho::Hallado { turno, busqueda, pagina, letras, fin }
            }
            Respuesta::Copia { turno, texto } => Dicho::Copia { turno, texto },
            Respuesta::Fallo { turno, fallo } => Dicho::Fallo { turno, fallo },
            Respuesta::Hoja { turno, pagina, medida, dibujo: Dibujo { ancho, alto, como } } => {
                let (trazos, datos) = match &como {
                    Como::Trazos(b) => (Some(b.len()), b),
                    Como::Puntos(b) => (None, b),
                };
                self.decir(&Dicho::Hoja { turno, pagina, medida, ancho, alto, trazos });
                return self.mostrar(datos, pizarra);
            }
            // Eso lo dice la ventana, que es la que tiene la impresora.
            Respuesta::Impresa { .. } => return,
        });
    }

    fn mostrar(&self, que: &[u8], pizarra: &Pizarra) {
        for trozo in que.chunks(pizarra.largo) {
            pizarra.escribir(trozo);
            self.decir(&Dicho::Trozo { largo: trozo.len() });
            let l = tomar(&self.leido);
            let espera = self.hay.wait_while(l, |l| *l == Some(false));
            let mut l = espera.unwrap_or_else(PoisonError::into_inner);
            match &mut *l {
                Some(leido) => *leido = false,
                None => return,
            }
        }
    }
}
