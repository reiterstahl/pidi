//! PDFium detrás de una interfaz segura. No admite varios hilos: todo ocurre en el que lo cargó.

use crate::archivo::{Lector, pedir};
use crate::firmas::Firma;
use crate::fuentes;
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
        fuentes::evitar_lista(&api);
        Ok(Self(Rc::new(Biblioteca { api, _unico: unico })))
    }

    pub fn abrir(&self, ruta: &Path) -> Result<Documento, Fallo> {
        let archivo = std::fs::File::open(ruta).map_err(de_lectura)?;
        // En Unix una carpeta se abre como si fuera un archivo.
        if archivo.metadata().is_ok_and(|m| m.is_dir()) {
            return Err(Fallo::Danado);
        }
        let lector = Box::new(Lector::nuevo(archivo).map_err(de_lectura)?);
        if lector.largo == 0 {
            return Err(Fallo::Vacio);
        }
        let mut d = Documento {
            biblioteca: self.0.clone(),
            doc: std::ptr::null_mut(),
            formulario: std::ptr::null_mut(),
            acciones: Box::new(AccionesDeFormulario { version: 1, nada: [0; 48] }),
            pagina: None,
            paginas: 0,
            firmado: false,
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
    firmado: bool,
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
        // SAFETY: `lector` vive en el documento y se suelta después de cerrarlo.
        let error = unsafe {
            self.doc = (api.FPDF_LoadCustomDocument)(&mut acceso, std::ptr::null());
            if self.doc.is_null() { (api.FPDF_GetLastError)() } else { 0 }
        };
        if self.doc.is_null() {
            return Err(match error {
                ERROR_CLAVE => Fallo::Protegido,
                ERROR_SEGURIDAD => Fallo::CifradoDesconocido,
                _ => Fallo::Danado,
            });
        }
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
        self.soltar_pagina();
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

    /// Lo necesario para comprobar las firmas en otro hilo.
    pub fn firmas(&self) -> (Vec<Firma>, std::io::Result<std::fs::File>) {
        let api = &self.biblioteca.api;
        let nulo = std::ptr::null_mut;
        let leer = |f: Puntero| unsafe {
            let mut contenido = vec![0u8; (api.FPDFSignatureObj_GetContents)(f, nulo(), 0) as _];
            (api.FPDFSignatureObj_GetContents)(
                f,
                contenido.as_mut_ptr().cast(),
                contenido.len() as _,
            );
            let mut rango =
                vec![0; (api.FPDFSignatureObj_GetByteRange)(f, std::ptr::null_mut(), 0) as _];
            (api.FPDFSignatureObj_GetByteRange)(f, rango.as_mut_ptr(), rango.len() as _);
            let mut formato =
                vec![0u8; (api.FPDFSignatureObj_GetSubFilter)(f, std::ptr::null_mut(), 0) as _];
            (api.FPDFSignatureObj_GetSubFilter)(f, formato.as_mut_ptr().cast(), formato.len() as _);
            formato.pop();
            Firma { contenido, rango, formato: String::from_utf8_lossy(&formato).into_owned() }
        };
        let firmas = if self.firmado { self.campos_firmados().map(leer).collect() } else { vec![] };
        (firmas, self.lector.archivo.try_clone())
    }

    pub fn paginas(&self) -> usize {
        self.paginas
    }

    /// Tamaño de una página en puntos, ya girada.
    pub fn hoja(&mut self, numero: usize) -> Result<(f32, f32), Fallo> {
        self.completar_fuentes()?;
        if let Some(p) = &self.pagina
            && p.numero == numero
        {
            return Ok(p.hoja);
        }
        let hoja = self.interpretar(numero)?;
        if fuentes::falta_la_lista() {
            self.completar_fuentes()?;
            return self.interpretar(numero);
        }
        Ok(hoja)
    }

    fn interpretar(&mut self, numero: usize) -> Result<(f32, f32), Fallo> {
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
        let mapa = self.dibujar_una_vez(numero, e, area, parar)?;
        if mapa.is_some() && fuentes::falta_la_lista() {
            return self.dibujar_una_vez(numero, e, area, parar);
        }
        Ok(mapa)
    }

    fn dibujar_una_vez(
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
        self.desconectar();
    }
}

/// PDFium pregunta cada tanto si conviene hacer una pausa.
extern "C" fn conviene(p: *mut Pausa) -> c_int {
    // SAFETY: `quien` apunta al `parar` de `dibujar`, que sigue vivo mientras se dibuja.
    unsafe { (*(*p).quien.cast_const().cast::<&dyn Fn() -> bool>())().into() }
}
