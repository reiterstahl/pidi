//! PDFium detrás de una interfaz segura. No admite varios hilos: todo ocurre en el que lo cargó.

use crate::archivo::{Lector, pedir};
use crate::pdfium::*;
use crate::tiempos::marcar;
use crate::vista::{Area, Encuadre};
use std::ffi::{c_int, c_ulong, c_void};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// PDFium guarda su estado en variables globales: hay uno por proceso.
static UNICO: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallo {
    NoExiste,
    SinPermiso,
    /// No se pudo leer, con lo que dijo el sistema.
    Lectura(String),
    Vacio,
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

/// Parte visible de una página, en BGRX y con las filas de arriba hacia abajo.
pub struct Mapa {
    /// Lugar en la ventana.
    pub x: i32,
    pub y: i32,
    pub ancho: usize,
    pub alto: usize,
    pub pixeles: Vec<u8>,
}

struct Biblioteca {
    api: Api,
    _unico: MutexGuard<'static, ()>,
}

impl Drop for Biblioteca {
    fn drop(&mut self) {
        // SAFETY: cada documento tiene una referencia, así que ya no queda ninguno.
        unsafe { (self.api.FPDF_DestroyLibrary)() }
    }
}

pub struct Motor(Rc<Biblioteca>);

impl Motor {
    pub fn cargar(ruta: &Path) -> Result<Self, Fallo> {
        let unico = UNICO.lock().unwrap_or_else(PoisonError::into_inner);
        let api = Api::cargar(ruta).map_err(Fallo::Motor)?;
        marcar("motor_en_memoria");
        let c = Configuracion {
            version: 2,
            fuentes: std::ptr::null(),
            isolate: std::ptr::null_mut(),
            ranura_v8: 0,
        };
        unsafe { (api.FPDF_InitLibraryWithConfig)(&c) };
        Ok(Self(Rc::new(Biblioteca { api, _unico: unico })))
    }

    pub fn abrir(&self, ruta: &Path) -> Result<Documento, Fallo> {
        let archivo = std::fs::File::open(ruta).map_err(de_lectura)?;
        // En Unix una carpeta se abre como si fuera un archivo.
        if archivo.metadata().is_ok_and(|m| m.is_dir()) {
            return Err(Fallo::Danado);
        }
        let mut lector = Box::new(Lector::nuevo(archivo).map_err(de_lectura)?);
        if lector.largo == 0 {
            return Err(Fallo::Vacio);
        }
        let largo = c_ulong::try_from(lector.largo).map_err(|_| Fallo::DemasiadoGrande)?;
        let mut acceso = AccesoArchivo { largo, pedir, quien: (&raw mut *lector).cast::<c_void>() };
        let api = &self.0.api;
        // SAFETY: `lector` queda en el documento y se suelta después de cerrarlo.
        let (doc, error) = unsafe {
            let d = (api.FPDF_LoadCustomDocument)(&mut acceso, std::ptr::null());
            (d, if d.is_null() { (api.FPDF_GetLastError)() } else { 0 })
        };
        if doc.is_null() {
            return Err(match error {
                ERROR_CLAVE => Fallo::Protegido,
                ERROR_SEGURIDAD => Fallo::CifradoDesconocido,
                _ => Fallo::Danado,
            });
        }
        let mut d = Documento {
            biblioteca: self.0.clone(),
            doc,
            formulario: std::ptr::null_mut(),
            acciones: Box::new(AccionesDeFormulario { version: 1, nada: [0; 48] }),
            pagina: None,
            paginas: 0,
            _lector: lector,
        };
        d.paginas = unsafe { (api.FPDF_GetPageCount)(doc) }.max(0) as usize;
        if d.paginas == 0 {
            return Err(Fallo::Danado);
        }
        // Los campos de un formulario se dibujan aparte. Sin formulario, no se paga nada.
        unsafe {
            if (api.FPDF_GetFormType)(doc) != 0 {
                d.formulario = (api.FPDFDOC_InitFormFillEnvironment)(doc, &mut *d.acciones);
                if !d.formulario.is_null() {
                    (api.FPDF_SetFormFieldHighlightAlpha)(d.formulario, 0);
                }
            }
        }
        Ok(d)
    }
}

fn de_lectura(e: std::io::Error) -> Fallo {
    match e.kind() {
        std::io::ErrorKind::NotFound => Fallo::NoExiste,
        std::io::ErrorKind::PermissionDenied => Fallo::SinPermiso,
        _ => Fallo::Lectura(e.to_string()),
    }
}

struct Pagina {
    numero: usize,
    puntero: Puntero,
    hoja: (f32, f32),
}

pub struct Documento {
    biblioteca: Rc<Biblioteca>,
    doc: Puntero,
    formulario: Puntero,
    /// PDFium conserva el puntero mientras exista el formulario.
    acciones: Box<AccionesDeFormulario>,
    /// Solo la que se está viendo: así el zoom no la vuelve a interpretar.
    pagina: Option<Pagina>,
    paginas: usize,
    _lector: Box<Lector>,
}

impl Documento {
    pub fn paginas(&self) -> usize {
        self.paginas
    }

    /// Tamaño de una página en puntos, ya girada.
    pub fn hoja(&mut self, numero: usize) -> Result<(f32, f32), Fallo> {
        if let Some(p) = &self.pagina
            && p.numero == numero
        {
            return Ok(p.hoja);
        }
        self.soltar_pagina();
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
            self.pagina = Some(Pagina { numero, puntero, hoja });
            Ok(hoja)
        }
    }

    /// Dibuja lo que se ve de la página. `None` si `parar` lo pidió por el camino.
    pub fn dibujar(
        &mut self,
        numero: usize,
        e: &Encuadre,
        area: Area,
        parar: &dyn Fn() -> bool,
    ) -> Result<Option<Mapa>, Fallo> {
        self.hoja(numero)?;
        let puntero = self.pagina.as_ref().unwrap().puntero;
        let api = &self.biblioteca.api;
        let (x, y, ancho, alto) = e.visible(area);
        let mut m = Mapa { x, y, ancho, alto, pixeles: vec![0xFF; ancho * alto * 4] };
        if m.pixeles.is_empty() {
            return Ok(Some(m));
        }
        let mut pausa =
            Pausa { version: 1, conviene, quien: (&raw const parar).cast_mut().cast::<c_void>() };
        let (px, py) = (e.x - x, e.y - y);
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
                DIBUJO_LISTO => Ok(Some(m)),
                DIBUJO_SIGUE => Ok(None),
                _ => Err(Fallo::Pagina(numero)),
            }
        }
    }

    fn soltar_pagina(&mut self) {
        if let Some(p) = self.pagina.take() {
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
        self.soltar_pagina();
        let api = &self.biblioteca.api;
        unsafe {
            if !self.formulario.is_null() {
                (api.FPDFDOC_ExitFormFillEnvironment)(self.formulario);
            }
            (api.FPDF_CloseDocument)(self.doc);
        }
    }
}

/// PDFium pregunta cada tanto si conviene hacer una pausa.
extern "C" fn conviene(p: *mut Pausa) -> c_int {
    // SAFETY: `quien` apunta al `parar` de `dibujar`, que sigue vivo mientras se dibuja.
    unsafe { (*(*p).quien.cast_const().cast::<&dyn Fn() -> bool>())().into() }
}
