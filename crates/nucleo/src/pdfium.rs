//! Las funciones de PDFium que usa Pidi, tal como están en sus encabezados públicos (versión 8230).
//!
//! Son enlaces propios y no los de `pdfium-render` por lo que se explica en docs/decisiones.md.
#![allow(non_snake_case)]

use std::ffi::{c_char, c_double, c_float, c_int, c_uint, c_ulong, c_void};
use std::path::Path;

pub type Puntero = *mut c_void;

#[repr(C)]
pub struct Configuracion {
    pub version: c_int,
    pub fuentes: *const *const c_char,
    pub isolate: Puntero,
    pub ranura_v8: c_uint,
}

#[repr(C)]
pub struct AccesoArchivo {
    pub largo: c_ulong,
    pub pedir: extern "C" fn(Puntero, c_ulong, *mut u8, c_ulong) -> c_int,
    pub quien: Puntero,
}

#[repr(C)]
pub struct Pausa {
    pub version: c_int,
    pub conviene: extern "C" fn(*mut Pausa) -> c_int,
    pub quien: Puntero,
}

#[repr(C)]
#[derive(Default)]
pub struct Tamano {
    pub ancho: c_float,
    pub alto: c_float,
}

/// `FS_RECTF`.
#[repr(C)]
#[derive(Default)]
pub struct Rectangulo {
    pub izquierda: c_float,
    pub arriba: c_float,
    pub derecha: c_float,
    pub abajo: c_float,
}

/// `FS_MATRIX`.
#[repr(C)]
#[derive(Default)]
pub struct Matriz {
    pub a: c_float,
    pub b: c_float,
    pub c: c_float,
    pub d: c_float,
    pub e: c_float,
    pub f: c_float,
}

/// `FPDF_FORMFILLINFO` con todas las funciones en nulo: Pidi muestra los formularios, pero no
/// ofrece a un documento forma alguna de enviar datos o ejecutar acciones. Los enlaces los abre la
/// persona, y Pidi revisa antes a dónde llevan.
#[repr(C)]
pub struct AccionesDeFormulario {
    pub version: c_int,
    pub nada: [usize; 48],
}

/// `FPDF_SYSFONTINFO`, hasta donde Pidi lo toca. PDFium lo crea y es más largo.
#[repr(C)]
pub struct FuentesDelSistema {
    pub version: c_int,
    soltar: Puntero,
    enumerar: Puntero,
    pub elegir: ElegirFuente,
}

pub type ElegirFuente = unsafe extern "C" fn(
    *mut FuentesDelSistema,
    c_int,
    c_int,
    c_int,
    c_int,
    *const c_char,
    *mut c_int,
) -> Puntero;

pub const DIBUJAR_ANOTACIONES: c_int = 0x01;
#[cfg(windows)]
pub const DIBUJAR_PARA_IMPRIMIR: c_int = 0x800;
/// Los permisos que puso el autor.
pub const PERMISO_IMPRIMIR: c_ulong = 1 << 2;
pub const PERMISO_COPIAR: c_ulong = 1 << 4;
pub const MAPA_BGRX: c_int = 3;
pub const ERROR_CLAVE: c_ulong = 4;
pub const ERROR_SEGURIDAD: c_ulong = 5;
/// Tipos de acción: ir a un lugar del documento, y abrir una dirección.
pub const ACCION_IR: c_ulong = 1;
pub const ACCION_DIRECCION: c_ulong = 3;
/// Lo que PDFium dice de las que no conoce, como la de mostrar el panel de firmas.
pub const ACCION_DESCONOCIDA: c_ulong = 0;
pub const CAMPO_DE_FIRMA: c_int = 7;
/// Cómo es una letra, según el PDF.
pub const LETRA_PAREJA: c_int = 1;
pub const LETRA_CON_REMATES: c_int = 1 << 1;
pub const LETRA_CURSIVA: c_int = 1 << 6;
pub const LETRA_NEGRITA: c_int = 1 << 18;
/// El texto que un reconocedor de letras pone detrás de una foto.
pub const TEXTO_INVISIBLE: c_int = 3;
pub const DIBUJO_SIGUE: c_int = 1;
pub const DIBUJO_LISTO: c_int = 2;

macro_rules! funciones {
    ($($(#[$c:meta])? $nombre:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        /// PDFium cargado en memoria.
        pub struct Api { $($(#[$c])? pub $nombre: unsafe extern "C" fn($($t),*) $(-> $r)?,)* }

        impl Api {
            pub fn cargar(ruta: &Path) -> Result<Self, String> {
                let b = std::mem::ManuallyDrop::new(abrir(ruta).map_err(|e| e.to_string())?);
                // SAFETY: las firmas son las de los encabezados, y la biblioteca no se descarga
                // nunca, así que los punteros valen hasta el final del proceso.
                Ok(unsafe { Self { $($(#[$c])? $nombre: *b
                    .get(concat!(stringify!($nombre), "\0").as_bytes())
                    .map_err(|e| e.to_string())?,)* } })
            }
        }
    };
}

funciones! {
    FPDF_InitLibraryWithConfig: fn(*const Configuracion);
    FPDF_DestroyLibrary: fn();
    FPDF_GetLastError: fn() -> c_ulong;
    FPDF_LoadCustomDocument: fn(*mut AccesoArchivo, *const c_char) -> Puntero;
    FPDF_CloseDocument: fn(Puntero);
    FPDF_GetPageCount: fn(Puntero) -> c_int;
    FPDF_GetDocPermissions: fn(Puntero) -> c_ulong;
    FPDF_GetPageSizeByIndexF: fn(Puntero, c_int, *mut Tamano) -> c_int;
    FPDF_LoadPage: fn(Puntero, c_int) -> Puntero;
    FPDF_ClosePage: fn(Puntero);
    FPDF_GetPageWidthF: fn(Puntero) -> c_float;
    FPDF_GetPageHeightF: fn(Puntero) -> c_float;
    FPDFBitmap_CreateEx: fn(c_int, c_int, c_int, Puntero, c_int) -> Puntero;
    FPDFBitmap_Destroy: fn(Puntero);
    FPDF_RenderPageBitmap_Start:
        fn(Puntero, Puntero, c_int, c_int, c_int, c_int, c_int, c_int, *mut Pausa) -> c_int;
    FPDF_RenderPage_Continue: fn(Puntero, *mut Pausa) -> c_int;
    FPDF_RenderPage_Close: fn(Puntero);
    FPDF_PageToDevice: fn(
        Puntero, c_int, c_int, c_int, c_int, c_int, c_double, c_double, *mut c_int, *mut c_int
    ) -> c_int;
    FPDFText_LoadPage: fn(Puntero) -> Puntero;
    FPDFText_ClosePage: fn(Puntero);
    FPDFText_CountChars: fn(Puntero) -> c_int;
    FPDFText_GetUnicode: fn(Puntero, c_int) -> c_uint;
    FPDFText_IsHyphen: fn(Puntero, c_int) -> c_int;
    FPDFText_GetLooseCharBox: fn(Puntero, c_int, *mut Rectangulo) -> c_int;
    FPDFText_GetTextObject: fn(Puntero, c_int) -> Puntero;
    FPDFText_GetFontInfo: fn(Puntero, c_int, *mut u8, c_ulong, *mut c_int) -> c_ulong;
    FPDFText_GetFontSize: fn(Puntero, c_int) -> c_double;
    FPDFText_GetFontWeight: fn(Puntero, c_int) -> c_int;
    FPDFText_GetMatrix: fn(Puntero, c_int, *mut Matriz) -> c_int;
    FPDFText_GetFillColor:
        fn(Puntero, c_int, *mut c_uint, *mut c_uint, *mut c_uint, *mut c_uint) -> c_int;
    FPDFTextObj_GetTextRenderMode: fn(Puntero) -> c_int;
    FPDFLink_Enumerate: fn(Puntero, *mut c_int, *mut Puntero) -> c_int;
    FPDFLink_GetAnnotRect: fn(Puntero, *mut Rectangulo) -> c_int;
    FPDFLink_GetDest: fn(Puntero, Puntero) -> Puntero;
    FPDFLink_GetAnnot: fn(Puntero, Puntero) -> Puntero;
    FPDFPage_GetAnnotCount: fn(Puntero) -> c_int;
    FPDFPage_GetAnnot: fn(Puntero, c_int) -> Puntero;
    FPDFPage_CloseAnnot: fn(Puntero);
    FPDFAnnot_GetRect: fn(Puntero, *mut Rectangulo) -> c_int;
    FPDFAnnot_HasKey: fn(Puntero, *const c_char) -> c_int;
    FPDFAnnot_GetStringValue: fn(Puntero, *const c_char, *mut u16, c_ulong) -> c_ulong;
    FPDFAnnot_GetFormFieldType: fn(Puntero, Puntero) -> c_int;
    FPDFLink_GetAction: fn(Puntero) -> Puntero;
    FPDFBookmark_GetFirstChild: fn(Puntero, Puntero) -> Puntero;
    FPDFBookmark_GetNextSibling: fn(Puntero, Puntero) -> Puntero;
    FPDFBookmark_GetTitle: fn(Puntero, *mut c_void, c_ulong) -> c_ulong;
    FPDFBookmark_GetCount: fn(Puntero) -> c_int;
    FPDFBookmark_GetDest: fn(Puntero, Puntero) -> Puntero;
    FPDFBookmark_GetAction: fn(Puntero) -> Puntero;
    FPDFAction_GetType: fn(Puntero) -> c_ulong;
    FPDFAction_GetDest: fn(Puntero, Puntero) -> Puntero;
    FPDFAction_GetURIPath: fn(Puntero, Puntero, *mut c_char, c_ulong) -> c_ulong;
    FPDFDest_GetDestPageIndex: fn(Puntero, Puntero) -> c_int;
    FPDFDest_GetLocationInPage: fn(
        Puntero, *mut c_int, *mut c_int, *mut c_int, *mut c_float, *mut c_float, *mut c_float
    ) -> c_int;
    FPDFLink_LoadWebLinks: fn(Puntero) -> Puntero;
    FPDFLink_CountWebLinks: fn(Puntero) -> c_int;
    FPDFLink_GetURL: fn(Puntero, c_int, *mut u16, c_int) -> c_int;
    FPDFLink_CountRects: fn(Puntero, c_int) -> c_int;
    FPDFLink_GetRect: fn(
        Puntero, c_int, c_int, *mut c_double, *mut c_double, *mut c_double, *mut c_double
    ) -> c_int;
    FPDFLink_CloseWebLinks: fn(Puntero);
    #[cfg(windows)]
    FPDFPage_Flatten: fn(Puntero, c_int) -> c_int;
    #[cfg(windows)]
    FPDF_RenderPage: fn(Puntero, Puntero, c_int, c_int, c_int, c_int, c_int, c_int) -> c_int;
    FPDF_GetFormType: fn(Puntero) -> c_int;
    FPDFDOC_InitFormFillEnvironment: fn(Puntero, *mut AccionesDeFormulario) -> Puntero;
    FPDFDOC_ExitFormFillEnvironment: fn(Puntero);
    FPDF_SetFormFieldHighlightAlpha: fn(Puntero, u8);
    FORM_OnAfterLoadPage: fn(Puntero, Puntero);
    FORM_OnBeforeClosePage: fn(Puntero, Puntero);
    FPDF_FFLDraw: fn(Puntero, Puntero, Puntero, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDF_GetDefaultSystemFontInfo: fn() -> *mut FuentesDelSistema;
    FPDF_SetSystemFontInfo: fn(*mut FuentesDelSistema);
    FPDF_GetSignatureCount: fn(Puntero) -> c_int;
    FPDF_GetSignatureObject: fn(Puntero, c_int) -> Puntero;
    FPDFSignatureObj_GetContents: fn(Puntero, Puntero, c_ulong) -> c_ulong;
    FPDFSignatureObj_GetByteRange: fn(Puntero, *mut c_int, c_ulong) -> c_ulong;
    FPDFSignatureObj_GetSubFilter: fn(Puntero, *mut c_char, c_ulong) -> c_ulong;
}

#[cfg(windows)]
fn abrir(ruta: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{LOAD_LIBRARY_SEARCH_SYSTEM32, Library};
    // Por su ruta completa, y lo que ella necesite, solo de System32: una DLL plantada junto al
    // documento no se carga nunca.
    unsafe { Library::load_with_flags(ruta, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Into::into) }
}

#[cfg(unix)]
fn abrir(ruta: &Path) -> Result<libloading::Library, libloading::Error> {
    unsafe { libloading::Library::new(ruta) }
}
