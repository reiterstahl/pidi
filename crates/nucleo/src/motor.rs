//! PDFium detrás de una interfaz segura. No admite varios hilos: todo ocurre en el que lo cargó.

use crate::archivo::{Lector, pedir};
use crate::complemento::Edicion;
use crate::firmas::Firma;
use crate::formato::{Clase, Escrito, Estilo, Estilos};
use crate::fuentes;
use crate::indice::{self, Marcador, Meta};
use crate::pdfium::*;
use crate::texto::{Caja, Destino, Enlace, Letra, Texto, signo};
use crate::tiempos::{marcar, marcar_en};
use crate::trabajador::Apertura;
use crate::vista::{Pieza, Puesto, medida};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString, c_char, c_double, c_float, c_int, c_ulong, c_void};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// PDFium guarda su estado en variables globales: hay uno por proceso, y lo usa un hilo a la vez. Los
/// demás hacen fila, y entran en el orden en que llegaron: el candado común puede darle siempre el
/// paso al mismo.
static FILA: Fila =
    Fila { quienes: Mutex::new(Quienes { proximo: 0, pasa: 0, motores: 0 }), hay: Condvar::new() };

struct Fila {
    quienes: Mutex<Quienes>,
    hay: Condvar,
}

struct Quienes {
    /// El número del que llegue ahora, y el del que está usando PDFium.
    proximo: u64,
    pasa: u64,
    /// Cuántos lo tienen cargado.
    motores: usize,
}

/// Mientras exista, PDFium es de este hilo.
struct Pase(std::marker::PhantomData<*const ()>);

impl Pase {
    fn mirar() -> MutexGuard<'static, Quienes> {
        FILA.quienes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tomar() -> Self {
        let mut q = Self::mirar();
        let numero = q.proximo;
        q.proximo += 1;
        let q = FILA.hay.wait_while(q, |q| q.pasa != numero);
        drop(q.unwrap_or_else(PoisonError::into_inner));
        Self(std::marker::PhantomData)
    }
}

impl Drop for Pase {
    fn drop(&mut self) {
        Self::mirar().pasa += 1;
        FILA.hay.notify_all();
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallo {
    NoExiste,
    SinPermiso,
    /// No se pudo leer, con lo que dijo el sistema.
    Lectura(String),
    Vacio,
    /// Pide una contraseña, o la que se dio no es.
    Protegido,
    /// Usa un cifrado que PDFium no conoce.
    CifradoDesconocido,
    Danado,
    DemasiadoGrande,
    /// La página, contando desde cero, no se pudo mostrar. Las demás pueden estar bien.
    Pagina(usize),
    /// Falta PDFium o no es el esperado.
    Motor(String),
}

/// Un pedazo dibujado de una página, en BGRX y con las filas de arriba hacia abajo.
pub struct Mapa {
    /// Dónde empieza, desde la esquina de la página.
    pub x: i32,
    pub y: i32,
    pub ancho: usize,
    pub alto: usize,
    pub pixeles: Vec<u8>,
}

struct Biblioteca {
    api: Api,
    /// Vacío solo durante `Motor::descansar`.
    pase: RefCell<Option<Pase>>,
}

impl Drop for Biblioteca {
    fn drop(&mut self) {
        let quedan = {
            let mut q = Pase::mirar();
            q.motores -= 1;
            q.motores
        };
        if quedan == 0 {
            // SAFETY: cada documento tiene una referencia a su motor, así que ya no queda ninguno. El
            // pase se suelta después: nadie puede estar empezando a usarlo.
            unsafe { (self.api.FPDF_DestroyLibrary)() }
        }
    }
}

pub struct Motor(Rc<Biblioteca>);

impl Motor {
    /// Espera a que ningún otro hilo esté usando PDFium. Desde acá es de este, salvo que descanse.
    pub fn cargar(ruta: &Path) -> Result<Self, Fallo> {
        let pase = Pase::tomar();
        let api = Api::cargar(ruta).map_err(Fallo::Motor)?;
        marcar("motor_en_memoria");
        let primero = {
            let mut q = Pase::mirar();
            q.motores += 1;
            q.motores == 1
        };
        if primero {
            let c = Configuracion {
                version: 2,
                fuentes: std::ptr::null(),
                isolate: std::ptr::null_mut(),
                ranura_v8: 0,
            };
            unsafe { (api.FPDF_InitLibraryWithConfig)(&c) };
            fuentes::evitar_lista(&api);
        }
        Ok(Self(Rc::new(Biblioteca { api, pase: RefCell::new(Some(pase)) })))
    }

    /// Deja que otros usen PDFium mientras se hace otra cosa, y vuelve a la fila. Ahí adentro no se
    /// puede tocar ningún documento: por eso el trabajo se recibe entero y no puede fallar a medias.
    pub(crate) fn descansar<R>(&self, mientras: impl FnOnce() -> R) -> R {
        drop(self.0.pase.take());
        let r = mientras();
        self.0.pase.replace(Some(Pase::tomar()));
        r
    }

    pub fn abrir(&self, ruta: &Path, clave: Option<&str>) -> Result<Documento, Fallo> {
        self.abrir_archivo(std::fs::File::open(ruta).map_err(de_lectura)?, clave)
    }

    pub(crate) fn abrir_una(&self, a: &Apertura) -> Result<Documento, Fallo> {
        match &a.archivo {
            Some(f) => self.abrir_archivo(f.try_clone().map_err(de_lectura)?, a.clave.as_deref()),
            None => self.abrir(&a.ruta, a.clave.as_deref()),
        }
    }

    pub fn abrir_archivo(
        &self,
        archivo: std::fs::File,
        clave: Option<&str>,
    ) -> Result<Documento, Fallo> {
        let lector = Box::new(Lector::nuevo(archivo).map_err(de_lectura)?);
        if lector.largo == 0 {
            return Err(Fallo::Vacio);
        }
        let mut d = Documento {
            biblioteca: self.0.clone(),
            doc: std::ptr::null_mut(),
            formulario: std::ptr::null_mut(),
            acciones: Box::new(AccionesDeFormulario { version: 1, nada: [0; 48] }),
            abiertas: Vec::new(),
            tamanos: HashMap::new(),
            conexion: 0,
            paginas: 0,
            firmado: false,
            // Con un cero en el medio no puede ser la correcta.
            clave: clave.map(CString::new).transpose().map_err(|_| Fallo::Protegido)?,
            lector,
        };
        d.conectar()?;
        Ok(d)
    }

    /// Arma ya la lista de fuentes del sistema, sin esperar a que un documento la necesite.
    pub fn listar_fuentes(&self) {
        fuentes::pedir_lista(&self.0.api);
    }
}

fn de_lectura(e: std::io::Error) -> Fallo {
    match e.kind() {
        std::io::ErrorKind::NotFound => Fallo::NoExiste,
        std::io::ErrorKind::PermissionDenied => Fallo::SinPermiso,
        std::io::ErrorKind::InvalidData => Fallo::Danado,
        _ => Fallo::Lectura(e.to_string()),
    }
}

/// Ningún documento tiene tantas firmas, ni tan pesadas: esto es solo para que no se pueda pedir toda
/// la memoria.
const FIRMAS_MAXIMAS: usize = 200;
const PESO_DE_FIRMA: usize = 16 << 20;
/// En una sola página. Un libro entero no llega a esto.
const LETRAS_MAXIMAS: c_int = 4_000_000;

/// Lo que PDFium entrega en dos pasos: primero cuánto mide y después el contenido. Si no coinciden, o
/// es demasiado, nada.
fn en_dos_pasos<T: Clone + Default>(
    maximo: usize,
    leer: impl Fn(*mut T, c_ulong) -> c_ulong,
) -> Vec<T> {
    let largo = leer(std::ptr::null_mut(), 0);
    if largo as usize > maximo {
        return vec![];
    }
    let mut v = vec![T::default(); largo as usize];
    if leer(v.as_mut_ptr(), largo) == largo { v } else { vec![] }
}

/// Cuántas páginas interpretadas se guardan: las que se ven juntas y alguna más.
const ABIERTAS: usize = 6;

struct Pagina {
    numero: usize,
    puntero: Puntero,
    hoja: (f32, f32),
}

/// El índice de un libro enorme tiene unos miles.
const MARCADORES_MAXIMOS: usize = 10_000;
/// Lo que pesa un título, en bytes.
const TITULO_MAXIMO: usize = 1 << 16;

/// Un índice a medio leer. Es de un solo documento.
#[derive(Default)]
pub struct LeyendoIndice {
    /// Con cuál se empezó. Cero, si todavía no se empezó.
    conexion: u32,
    /// El próximo, al final.
    faltan: Vec<(Puntero, usize)>,
    vistos: HashSet<Puntero>,
    leidos: Vec<Marcador>,
}

impl LeyendoIndice {
    pub fn entero(self) -> Vec<Marcador> {
        self.leidos
    }
}

pub struct Documento {
    biblioteca: Rc<Biblioteca>,
    doc: Puntero,
    formulario: Puntero,
    /// PDFium conserva el puntero mientras exista el formulario.
    acciones: Box<AccionesDeFormulario>,
    /// Las últimas que se vieron, la más nueva al final: así ni el zoom ni ir de una a otra las vuelve
    /// a interpretar.
    abiertas: Vec<Pagina>,
    tamanos: HashMap<usize, (f32, f32)>,
    /// Cuántas veces se lo entregó a PDFium. Lo que apunte a una anterior ya no existe.
    conexion: u32,
    paginas: usize,
    firmado: bool,
    /// Solo en memoria: hace falta si hay que volver a entregarle el archivo a PDFium.
    clave: Option<CString>,
    lector: Box<Lector>,
}

impl Documento {
    /// Le entrega el archivo a PDFium.
    fn conectar(&mut self) -> Result<(), Fallo> {
        let biblioteca = self.biblioteca.clone();
        let api = &biblioteca.api;
        let largo = c_ulong::try_from(self.lector.largo).map_err(|_| Fallo::DemasiadoGrande)?;
        let quien = (&raw mut *self.lector).cast::<c_void>();
        let mut acceso = AccesoArchivo { largo, pedir, quien };
        let clave = self.clave.as_ref().map_or(std::ptr::null(), |c| c.as_ptr());
        // SAFETY: `lector` vive en el documento y se suelta después de cerrarlo.
        let error = unsafe {
            self.doc = (api.FPDF_LoadCustomDocument)(&mut acceso, clave);
            if self.doc.is_null() { (api.FPDF_GetLastError)() } else { 0 }
        };
        if self.doc.is_null() {
            return Err(match error {
                ERROR_CLAVE => Fallo::Protegido,
                ERROR_SEGURIDAD => Fallo::CifradoDesconocido,
                _ => Fallo::Danado,
            });
        }
        self.conexion += 1;
        self.paginas = unsafe { (api.FPDF_GetPageCount)(self.doc) }.max(0) as usize;
        if self.paginas == 0 {
            return Err(Fallo::Danado);
        }
        // Los campos de un formulario se dibujan aparte, y una firma es un campo. Sin formulario, no
        // se paga nada.
        unsafe {
            if (api.FPDF_GetFormType)(self.doc) != 0 {
                self.formulario =
                    (api.FPDFDOC_InitFormFillEnvironment)(self.doc, &mut *self.acciones);
                if !self.formulario.is_null() {
                    (api.FPDF_SetFormFieldHighlightAlpha)(self.formulario, 0);
                }
                let firmado = self.campos_firmados().next().is_some();
                self.firmado = firmado;
            }
        }
        Ok(())
    }

    fn desconectar(&mut self) {
        self.soltar_paginas(0);
        let api = &self.biblioteca.api;
        unsafe {
            if !self.formulario.is_null() {
                (api.FPDFDOC_ExitFormFillEnvironment)(self.formulario);
                self.formulario = std::ptr::null_mut();
            }
            if !self.doc.is_null() {
                (api.FPDF_CloseDocument)(self.doc);
                self.doc = std::ptr::null_mut();
            }
        }
    }

    /// Si apareció una fuente que no es de las básicas, se empieza de nuevo con la lista completa:
    /// PDFium ya guardó el reemplazo que eligió sin ella.
    fn completar_fuentes(&mut self) -> Result<(), Fallo> {
        if fuentes::falta_la_lista() {
            self.desconectar();
            fuentes::pedir_lista(&self.biblioteca.api);
            self.conectar()?;
        }
        Ok(())
    }

    /// Los campos de firma que ya tienen una.
    fn campos_firmados(&self) -> impl Iterator<Item = Puntero> {
        let (api, doc) = (&self.biblioteca.api, self.doc);
        (0..unsafe { (api.FPDF_GetSignatureCount)(doc) })
            .map(move |i| unsafe { (api.FPDF_GetSignatureObject)(doc, i) })
            .filter(|&f| unsafe {
                !f.is_null() && (api.FPDFSignatureObj_GetContents)(f, std::ptr::null_mut(), 0) > 0
            })
    }

    /// Si trae firmas digitales. No dice nada sobre si valen.
    pub fn firmado(&self) -> bool {
        self.firmado
    }

    /// Si trae un índice. Mira solo si hay un primero: no demora la apertura.
    pub fn con_indice(&self) -> bool {
        let primero = self.biblioteca.api.FPDFBookmark_GetFirstChild;
        // SAFETY: el documento está abierto.
        !unsafe { primero(self.doc, std::ptr::null_mut()) }.is_null()
    }

    /// Sigue leyendo el índice hasta `plazo`. Devuelve si ya está entero.
    pub fn leer_indice(&self, l: &mut LeyendoIndice, plazo: Instant) -> bool {
        let api = &self.biblioteca.api;
        if l.conexion != self.conexion {
            *l = LeyendoIndice { conexion: self.conexion, ..LeyendoIndice::default() };
            // SAFETY: el documento está abierto.
            let primero =
                unsafe { (api.FPDFBookmark_GetFirstChild)(self.doc, std::ptr::null_mut()) };
            l.faltan.push((primero, 0));
        }
        while let Some((m, nivel)) = l.faltan.pop() {
            // Un índice dañado puede volver sobre sí mismo.
            if m.is_null() || l.leidos.len() >= MARCADORES_MAXIMOS || !l.vistos.insert(m) {
                continue;
            }
            // SAFETY: `m` es de este documento, que no se volvió a abrir desde que PDFium lo dio.
            unsafe {
                l.faltan.push(((api.FPDFBookmark_GetNextSibling)(self.doc, m), nivel));
                l.faltan.push(((api.FPDFBookmark_GetFirstChild)(self.doc, m), nivel + 1));
                let titulo = en_dos_pasos(TITULO_MAXIMO, |b: *mut u8, n| {
                    (api.FPDFBookmark_GetTitle)(m, b.cast(), n)
                });
                let letras = titulo.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b));
                let letras: Vec<u16> = letras.take_while(|&c| c != 0).collect();
                let mut lugar = (api.FPDFBookmark_GetDest)(self.doc, m);
                if lugar.is_null() {
                    let accion = (api.FPDFBookmark_GetAction)(m);
                    if !accion.is_null() && (api.FPDFAction_GetType)(accion) == ACCION_IR {
                        lugar = (api.FPDFAction_GetDest)(self.doc, accion);
                    }
                }
                l.leidos.push(Marcador {
                    titulo: indice::limpiar(&String::from_utf16_lossy(&letras)),
                    nivel,
                    abierto: (api.FPDFBookmark_GetCount)(m) > 0,
                    meta: meta_de(api, self.doc, lugar),
                });
            }
            if Instant::now() >= plazo {
                return false;
            }
        }
        true
    }

    /// Lo necesario para comprobar las firmas en otro hilo.
    pub fn firmas(&self) -> (Vec<Firma>, std::io::Result<std::fs::File>) {
        let api = &self.biblioteca.api;
        // SAFETY: PDFium escribe solo si lo que hay entra en el lugar que se le da.
        let leer = |f: Puntero| unsafe {
            // Si algo no se pudo leer queda vacío, y una firma así no se puede comprobar.
            let contenido = en_dos_pasos(PESO_DE_FIRMA, |b: *mut u8, n| {
                (api.FPDFSignatureObj_GetContents)(f, b.cast(), n)
            });
            let rango =
                en_dos_pasos(64, |b: *mut c_int, n| (api.FPDFSignatureObj_GetByteRange)(f, b, n));
            let mut formato = en_dos_pasos(256, |b: *mut u8, n| {
                (api.FPDFSignatureObj_GetSubFilter)(f, b.cast(), n)
            });
            formato.pop();
            Firma { contenido, rango, formato: String::from_utf8_lossy(&formato).into_owned() }
        };
        let firmas = match self.campos_firmados().take(FIRMAS_MAXIMAS + 1).count() {
            _ if !self.firmado => vec![],
            // Con una de más ya no se sabe qué dice la última: no se comprueba ninguna.
            n if n > FIRMAS_MAXIMAS => vec![],
            _ => self.campos_firmados().map(leer).collect(),
        };
        (firmas, self.lector.archivo.try_clone())
    }

    /// Con la que se abrió, o vacía. Hace falta para ver qué se agregó después de una firma.
    pub fn contrasena(&self) -> String {
        self.clave.as_ref().and_then(|c| c.to_str().ok()).unwrap_or_default().into()
    }

    /// Con qué contenido se abrió el archivo.
    pub fn edicion(&self) -> Edicion {
        self.lector.edicion
    }

    /// Otro acceso al mismo archivo, para copiarlo sin depender de que siga en su lugar.
    pub fn archivo(&self) -> Option<std::fs::File> {
        self.lector.archivo.try_clone().ok()
    }

    pub fn paginas(&self) -> usize {
        self.paginas
    }

    /// Si alguien escribió en el archivo después de abrirlo. Lo que se lea de acá en más puede ser de
    /// uno y de otro.
    pub fn cambio(&self) -> bool {
        Edicion::del_archivo(&self.lector.archivo).map_or(true, |e| e != self.lector.edicion)
    }

    fn permite(&self, que: c_ulong) -> bool {
        unsafe { (self.biblioteca.api.FPDF_GetDocPermissions)(self.doc) & que != 0 }
    }

    /// Si el autor permite imprimirlo.
    pub fn imprimible(&self) -> bool {
        self.permite(PERMISO_IMPRIMIR)
    }

    /// Si el autor permite copiar su texto.
    pub fn copiable(&self) -> bool {
        self.permite(PERMISO_COPIAR)
    }

    /// Lo mismo que `hoja`, pero sin interpretar la página.
    pub fn tamano(&mut self, numero: usize) -> Option<(f32, f32)> {
        if let Some(t) = self.tamanos.get(&numero) {
            return Some(*t);
        }
        let mut t = Tamano::default();
        let indice = c_int::try_from(numero).ok()?;
        let api = &self.biblioteca.api;
        // SAFETY: el documento está abierto, y PDFium revisa que el índice exista.
        let bien = unsafe { (api.FPDF_GetPageSizeByIndexF)(self.doc, indice, &mut t) } != 0;
        bien.then(|| *self.tamanos.entry(numero).or_insert((t.ancho, t.alto)))
    }

    /// Tamaño de una página en puntos, ya girada.
    pub fn hoja(&mut self, numero: usize) -> Result<(f32, f32), Fallo> {
        self.completar_fuentes()?;
        if let Some(i) = self.abiertas.iter().position(|p| p.numero == numero) {
            let p = self.abiertas.remove(i);
            let hoja = p.hoja;
            self.abiertas.push(p);
            return Ok(hoja);
        }
        let hoja = self.interpretar(numero)?;
        if fuentes::falta_la_lista() {
            self.completar_fuentes()?;
            return self.interpretar(numero);
        }
        Ok(hoja)
    }

    fn interpretar(&mut self, numero: usize) -> Result<(f32, f32), Fallo> {
        self.soltar_paginas(ABIERTAS - 1);
        let api = &self.biblioteca.api;
        let indice = c_int::try_from(numero).map_err(|_| Fallo::Pagina(numero))?;
        // SAFETY: el documento está abierto, y PDFium revisa que el índice exista.
        unsafe {
            let puntero = (api.FPDF_LoadPage)(self.doc, indice);
            if puntero.is_null() {
                return Err(Fallo::Pagina(numero));
            }
            if !self.formulario.is_null() {
                (api.FORM_OnAfterLoadPage)(puntero, self.formulario);
            }
            let hoja = ((api.FPDF_GetPageWidthF)(puntero), (api.FPDF_GetPageHeightF)(puntero));
            self.abiertas.push(Pagina { numero, puntero, hoja });
            Ok(hoja)
        }
    }

    /// El texto de una página. Si no es una de las que se ven, la abre y la cierra: buscar no debe
    /// sacar de la memoria a las que se están leyendo.
    pub fn texto(&mut self, numero: usize) -> Result<Texto, Fallo> {
        self.leer(numero, false, None)
    }

    /// Lo mismo, y a dónde lleva cada enlace.
    pub fn texto_y_enlaces(&mut self, numero: usize) -> Result<Texto, Fallo> {
        self.leer(numero, true, None)
    }

    /// Lo mismo, y cómo está escrita cada letra. Tarda más: es para copiar.
    pub fn escrito(&mut self, numero: usize) -> Result<Escrito, Fallo> {
        let mut estilos = Estilos::default();
        let texto = self.leer(numero, true, Some(&mut estilos))?;
        Ok(Escrito { texto, estilos })
    }

    fn leer(
        &mut self,
        numero: usize,
        enlaces: bool,
        estilos: Option<&mut Estilos>,
    ) -> Result<Texto, Fallo> {
        let api = &self.biblioteca.api;
        if let Some(p) = self.abiertas.iter().find(|p| p.numero == numero) {
            // SAFETY: la página está abierta.
            return Ok(unsafe {
                leer_texto(api, self.doc, self.formulario, p.puntero, enlaces, estilos)
            });
        }
        let indice = c_int::try_from(numero).map_err(|_| Fallo::Pagina(numero))?;
        // SAFETY: el documento está abierto, y PDFium revisa que el índice exista.
        unsafe {
            let puntero = (api.FPDF_LoadPage)(self.doc, indice);
            if puntero.is_null() {
                return Err(Fallo::Pagina(numero));
            }
            let texto = leer_texto(api, self.doc, self.formulario, puntero, enlaces, estilos);
            (api.FPDF_ClosePage)(puntero);
            Ok(texto)
        }
    }

    /// Dibuja ese pedazo de la página. `None` si `parar` lo pidió por el camino.
    pub fn dibujar(
        &mut self,
        puesto: &Puesto,
        pieza: &Pieza,
        parar: &dyn Fn() -> bool,
    ) -> Result<Option<Mapa>, Fallo> {
        let mapa = self.dibujar_una_vez(puesto, pieza, parar)?;
        if mapa.is_some() && fuentes::falta_la_lista() {
            return self.dibujar_una_vez(puesto, pieza, parar);
        }
        Ok(mapa)
    }

    fn dibujar_una_vez(
        &mut self,
        &Puesto { pagina: numero, lugar: e }: &Puesto,
        p: &Pieza,
        parar: &dyn Fn() -> bool,
    ) -> Result<Option<Mapa>, Fallo> {
        self.hoja(numero)?;
        marcar("pagina_interpretada");
        let inicio = Instant::now();
        let puntero = self.abiertas.last().unwrap().puntero;
        let api = &self.biblioteca.api;
        let (x, y, ancho, alto) = (p.x, p.y, p.ancho.max(0) as usize, p.alto.max(0) as usize);
        let mut m = Mapa { x, y, ancho, alto, pixeles: vec![0xFF; ancho * alto * 4] };
        if m.pixeles.is_empty() {
            return Ok(Some(m));
        }
        let mut pausa =
            Pausa { version: 1, conviene, quien: (&raw const parar).cast_mut().cast::<c_void>() };
        let (px, py) = (-x, -y);
        // SAFETY: `pixeles` mide `ancho * 4 * alto` y vive más que el mapa de PDFium; `pausa` y lo
        // que apunta viven más que el dibujo, que se cierra antes de salir.
        unsafe {
            let destino = (api.FPDFBitmap_CreateEx)(
                ancho as c_int,
                alto as c_int,
                MAPA_BGRX,
                m.pixeles.as_mut_ptr().cast(),
                ancho as c_int * 4,
            );
            if destino.is_null() {
                return Err(Fallo::Pagina(numero));
            }
            let mut estado = (api.FPDF_RenderPageBitmap_Start)(
                destino,
                puntero,
                px,
                py,
                e.ancho,
                e.alto,
                0,
                DIBUJAR_ANOTACIONES,
                &mut pausa,
            );
            while estado == DIBUJO_SIGUE && !parar() {
                estado = (api.FPDF_RenderPage_Continue)(puntero, &mut pausa);
            }
            (api.FPDF_RenderPage_Close)(puntero);
            if estado == DIBUJO_LISTO && !self.formulario.is_null() {
                (api.FPDF_FFLDraw)(
                    self.formulario,
                    destino,
                    puntero,
                    px,
                    py,
                    e.ancho,
                    e.alto,
                    0,
                    DIBUJAR_ANOTACIONES,
                );
            }
            (api.FPDFBitmap_Destroy)(destino);
            match estado {
                DIBUJO_LISTO => {
                    // Recién ahora se sabe que este dibujo se terminó.
                    marcar_en("dibujo_inicio", Some(inicio));
                    marcar("dibujo_fin");
                    Ok(Some(m))
                }
                DIBUJO_SIGUE => Ok(None),
                _ => Err(Fallo::Pagina(numero)),
            }
        }
    }

    /// Imprime una página en ese rectángulo del papel, con ese giro en cuartos de vuelta.
    ///
    /// # Safety
    /// `dc` tiene que ser el de una impresora, con una página empezada.
    #[cfg(windows)]
    pub unsafe fn imprimir(
        &mut self,
        numero: usize,
        dc: Puntero,
        (x, y, ancho, alto): (i32, i32, i32, i32),
        giro: i32,
    ) -> Result<(), Fallo> {
        self.hoja(numero)?;
        let puntero = self.abiertas.last().unwrap().puntero;
        // `FPDF_RenderPage` no conoce los campos de formulario: primero se funden con la página, en
        // memoria. Para verlos hay que volver a abrirla.
        const PARA_IMPRIMIR: c_int = 1;
        const FUNDIDA: c_int = 1;
        if unsafe { (self.biblioteca.api.FPDFPage_Flatten)(puntero, PARA_IMPRIMIR) } == FUNDIDA {
            self.soltar_paginas(0);
            self.hoja(numero)?;
        }
        let puntero = self.abiertas.last().unwrap().puntero;
        let modo = DIBUJAR_ANOTACIONES | DIBUJAR_PARA_IMPRIMIR;
        let api = &self.biblioteca.api;
        let r = unsafe { (api.FPDF_RenderPage)(dc, puntero, x, y, ancho, alto, giro, modo) };
        if r != 0 { Ok(()) } else { Err(Fallo::Pagina(numero)) }
    }

    /// # Safety
    /// Ninguna: en este sistema todavía no se imprime.
    #[cfg(not(windows))]
    pub unsafe fn imprimir(
        &mut self,
        numero: usize,
        _: Puntero,
        _: (i32, i32, i32, i32),
        _: i32,
    ) -> Result<(), Fallo> {
        Err(Fallo::Pagina(numero))
    }

    /// Deja abiertas solo las más nuevas.
    fn soltar_paginas(&mut self, quedan: usize) {
        let sobran = self.abiertas.len().saturating_sub(quedan);
        for p in self.abiertas.drain(..sobran) {
            let api = &self.biblioteca.api;
            unsafe {
                if !self.formulario.is_null() {
                    (api.FORM_OnBeforeClosePage)(p.puntero, self.formulario);
                }
                (api.FPDF_ClosePage)(p.puntero);
            }
        }
    }
}

impl Drop for Documento {
    fn drop(&mut self) {
        self.desconectar();
    }
}

/// # Safety
/// `pagina` tiene que estar abierta.
unsafe fn leer_texto(
    api: &Api,
    doc: Puntero,
    formulario: Puntero,
    pagina: Puntero,
    con_enlaces: bool,
    estilos: Option<&mut Estilos>,
) -> Texto {
    // PDFium ubica las letras según el papel sin girar. Tres puntos alcanzan para pasar de ahí a la
    // página como se ve, y agrandada no se pierde precisión con sus números enteros.
    const K: c_double = 64.0;
    unsafe {
        let hoja = ((api.FPDF_GetPageWidthF)(pagina), (api.FPDF_GetPageHeightF)(pagina));
        let medida = |v: f32| (v as c_double * K).round() as c_int;
        let en_la_hoja = |x: c_double, y: c_double| {
            let (mut a, mut b) = (0, 0);
            let (w, h) = (medida(hoja.0), medida(hoja.1));
            (api.FPDF_PageToDevice)(pagina, 0, 0, w, h, 0, x, y, &mut a, &mut b);
            (a as c_double / K, b as c_double / K)
        };
        let (o, u, v) = (en_la_hoja(0.0, 0.0), en_la_hoja(1000.0, 0.0), en_la_hoja(0.0, 1000.0));
        let punto = |x: f32, y: f32| {
            let (x, y) = (x as c_double / 1000.0, y as c_double / 1000.0);
            let a = o.0 + x * (u.0 - o.0) + y * (v.0 - o.0);
            let b = o.1 + x * (u.1 - o.1) + y * (v.1 - o.1);
            (a as f32, b as f32)
        };
        let caja = |r: &Rectangulo| {
            let (a, b) = (punto(r.izquierda, r.arriba), punto(r.derecha, r.abajo));
            Caja { x0: a.0.min(b.0), y0: a.1.min(b.1), x1: a.0.max(b.0), y1: a.1.max(b.1) }
        };
        let mut enlaces =
            if con_enlaces { enlaces_puestos(api, doc, pagina, &caja) } else { vec![] };
        let firmas = if con_enlaces { senas(api, formulario, pagina, &caja) } else { vec![] };
        let texto = (api.FPDFText_LoadPage)(pagina);
        if texto.is_null() {
            enlaces.extend(firmas);
            return Texto::nuevo(hoja, vec![]).con_enlaces(enlaces);
        }
        if con_enlaces {
            let quedan = ENLACES_MAXIMOS - enlaces.len();
            enlaces.extend(enlaces_escritos(api, texto, &caja).into_iter().take(quedan));
            // Al final: si adentro de la seña hay un enlace, vale el enlace.
            let quedan = ENLACES_MAXIMOS - enlaces.len();
            enlaces.extend(firmas.into_iter().take(quedan));
        }
        let letra = |i: c_int| {
            let mut r = Rectangulo::default();
            let hay = (api.FPDFText_GetLooseCharBox)(texto, i, &mut r) != 0;
            let codigo = |i| (api.FPDFText_GetUnicode)(texto, i);
            // En Windows, un emoji viene en dos mitades: queda entero en la primera.
            let codigo = match codigo(i) {
                a @ 0xD800..0xDC00 => match codigo(i + 1) {
                    b @ 0xDC00..0xE000 => 0x10000 + ((a - 0xD800) << 10) + (b - 0xDC00),
                    _ => a,
                },
                0xDC00..0xE000 => 0,
                c => c,
            };
            let corte = (api.FPDFText_IsHyphen)(texto, i) == 1;
            Letra {
                signo: signo(if corte { 0x2 } else { codigo }),
                caja: if hay { caja(&r) } else { Caja::default() },
            }
        };
        let cuantas = (api.FPDFText_CountChars)(texto).min(LETRAS_MAXIMAS);
        let letras = (0..cuantas).map(letra).collect();
        if let Some(e) = estilos {
            leer_estilos(api, texto, cuantas, e);
        }
        (api.FPDFText_ClosePage)(texto);
        Texto::nuevo(hoja, letras).con_enlaces(enlaces)
    }
}

/// # Safety
/// `texto` tiene que estar abierto y tener esa cantidad de letras.
unsafe fn leer_estilos(api: &Api, texto: Puntero, cuantas: c_int, estilos: &mut Estilos) {
    // Las letras que se escribieron juntas tienen todo igual.
    let mut antes = (std::ptr::null_mut(), u32::MAX);
    for i in 0..cuantas {
        let trozo = unsafe { (api.FPDFText_GetTextObject)(texto, i) };
        if trozo != antes.0 {
            let suyo = (!trozo.is_null()).then(|| unsafe { leer_estilo(api, texto, i, trozo) });
            antes = (trozo, suyo.map_or(u32::MAX, |e| estilos.lugar(e)));
        }
        estilos.de.push(antes.1);
    }
}

unsafe fn leer_estilo(api: &Api, texto: Puntero, i: c_int, trozo: Puntero) -> Estilo {
    unsafe {
        // Si el nombre es más largo no lo escribe, y tampoco sirve.
        let (mut nombre, mut es) = ([0u8; 256], 0);
        let largo = nombre.len() as c_ulong;
        let n = (api.FPDFText_GetFontInfo)(texto, i, nombre.as_mut_ptr(), largo, &mut es);
        let n = if n <= largo { (n as usize).saturating_sub(1) } else { 0 };
        // El tamaño puede estar repartido entre la letra y cuánto se la agranda.
        let mut m = Matriz::default();
        let hay = (api.FPDFText_GetMatrix)(texto, i, &mut m) != 0;
        let agranda = if hay { m.c.hypot(m.d) } else { 1.0 };
        let tamano = (api.FPDFText_GetFontSize)(texto, i) as f32 * agranda;
        let clase = match es {
            _ if es & LETRA_PAREJA != 0 => Clase::Pareja,
            _ if es & LETRA_CON_REMATES != 0 => Clase::ConRemates,
            _ => Clase::Lisa,
        };
        if (api.FPDFTextObj_GetTextRenderMode)(trozo) == TEXTO_INVISIBLE {
            return Estilo::nuevo("", clase, tamano);
        }
        let mut e = Estilo::nuevo(&String::from_utf8_lossy(&nombre[..n]), clase, tamano);
        e.negrita |= es & LETRA_NEGRITA != 0 || (api.FPDFText_GetFontWeight)(texto, i) >= 650;
        e.cursiva |= es & LETRA_CURSIVA != 0;
        let (mut r, mut g, mut b, mut a) = (0, 0, 0, 0);
        if (api.FPDFText_GetFillColor)(texto, i, &mut r, &mut g, &mut b, &mut a) == 0 {
            return e;
        }
        e.con_color([r, g, b].map(|v| v.min(255) as u8))
    }
}

/// PDFium pregunta cada tanto si conviene hacer una pausa.
extern "C" fn conviene(p: *mut Pausa) -> c_int {
    // SAFETY: `quien` apunta al `parar` de `dibujar`, que sigue vivo mientras se dibuja.
    unsafe { (*(*p).quien.cast_const().cast::<&dyn Fn() -> bool>())().into() }
}

/// Ninguna página de verdad se acerca a esto.
const ENLACES_MAXIMOS: usize = 5000;

/// Los que puso quien hizo el documento. Los que harían otra cosa que ir a una página no se tienen en
/// cuenta.
unsafe fn enlaces_puestos(
    api: &Api,
    doc: Puntero,
    pagina: Puntero,
    caja: &dyn Fn(&Rectangulo) -> Caja,
) -> Vec<Enlace> {
    let (mut lista, mut sigue) = (vec![], 0);
    unsafe {
        let mut enlace = std::ptr::null_mut();
        let mut vistos = 0;
        // También cuentan los que no llevan a ningún lado.
        while vistos < ENLACES_MAXIMOS
            && (api.FPDFLink_Enumerate)(pagina, &mut sigue, &mut enlace) != 0
        {
            vistos += 1;
            let mut r = Rectangulo::default();
            if (api.FPDFLink_GetAnnotRect)(enlace, &mut r) != 0
                && let Some(destino) = destino_de(api, doc, pagina, enlace)
            {
                lista.push(Enlace { caja: caja(&r), destino });
            }
        }
    }
    // El último queda por encima de los demás.
    lista.reverse();
    lista
}

unsafe fn destino_de(api: &Api, doc: Puntero, pagina: Puntero, enlace: Puntero) -> Option<Destino> {
    unsafe {
        let mut lugar = (api.FPDFLink_GetDest)(doc, enlace);
        if lugar.is_null() {
            let accion = (api.FPDFLink_GetAction)(enlace);
            if accion.is_null() {
                return None;
            }
            match (api.FPDFAction_GetType)(accion) {
                ACCION_IR => lugar = (api.FPDFAction_GetDest)(doc, accion),
                ACCION_DIRECCION => {
                    let leer = |b: *mut c_char, n| (api.FPDFAction_GetURIPath)(doc, accion, b, n);
                    let mut b = vec![0u8; leer(std::ptr::null_mut(), 0).min(1 << 16) as usize];
                    if b.is_empty() || leer(b.as_mut_ptr().cast(), b.len() as c_ulong) == 0 {
                        return None;
                    }
                    let fin = b.iter().position(|&c| c == 0).unwrap_or(b.len());
                    return Destino::web(&String::from_utf8_lossy(&b[..fin]));
                }
                ACCION_DESCONOCIDA if es_de_firmas(api, pagina, enlace) => {
                    return Some(Destino::Firma);
                }
                _ => return None,
            }
        }
        let Meta { pagina, hoja, arriba } = meta_de(api, doc, lugar)?;
        Some(Destino::Pagina { numero: pagina, hoja, arriba })
    }
}

/// El que pone el motor de eSign sobre la seña cuando la firma la hace GAUDI, que no deja un campo a la vista. En
/// Acrobat abre el panel de firmas; PDFium no dice qué hace, pero sí cómo se llama.
unsafe fn es_de_firmas(api: &Api, pagina: Puntero, enlace: Puntero) -> bool {
    const NOMBRE: &str = "Abrir el panel de firmas digitales";
    unsafe {
        let a = (api.FPDFLink_GetAnnot)(pagina, enlace);
        if a.is_null() {
            return false;
        }
        let mut b = [0u16; 64];
        let clave = c"Contents".as_ptr();
        let n =
            (api.FPDFAnnot_GetStringValue)(a, clave, b.as_mut_ptr(), size_of_val(&b) as c_ulong);
        (api.FPDFPage_CloseAnnot)(a);
        // Trae el cero del final. Si no entró, no se escribió nada.
        let n = (n as usize / 2).saturating_sub(1).min(b.len());
        String::from_utf16_lossy(&b[..n]) == NOMBRE
    }
}

/// Dónde se ven las firmas: los campos de firma que ya tienen una y ocupan lugar en la hoja.
unsafe fn senas(
    api: &Api,
    formulario: Puntero,
    pagina: Puntero,
    caja: &dyn Fn(&Rectangulo) -> Caja,
) -> Vec<Enlace> {
    /// En puntos. Las invisibles miden cero, o casi.
    const MINIMO: f32 = 4.0;
    if formulario.is_null() {
        return vec![];
    }
    let una = |i| unsafe {
        let a = (api.FPDFPage_GetAnnot)(pagina, i);
        if a.is_null() {
            return None;
        }
        let mut r = Rectangulo::default();
        let tiene = |k: &CStr| (api.FPDFAnnot_HasKey)(a, k.as_ptr()) != 0;
        let sirve = (api.FPDFAnnot_GetFormFieldType)(formulario, a) == CAMPO_DE_FIRMA
            // El que está dividido en partes guarda la firma en otro lado.
            && (tiene(c"V") || tiene(c"Parent"))
            && (api.FPDFAnnot_GetRect)(a, &mut r) != 0;
        (api.FPDFPage_CloseAnnot)(a);
        let caja = caja(&r);
        let se_ve = caja.x1 - caja.x0 >= MINIMO && caja.y1 - caja.y0 >= MINIMO;
        (sirve && se_ve).then_some(Enlace { caja, destino: Destino::Firma })
    };
    let cuantas = unsafe { (api.FPDFPage_GetAnnotCount)(pagina) }.min(ENLACES_MAXIMOS as c_int);
    (0..cuantas).filter_map(una).collect()
}

/// A qué hoja lleva, y a qué altura si lo dice.
unsafe fn meta_de(api: &Api, doc: Puntero, lugar: Puntero) -> Option<Meta> {
    if lugar.is_null() {
        return None;
    }
    unsafe {
        let indice = (api.FPDFDest_GetDestPageIndex)(doc, lugar);
        let pagina = usize::try_from(indice).ok()?;
        let mut t = Tamano::default();
        if (api.FPDF_GetPageSizeByIndexF)(doc, indice, &mut t) == 0 {
            return None;
        }
        let (mut hay_x, mut hay_y, mut hay_zoom) = (0, 0, 0);
        let (mut x, mut y, mut zoom) = (0.0, 0.0, 0.0);
        let hay = (api.FPDFDest_GetLocationInPage)(
            lugar,
            &mut hay_x,
            &mut hay_y,
            &mut hay_zoom,
            &mut x,
            &mut y,
            &mut zoom,
        );
        let (ancho, alto) = (medida(t.ancho), medida(t.alto));
        // Lo dice desde abajo. En una hoja girada no es exacto, pero la hoja es esa.
        let dice = hay != 0 && hay_y != 0 && y.is_finite();
        let arriba = dice.then(|| (alto - y).clamp(0.0, alto));
        Some(Meta { pagina, hoja: (ancho, alto), arriba })
    }
}

/// Las direcciones que están escritas en el texto, aunque nadie les haya puesto un enlace.
unsafe fn enlaces_escritos(
    api: &Api,
    texto: Puntero,
    caja: &dyn Fn(&Rectangulo) -> Caja,
) -> Vec<Enlace> {
    let mut lista = vec![];
    unsafe {
        let web = (api.FPDFLink_LoadWebLinks)(texto);
        if web.is_null() {
            return lista;
        }
        for i in 0..(api.FPDFLink_CountWebLinks)(web).min(ENLACES_MAXIMOS as c_int) {
            let mut b = [0u16; 2049];
            let n = (api.FPDFLink_GetURL)(web, i, b.as_mut_ptr(), b.len() as c_int);
            let b = &b[..(n.max(0) as usize).min(b.len())];
            // Si no entró entera, no lleva a donde dice.
            let Some(fin) = b.iter().position(|&c| c == 0) else { continue };
            let Some(destino) = Destino::web(&String::from_utf16_lossy(&b[..fin])) else {
                continue;
            };
            // Una para cada renglón que ocupa.
            let quedan = ENLACES_MAXIMOS.saturating_sub(lista.len());
            for j in 0..(api.FPDFLink_CountRects)(web, i).min(quedan as c_int) {
                let (mut x0, mut y0, mut x1, mut y1) = (0.0, 0.0, 0.0, 0.0);
                if (api.FPDFLink_GetRect)(web, i, j, &mut x0, &mut y0, &mut x1, &mut y1) != 0 {
                    let r = Rectangulo {
                        izquierda: x0 as c_float,
                        arriba: y0 as c_float,
                        derecha: x1 as c_float,
                        abajo: y1 as c_float,
                    };
                    lista.push(Enlace { caja: caja(&r), destino: destino.clone() });
                }
            }
        }
        (api.FPDFLink_CloseWebLinks)(web);
    }
    lista
}
