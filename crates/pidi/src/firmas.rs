//! Comprueba una firma con los servicios criptográficos de Windows: que lo firmado no cambió, que
//! Windows confía en quien emitió el certificado y, en línea, que no lo haya anulado.
//!
//! A quién se consulta y a quién no:
//! - Primero se comprueba todo sin conexión. Lo alterado ya no pregunta nada.
//! - Si falta la autoridad, solo se le pide a Microsoft la lista de las que reconoce.
//! - Las direcciones que trae un certificado se visitan recién cuando Windows confía en quien lo
//!   emitió. Si no, un PDF cualquiera podría avisarle a su autor que lo abrieron.

use crate::dinamico::{Funcion, funcion};
use pidi_nucleo::firmas::{
    Comprobada, Dictamen, Estado, Firma, Vigencia, certificados, dictaminar,
};
use std::ffi::{CStr, c_void};
use std::fs::File;
use std::io;
use std::ptr::{null, null_mut};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::UI::*;
use windows::Win32::Security::Cryptography::*;
use windows::core::{BOOL, HRESULT, PCSTR, PSTR, PWSTR, Result, s, w};

macro_rules! cripto {
    ($($nombre:ident: fn($($t:ty),*) $(-> $r:ty)?;)*) => {
        /// crypt32, que recién se carga cuando un documento trae firmas.
        #[allow(non_snake_case)]
        struct Cripto { $($nombre: unsafe extern "system" fn($($t),*) $(-> $r)?,)* }

        impl Cripto {
            fn cargar() -> Result<Self> {
                // SAFETY: las firmas son las del paquete `windows`.
                Ok(unsafe { Self { $($nombre: std::mem::transmute::<
                    Funcion,
                    unsafe extern "system" fn($($t),*) $(-> $r)?,
                >(funcion(w!("crypt32.dll"), PCSTR(concat!(stringify!($nombre), "\0").as_ptr()))?),)* } })
            }
        }
    };
}

type Mensaje = *mut c_void;
type Certificado = *mut CERT_CONTEXT;
const TIPO: CERT_QUERY_ENCODING_TYPE =
    CERT_QUERY_ENCODING_TYPE(X509_ASN_ENCODING.0 | PKCS_7_ASN_ENCODING.0);

cripto! {
    CryptMsgOpenToDecode: fn(u32, u32, u32, usize, *const c_void, *const c_void) -> Mensaje;
    CryptMsgUpdate: fn(Mensaje, *const u8, u32, BOOL) -> BOOL;
    CryptMsgGetParam: fn(Mensaje, u32, u32, *mut c_void, *mut u32) -> BOOL;
    CryptMsgControl: fn(Mensaje, u32, u32, *const c_void) -> BOOL;
    CryptMsgClose: fn(Mensaje) -> BOOL;
    CertOpenStore: fn(PCSTR, u32, usize, u32, *const c_void) -> HCERTSTORE;
    CertAddEncodedCertificateToStore: fn(HCERTSTORE, u32, *const u8, u32, u32,
        *mut Certificado) -> BOOL;
    CertEnumCertificatesInStore: fn(HCERTSTORE, Certificado) -> Certificado;
    CertCloseStore: fn(HCERTSTORE, u32) -> BOOL;
    CertGetSubjectCertificateFromStore: fn(HCERTSTORE, u32, *const CERT_INFO) -> Certificado;
    CertFreeCertificateContext: fn(Certificado) -> BOOL;
    CertGetCertificateContextProperty: fn(Certificado, u32, *mut c_void, *mut u32) -> BOOL;
    CertGetNameStringW: fn(Certificado, u32, u32, *const c_void, PWSTR, u32) -> u32;
    CertGetIntendedKeyUsage: fn(u32, *const CERT_INFO, *mut u8, u32) -> BOOL;
    CertGetEnhancedKeyUsage: fn(Certificado, u32, *mut CTL_USAGE, *mut u32) -> BOOL;
    CertGetCertificateChain: fn(HCERTCHAINENGINE, Certificado, *const FILETIME, HCERTSTORE,
        *const CERT_CHAIN_PARA, u32, *const c_void, *mut *mut CERT_CHAIN_CONTEXT) -> BOOL;
    CertFreeCertificateChain: fn(*mut CERT_CHAIN_CONTEXT);
    CryptMemFree: fn(*const c_void);
}

/// Aparte de las demás, porque Wine no la tiene.
type VerificarSello = unsafe extern "system" fn(
    *const u8,
    u32,
    *const u8,
    u32,
    HCERTSTORE,
    *mut *mut CRYPT_TIMESTAMP_CONTEXT,
    *mut Certificado,
    *mut HCERTSTORE,
) -> BOOL;

/// Hace algo al salir, pase lo que pase.
struct AlSalir<F: FnMut()>(F);

impl<F: FnMut()> Drop for AlSalir<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Tiempo máximo para todas las consultas de un certificado.
const ESPERA_MS: u32 = 10_000;

/// Hasta dónde se puede llegar para comprobar un certificado.
#[derive(Clone, Copy, PartialEq)]
enum Red {
    Nada,
    /// Solo a Microsoft, por la lista de autoridades.
    Autoridades,
    /// También a quien emitió el certificado, para saber si lo anuló.
    Emisor,
}

/// Con quién se comprueba. `consultar` permite conectarse.
#[derive(Clone, Copy)]
struct Medios<'a> {
    autoridades: HCERTCHAINENGINE,
    /// Los que trae el documento, para llegar hasta la autoridad. No hacen confiable a nadie.
    otros: &'a [Vec<u8>],
    consultar: bool,
}

/// El certificado de quien firmó, para mostrarlo.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Firmante {
    pub quien: String,
    /// Todo en DER.
    certificado: Vec<u8>,
    /// Los que venían con él y ayudan a llegar hasta la autoridad.
    otros: Vec<Vec<u8>>,
}

/// Resume las firmas de un documento. Lee el archivo entero y puede esperar a la red: va en su propio
/// hilo. `avisar` recibe lo que se sabe, si todavía falta consultar en línea y quiénes firmaron.
pub fn revisar(
    firmas: &[Firma],
    archivo: io::Result<File>,
    contrasena: &str,
    avisar: impl FnMut(Dictamen, bool, Vec<Firmante>),
) {
    revisar_con(firmas, archivo, contrasena, HCERTCHAINENGINE::default(), avisar);
}

fn revisar_con(
    firmas: &[Firma],
    archivo: io::Result<File>,
    contrasena: &str,
    autoridades: HCERTCHAINENGINE,
    mut avisar: impl FnMut(Dictamen, bool, Vec<Firmante>),
) {
    let (Ok(archivo), Ok(cripto)) = (archivo, Cripto::cargar()) else {
        return avisar(Dictamen::imposible(), false, vec![]);
    };
    let otros = certificados(&archivo, contrasena);
    let pasada = |consultar| {
        let medios = Medios { autoridades, otros: &otros, consultar };
        let mut firmantes = vec![];
        let d = dictaminar(firmas, &archivo, contrasena, |f| {
            let mut quien = Firmante::default();
            let c = unsafe { cripto.comprobar(f, &archivo, medios, &mut quien) };
            let nuevo = |f: &Firmante| f.certificado != quien.certificado;
            if !quien.certificado.is_empty() && firmantes.iter().all(nuevo) {
                firmantes.push(quien);
            }
            c
        });
        (d, firmantes)
    };
    let (local, firmantes) = pasada(false);
    match local.estado {
        // La red no lo va a mejorar.
        Estado::Alterada | Estado::NoComprobable => return avisar(local, false, firmantes),
        // Puede que solo falte la autoridad: mejor no alarmar antes de tiempo.
        Estado::SinConfianza | Estado::FaltaAutoridad => {}
        _ => avisar(local, true, firmantes),
    }
    let (final_, firmantes) = pasada(true);
    avisar(final_, false, firmantes);
}

/// Abre la ventana de certificados de Windows. Vuelve cuando se cierra.
pub fn mostrar(padre: HWND, f: &Firmante) {
    // SAFETY: es la firma que publica Microsoft.
    type Ver = unsafe extern "system" fn(*const CRYPTUI_VIEWCERTIFICATE_STRUCTW, *mut BOOL) -> BOOL;
    let ver = funcion(w!("cryptui.dll"), s!("CryptUIDlgViewCertificateW"));
    let (Ok(ver), Ok(cripto)) = (ver, Cripto::cargar()) else { return };
    unsafe {
        let ver = std::mem::transmute::<Funcion, Ver>(ver);
        let almacen = (cripto.CertOpenStore)(CERT_STORE_PROV_MEMORY, 0, 0, 0, null());
        if almacen.is_invalid() {
            return;
        }
        let _a = AlSalir(|| _ = (cripto.CertCloseStore)(almacen, 0));
        cripto.sumar(almacen, &f.otros);
        let cert = cripto.agregar(almacen, &f.certificado);
        if cert.is_null() {
            return;
        }
        let _c = AlSalir(|| _ = (cripto.CertFreeCertificateContext)(cert));
        let mut almacenes = [almacen];
        let que = CRYPTUI_VIEWCERTIFICATE_STRUCTW {
            dwSize: size_of::<CRYPTUI_VIEWCERTIFICATE_STRUCTW>() as u32,
            hwndParent: padre,
            // Solo informa: ni sale a buscar nada ni ofrece instalar lo que trae un PDF.
            dwFlags: CRYPTUI_CACHE_ONLY_URL_RETRIEVAL
                | CRYPTUI_DISABLE_ADDTOSTORE
                | CRYPTUI_DISABLE_EDITPROPERTIES,
            pCertContext: cert,
            cStores: 1,
            rghStores: almacenes.as_mut_ptr(),
            ..Default::default()
        };
        _ = ver(&que, &mut BOOL::default());
    }
}

/// `STATUS_INVALID_SIGNATURE`: lo que dice Windows si la firma no la hizo la clave del certificado.
const FIRMA_AJENA: HRESULT = HRESULT(0xC000_A000_u32 as i32);
const RESUMENES_DEBILES: [&[u8]; 4] =
    [b"1.3.14.3.2.26", b"1.2.840.113549.2.5", b"1.2.840.113549.2.4", b"1.2.840.113549.2.2"];
const RESUMEN: &[u8] = b"1.2.840.113549.1.9.4";
const SELLO: &[u8] = b"1.2.840.113549.1.9.16.2.14";
const USO_SITIO_WEB: &[u8] = b"1.3.6.1.5.5.7.3.1";
/// Correo, documentos según el IETF, Microsoft y Adobe, y cualquiera.
const USOS_DE_FIRMA: [&[u8]; 5] = [
    b"1.3.6.1.5.5.7.3.4",
    b"1.3.6.1.5.5.7.3.36",
    b"1.3.6.1.4.1.311.10.3.12",
    b"1.2.840.113583.1.1.5",
    b"2.5.29.37.0",
];

/// Windows devuelve por acá el contenido que lee, y Pidi ya lo tiene.
unsafe extern "system" fn nada(_: *const c_void, _: *const u8, _: u32, _: BOOL) -> BOOL {
    true.into()
}

/// SAFETY: `p` es nulo o un texto terminado en cero, y vive más que lo que se devuelve.
unsafe fn texto<'a>(p: PSTR) -> &'a [u8] {
    if p.is_null() { b"" } else { unsafe { CStr::from_ptr(p.0.cast()).to_bytes() } }
}

/// SAFETY: `p` apunta a `n` elementos, o `n` es cero.
unsafe fn lista<'a, T>(p: *const T, n: u32) -> &'a [T] {
    if n == 0 || p.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p, n as usize) } }
}

fn en_wine() -> bool {
    funcion(w!("ntdll.dll"), s!("wine_get_version")).is_ok()
}

/// Lo que dijo Windows de un certificado y de quienes lo respaldan.
struct Cadena {
    errores: u32,
    /// Cuándo se anuló el primero de ellos, si se sabe.
    anulada: Option<u64>,
    /// Lo único que falla es que no está la autoridad de Costa Rica.
    falta_costa_rica: bool,
}

/// La huella de «CA RAIZ NACIONAL - COSTA RICA v2», la que publica el Banco Central. Windows no la
/// trae: la ponen los programas de Firma Digital.
const RAIZ_COSTA_RICA: [u8; 20] = [
    0x68, 0xA2, 0x4D, 0x2B, 0x2C, 0xB5, 0xC4, 0xCE, 0x9F, 0xE3, 0x00, 0xE3, 0xB6, 0xFC, 0xD1, 0xDF,
    0xEE, 0xB9, 0xC3, 0x11,
];

/// Cómo se llaman las autoridades de Costa Rica. El nombre lo puede copiar cualquiera: solo sirve
/// para dar una pista, nunca para confiar.
fn es_de_costa_rica(emisor: &str) -> bool {
    ["CA RAIZ NACIONAL - COSTA RICA", "CA SINPE - PERSONA "].iter().any(|n| emisor.starts_with(n))
        || emisor.starts_with("CA POLITICA ") && emisor.contains(" - COSTA RICA")
}

const SIN_RESPUESTA: u32 = CERT_TRUST_REVOCATION_STATUS_UNKNOWN | CERT_TRUST_IS_OFFLINE_REVOCATION;

impl Cadena {
    fn estado(&self) -> Estado {
        match self.errores & !SIN_RESPUESTA {
            0 => Estado::Valida,
            e if e & CERT_TRUST_IS_REVOKED != 0 => Estado::Revocada,
            CERT_TRUST_IS_NOT_TIME_VALID => Estado::Vencida,
            _ if self.falta_costa_rica => Estado::FaltaAutoridad,
            _ => Estado::SinConfianza,
        }
    }

    fn sin_autoridad(&self) -> bool {
        matches!(self.estado(), Estado::SinConfianza | Estado::FaltaAutoridad)
    }

    fn vigencia(&self) -> Vigencia {
        match self.errores & SIN_RESPUESTA {
            0 => Vigencia::Confirmada,
            _ => Vigencia::SinConfirmar,
        }
    }

    /// Windows no mira cuándo se anuló. Lo que ya estaba sellado a esa hora sigue valiendo.
    fn antes_de(mut self, sellada: &FILETIME) -> Self {
        if self.anulada.is_some_and(|a| numero(sellada) < a) {
            self.errores &= !CERT_TRUST_IS_REVOKED;
        }
        self
    }
}

fn numero(f: &FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// `None` también si alguna anulación no trae fecha: entonces no se puede disculpar ninguna firma.
unsafe fn primera_anulacion(c: &CERT_CHAIN_CONTEXT) -> Option<u64> {
    let mut primera = None;
    unsafe {
        for &cadena in lista(c.rgpChain, c.cChain) {
            for &e in lista((*cadena).rgpElement, (*cadena).cElement) {
                if (*e).TrustStatus.dwErrorStatus & CERT_TRUST_IS_REVOKED == 0 {
                    continue;
                }
                let fecha = (*e)
                    .pRevocationInfo
                    .as_ref()
                    .and_then(|r| r.pCrlInfo.as_ref())
                    .and_then(|i| i.pCrlEntry.as_ref())
                    .map(|e| numero(&e.RevocationDate))?;
                primera = Some(primera.map_or(fecha, |p: u64| p.min(fecha)));
            }
        }
    }
    primera
}

impl Cripto {
    unsafe fn comprobar(
        &self,
        f: &Firma,
        archivo: &File,
        medios: Medios,
        firmante: &mut Firmante,
    ) -> Comprobada {
        let r = unsafe { self.estado(f, archivo, medios, firmante) };
        let quien = firmante.quien.clone();
        match r {
            Some((estado, vigencia)) => Comprobada { estado, vigencia, quien },
            None => Comprobada::imposible(quien),
        }
    }

    /// `None` si Pidi no sabe comprobarla.
    unsafe fn estado(
        &self,
        f: &Firma,
        archivo: &File,
        medios: Medios,
        quien: &mut Firmante,
    ) -> Option<(Estado, Vigencia)> {
        let sin_mas = |e| Some((e, Vigencia::SinConfirmar));
        if !matches!(f.formato.as_str(), "adbe.pkcs7.detached" | "ETSI.CAdES.detached") {
            return None;
        }
        unsafe {
            // Sin esto, el documento tendría que estar entero en memoria.
            let por_partes = CMSG_STREAM_INFO {
                cbContent: u32::MAX, // largo sin declarar
                pfnStreamOutput: Some(nada),
                ..Default::default()
            };
            let por_partes = (&raw const por_partes).cast();
            let m =
                (self.CryptMsgOpenToDecode)(TIPO.0, CMSG_DETACHED_FLAG, 0, 0, null(), por_partes);
            if m.is_null() {
                return None;
            }
            let _m = AlSalir(|| _ = (self.CryptMsgClose)(m));
            let der = f.der();
            (self.CryptMsgUpdate)(m, der.as_ptr(), der.len() as u32, true.into()).ok().ok()?;
            let mut bien = true;
            f.leer(archivo, |b, ultima| {
                bien &=
                    (self.CryptMsgUpdate)(m, b.as_ptr(), b.len() as u32, ultima.into()).as_bool()
            })
            .ok()?;

            let cuantos = self.dato(m, CMSG_SIGNER_COUNT_PARAM)?;
            if !bien || cuantos.first() != Some(&1) {
                return None;
            }
            let almacen = (self.CertOpenStore)(CERT_STORE_PROV_MSG, TIPO.0, 0, 0, m);
            if almacen.is_invalid() {
                return None;
            }
            let _a = AlSalir(|| _ = (self.CertCloseStore)(almacen, 0));
            self.sumar(almacen, medios.otros);
            let cual = self.dato(m, CMSG_SIGNER_CERT_INFO_PARAM)?;
            let cert =
                (self.CertGetSubjectCertificateFromStore)(almacen, TIPO.0, cual.as_ptr().cast());
            if cert.is_null() {
                return None;
            }
            let _c = AlSalir(|| _ = (self.CertFreeCertificateContext)(cert));
            let mut otros = vec![];
            let mut c = null_mut();
            loop {
                c = (self.CertEnumCertificatesInStore)(almacen, c);
                if c.is_null() {
                    break;
                }
                otros.push(lista((*c).pbCertEncoded, (*c).cbCertEncoded).to_vec());
            }
            let certificado = lista((*cert).pbCertEncoded, (*cert).cbCertEncoded).to_vec();
            *quien = Firmante { quien: self.nombre(cert, 0), certificado, otros };

            let p = CMSG_CTRL_VERIFY_SIGNATURE_EX_PARA {
                cbSize: size_of::<CMSG_CTRL_VERIFY_SIGNATURE_EX_PARA>() as u32,
                dwSignerType: CMSG_VERIFY_SIGNER_CERT,
                pvSigner: cert.cast(),
                ..Default::default()
            };
            let p = (&raw const p).cast();
            if !(self.CryptMsgControl)(m, 0, CMSG_CTRL_VERIFY_SIGNATURE_EX, p).as_bool() {
                let error = GetLastError().to_hresult();
                let cambio = [CRYPT_E_HASH_VALUE, NTE_BAD_SIGNATURE, FIRMA_AJENA].contains(&error);
                return cambio.then_some((Estado::Alterada, Vigencia::SinConfirmar));
            }
            let firmante = self.dato(m, CMSG_SIGNER_INFO_PARAM)?;
            // SAFETY: `dato` alinea a 8 bytes, y Windows dejó ahí esta estructura.
            let firmante = &*firmante.as_ptr().cast::<CMSG_SIGNER_INFO>();
            // Lo que se firma no es el documento, sino una lista que incluye su resumen. Windows ya
            // los comparó. Wine no, y ahí lo hace Pidi: en Windows este dato es el resumen de la
            // lista, no el del documento.
            let atributos = lista(firmante.AuthAttrs.rgAttr, firmante.AuthAttrs.cAttr);
            if !atributos.is_empty() {
                let mut firmado = atributos.iter().filter(|a| texto(a.pszObjId) == RESUMEN);
                let (Some(a), None) = (firmado.next(), firmado.next()) else { return None };
                let [valor] = lista(a.rgValue, a.cValue) else { return None };
                let mut n = 0;
                let real = self.dato_con_largo(m, CMSG_COMPUTED_HASH_PARAM, &mut n)?;
                let real = lista(real.as_ptr().cast::<u8>(), n);
                // Una cadena de bytes en DER: el tipo, el largo y los bytes.
                match lista(valor.pbData, valor.cbData) {
                    [4, largo, resto @ ..] if *largo as usize == resto.len() => {
                        if en_wine() && (real.is_empty() || resto != real) {
                            return sin_mas(Estado::Alterada);
                        }
                    }
                    _ => return None,
                }
            }
            // Con estos métodos se puede fabricar otro documento con la misma firma.
            if RESUMENES_DEBILES.contains(&texto(firmante.HashAlgorithm.pszObjId)) {
                return None;
            }
            if !self.sirve_para_firmar(cert) {
                return sin_mas(Estado::SinConfianza);
            }
            let ahora = self.confianza(cert, almacen, medios, None, None);
            if !matches!(ahora.estado(), Estado::Vencida | Estado::Revocada) {
                return Some((ahora.estado(), ahora.vigencia()));
            }
            // Un sello de tiempo puede probar que se firmó antes de que venciera o lo anularan.
            let Some(hora) = self.hora_sellada(firmante, almacen, medios) else {
                return sin_mas(ahora.estado());
            };
            let entonces = self.confianza(cert, almacen, medios, Some(&hora), None).antes_de(&hora);
            Some(match (entonces.estado(), entonces.vigencia()) {
                (Estado::Valida, Vigencia::Confirmada) => (Estado::Valida, Vigencia::AlFirmar),
                otro => otro,
            })
        }
    }

    /// Un dato del mensaje, alineado para leerlo como estructura.
    unsafe fn dato(&self, m: Mensaje, cual: u32) -> Option<Vec<u64>> {
        unsafe { self.dato_con_largo(m, cual, &mut 0) }
    }

    unsafe fn dato_con_largo(&self, m: Mensaje, cual: u32, n: &mut u32) -> Option<Vec<u64>> {
        unsafe {
            (self.CryptMsgGetParam)(m, cual, 0, null_mut(), n).ok().ok()?;
            let mut b = vec![0u64; n.div_ceil(8).max(1) as usize];
            (self.CryptMsgGetParam)(m, cual, 0, b.as_mut_ptr().cast(), n).ok().ok()?;
            Some(b)
        }
    }

    /// Si alguno no se puede agregar, la cadena queda incompleta y la firma sale en ámbar.
    unsafe fn sumar(&self, almacen: HCERTSTORE, otros: &[Vec<u8>]) {
        for c in otros {
            unsafe {
                let c = self.agregar(almacen, c);
                if !c.is_null() {
                    _ = (self.CertFreeCertificateContext)(c);
                }
            }
        }
    }

    /// Lo que devuelve hay que liberarlo. Nulo si no se pudo.
    unsafe fn agregar(&self, almacen: HCERTSTORE, der: &[u8]) -> Certificado {
        let mut c = null_mut();
        let (p, n) = (der.as_ptr(), der.len() as u32);
        let como = CERT_STORE_ADD_USE_EXISTING;
        unsafe {
            _ = (self.CertAddEncodedCertificateToStore)(almacen, TIPO.0, p, n, como, &mut c);
        }
        c
    }

    /// De quién es el certificado o, con `CERT_NAME_ISSUER_FLAG`, quién lo emitió.
    unsafe fn nombre(&self, cert: Certificado, opciones: u32) -> String {
        const LARGO: usize = 60;
        let mut b = [0u16; 256];
        let tipo = CERT_NAME_SIMPLE_DISPLAY_TYPE;
        let n = unsafe {
            let (letras, largo) = (PWSTR(b.as_mut_ptr()), b.len() as u32);
            (self.CertGetNameStringW)(cert, tipo, opciones, null(), letras, largo)
        } as usize;
        let t = String::from_utf16_lossy(&b[..n.saturating_sub(1)]);
        // Lo escribió quien pidió el certificado: que no pueda desordenar el texto de la franja.
        let raro = |c: char| {
            c.is_control()
                || matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}')
        };
        let limpio: Vec<char> = t.trim().chars().filter(|&c| !raro(c)).collect();
        match limpio.len() {
            0..=LARGO => limpio.into_iter().collect(),
            _ => limpio[..LARGO].iter().collect::<String>() + "…",
        }
    }

    /// Un certificado de sitio web también es confiable para Windows, pero no identifica a quien
    /// firma un documento.
    unsafe fn sirve_para_firmar(&self, cert: Certificado) -> bool {
        unsafe {
            let mut uso = [0u8; 2];
            let hay = (self.CertGetIntendedKeyUsage)(TIPO.0, (*cert).pCertInfo, &mut uso[0], 2);
            // Firma digital o no repudio.
            if hay.as_bool() && uso[0] & 0xC0 == 0 {
                return false;
            }
            let mut n = 0;
            let solo_extension = CERT_FIND_EXT_ONLY_ENHKEY_USAGE_FLAG.0;
            if !(self.CertGetEnhancedKeyUsage)(cert, solo_extension, null_mut(), &mut n).as_bool() {
                return true;
            }
            let mut b = vec![0u64; n.div_ceil(8).max(2) as usize];
            let usos = b.as_mut_ptr().cast::<CTL_USAGE>();
            if !(self.CertGetEnhancedKeyUsage)(cert, solo_extension, usos, &mut n).as_bool() {
                return false;
            }
            let usos = lista((*usos).rgpszUsageIdentifier, (*usos).cUsageIdentifier);
            let tiene = |u: &[u8]| usos.iter().any(|&p| texto(p) == u);
            USOS_DE_FIRMA.iter().any(|u| tiene(u)) || !tiene(USO_SITIO_WEB)
        }
    }

    /// Si la cadena llega a una autoridad en la que Windows confía, ahora o a esa hora.
    unsafe fn confianza(
        &self,
        cert: Certificado,
        almacen: HCERTSTORE,
        medios: Medios,
        hora: Option<&FILETIME>,
        uso: Option<PCSTR>,
    ) -> Cadena {
        let armar = |red| unsafe { self.cadena(cert, almacen, medios.autoridades, hora, uso, red) };
        let mut c = armar(Red::Nada);
        // Wine no actualiza esa lista y, en su lugar, visitaría la dirección del desconocido.
        if medios.consultar && c.sin_autoridad() && !en_wine() {
            c = armar(Red::Autoridades);
        }
        // Recién con la autoridad reconocida se visita a quien emitió el certificado.
        if medios.consultar && matches!(c.estado(), Estado::Valida | Estado::Vencida) {
            c = armar(Red::Emisor);
        }
        c
    }

    unsafe fn cadena(
        &self,
        cert: Certificado,
        almacen: HCERTSTORE,
        autoridades: HCERTCHAINENGINE,
        hora: Option<&FILETIME>,
        uso: Option<PCSTR>,
        red: Red,
    ) -> Cadena {
        let mut uso = uso.map(|u| PSTR(u.0.cast_mut()));
        let mut p = CERT_CHAIN_PARA {
            cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
            dwUrlRetrievalTimeout: ESPERA_MS,
            ..Default::default()
        };
        if let Some(u) = &mut uso {
            p.RequestedUsage.Usage = CTL_USAGE { cUsageIdentifier: 1, rgpszUsageIdentifier: u };
        }
        // Nunca se baja un certificado de la dirección que diga otro.
        let siempre = CERT_CHAIN_DISABLE_AIA | CERT_CHAIN_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT;
        let opciones = siempre
            | match red {
                Red::Nada => {
                    CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL
                        | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE
                        | CERT_CHAIN_REVOCATION_CHECK_CACHE_ONLY
                }
                Red::Autoridades => CERT_CHAIN_REVOCATION_CHECK_CACHE_ONLY,
                Red::Emisor => CERT_CHAIN_REVOCATION_ACCUMULATIVE_TIMEOUT,
            };
        unsafe {
            let hora = hora.map_or(null(), |h| h as *const _);
            let mut c = null_mut();
            let hay = (self.CertGetCertificateChain)(
                autoridades,
                cert,
                hora,
                almacen,
                &p,
                opciones,
                null(),
                &mut c,
            );
            if !hay.as_bool() || c.is_null() {
                let errores = CERT_TRUST_IS_PARTIAL_CHAIN;
                return Cadena { errores, anulada: None, falta_costa_rica: false };
            }
            let r = Cadena {
                errores: (*c).TrustStatus.dwErrorStatus,
                anulada: primera_anulacion(&*c),
                falta_costa_rica: self.falta_costa_rica(&*c),
            };
            (self.CertFreeCertificateChain)(c);
            r
        }
    }

    /// Si con instalar los certificados de Costa Rica se podría saber si es confiable. No cambia lo
    /// que vale la firma: solo qué se le explica a la persona.
    unsafe fn falta_costa_rica(&self, c: &CERT_CHAIN_CONTEXT) -> bool {
        const FALTA: u32 = CERT_TRUST_IS_PARTIAL_CHAIN | CERT_TRUST_IS_UNTRUSTED_ROOT;
        const APARTE: u32 = SIN_RESPUESTA | CERT_TRUST_IS_NOT_TIME_VALID;
        let errores = c.TrustStatus.dwErrorStatus;
        if errores & FALTA == 0 || errores & !(FALTA | APARTE) != 0 {
            return false;
        }
        unsafe {
            let ultimo = lista(c.rgpChain, c.cChain)
                .first()
                .and_then(|&cadena| lista((*cadena).rgpElement, (*cadena).cElement).last());
            let Some(&ultimo) = ultimo else { return false };
            let cert = (*ultimo).pCertContext.cast_mut();
            if !es_de_costa_rica(&self.nombre(cert, CERT_NAME_ISSUER_FLAG)) {
                return false;
            }
            // Llegó hasta el final: tiene que ser la verdadera, no una con el mismo nombre.
            if errores & CERT_TRUST_IS_UNTRUSTED_ROOT != 0
                && self.huella(cert) != Some(RAIZ_COSTA_RICA)
            {
                return false;
            }
            !self.tiene_la_raiz()
        }
    }

    /// Si la autoridad de Costa Rica ya está entre las de esta computadora o este usuario.
    unsafe fn tiene_la_raiz(&self) -> bool {
        let opciones = CERT_SYSTEM_STORE_CURRENT_USER
            | CERT_STORE_READONLY_FLAG.0
            | CERT_STORE_OPEN_EXISTING_FLAG.0;
        unsafe {
            let raices = w!("ROOT").as_ptr().cast();
            let a = (self.CertOpenStore)(CERT_STORE_PROV_SYSTEM_W, 0, 0, opciones, raices);
            if a.is_invalid() {
                return false;
            }
            let _a = AlSalir(|| _ = (self.CertCloseStore)(a, 0));
            let mut c = null_mut();
            loop {
                c = (self.CertEnumCertificatesInStore)(a, c);
                if c.is_null() {
                    return false;
                }
                if self.huella(c) == Some(RAIZ_COSTA_RICA) {
                    _ = (self.CertFreeCertificateContext)(c);
                    return true;
                }
            }
        }
    }

    unsafe fn huella(&self, cert: Certificado) -> Option<[u8; 20]> {
        let (mut b, mut n) = ([0; 20], 20);
        let (cual, a) = (CERT_SHA1_HASH_PROP_ID, b.as_mut_ptr().cast());
        let hay = unsafe { (self.CertGetCertificateContextProperty)(cert, cual, a, &mut n) };
        (hay.as_bool() && n == 20).then_some(b)
    }

    /// La hora que certifica un tercero, si el sello es de esta firma y Windows confía en él.
    unsafe fn hora_sellada(
        &self,
        firmante: &CMSG_SIGNER_INFO,
        almacen: HCERTSTORE,
        medios: Medios,
    ) -> Option<FILETIME> {
        unsafe {
            let otros = &firmante.UnauthAttrs;
            let sello = lista(otros.rgAttr, otros.cAttr)
                .iter()
                .find(|a| texto(a.pszObjId) == SELLO)
                .and_then(|a| lista(a.rgValue, a.cValue).first())?;
            let firma = &firmante.EncryptedHash;
            let (mut contexto, mut cert, mut suyo) =
                (null_mut(), null_mut(), HCERTSTORE::default());
            let verificar = funcion(w!("crypt32.dll"), s!("CryptVerifyTimeStampSignature")).ok()?;
            let verificar = std::mem::transmute::<Funcion, VerificarSello>(verificar);
            verificar(
                sello.pbData,
                sello.cbData,
                firma.pbData,
                firma.cbData,
                almacen,
                &mut contexto,
                &mut cert,
                &mut suyo,
            )
            .ok()
            .ok()?;
            let _s = AlSalir(|| {
                (self.CryptMemFree)(contexto.cast());
                _ = (self.CertFreeCertificateContext)(cert);
                _ = (self.CertCloseStore)(suyo, 0);
            });
            self.sumar(suyo, medios.otros);
            // Windows no alinea esta estructura.
            let hora = (&raw const (*(*contexto).pTimeStamp).ftTime).read_unaligned();
            let uso = Some(s!("1.3.6.1.5.5.7.3.8")); // sellado de tiempo
            let sello = self.confianza(cert, suyo, medios, Some(&hora), uso).antes_de(&hora);
            (sello.estado() == Estado::Valida).then_some(hora)
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pidi_nucleo::Motor;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Mutex};

    fn raiz() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// Confía solo en la autoridad de prueba, sin tocar los certificados de la computadora. Wine no
    /// ofrece eso: ahí la autoridad de prueba es una más del sistema.
    fn autoridades() -> HCERTCHAINENGINE {
        if en_wine() {
            return HCERTCHAINENGINE::default();
        }
        let der = std::fs::read(raiz().join("muestras/firmas/raiz.cer")).unwrap();
        unsafe {
            let a = CertOpenStore(CERT_STORE_PROV_MEMORY, TIPO, None, Default::default(), None);
            let a = a.unwrap();
            CertAddEncodedCertificateToStore(Some(a), TIPO, &der, CERT_STORE_ADD_ALWAYS, None)
                .unwrap();
            let c = CERT_CHAIN_ENGINE_CONFIG {
                cbSize: size_of::<CERT_CHAIN_ENGINE_CONFIG>() as u32,
                hExclusiveRoot: a,
                ..Default::default()
            };
            let mut m = HCERTCHAINENGINE::default();
            CertCreateCertificateChainEngine(&c, &mut m).unwrap();
            m
        }
    }

    /// Hace de emisor: entrega las listas de anulados y anota lo que le piden. Los certificados de
    /// prueba traen esta dirección, que no sale de la computadora.
    fn emisor() -> Arc<Mutex<Vec<String>>> {
        let pedidos = Arc::new(Mutex::new(vec![]));
        let suyos = pedidos.clone();
        let puerta = TcpListener::bind("127.0.0.1:47611").unwrap();
        std::thread::spawn(move || {
            for c in puerta.incoming() {
                let mut c = c.unwrap();
                let mut linea = String::new();
                _ = BufReader::new(&c).read_line(&mut linea);
                let nombre = linea.split([' ', '/']).nth(2).unwrap_or_default().to_string();
                let datos = std::fs::read(raiz().join("muestras/firmas").join(&nombre));
                suyos.lock().unwrap().push(nombre);
                let datos = datos.unwrap_or_default();
                let n = datos.len();
                _ = write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/pkix-crl\r\nContent-Length: {n}\r\nConnection: close\r\n\r\n"
                );
                _ = c.write_all(&datos);
            }
        });
        pedidos
    }

    #[test]
    fn cada_documento_recibe_lo_suyo() {
        let motor = Motor::cargar(&raiz().join("terceros/pdfium/win-x64/bin/pdfium.dll")).unwrap();
        let autoridades = autoridades();
        let revisar = |n: &str, a| {
            let d = motor.abrir(&raiz().join(format!("muestras/firmas/{n}.pdf")), None).unwrap();
            assert!(d.firmado(), "{n}");
            let (firmas, archivo) = d.firmas();
            let (mut avisos, mut firmantes) = (vec![], vec![]);
            revisar_con(&firmas, archivo, &d.contrasena(), a, |d, falta, f| {
                let nombres: Vec<_> = f.iter().map(|f| f.quien.clone()).collect();
                assert!(d.quienes.iter().all(|q| nombres.contains(q)), "{n}: {nombres:?}");
                avisos.push((d, falta));
                firmantes = f;
            });
            assert!(!avisos.last().unwrap().1, "{n}: quedó consultando");
            println!("{n}: {avisos:?}");
            (avisos, firmantes)
        };
        use Estado::*;
        use Vigencia::*;
        let pedidos = emisor();
        // Sin nadie que responda, vale lo que se sabe sin conexión.
        let (avisos, _) = revisar("sin-respuesta", autoridades);
        assert_eq!(avisos.len(), 2);
        assert_eq!((avisos[1].0.estado, avisos[1].0.vigencia), (Valida, SinConfirmar));
        pedidos.lock().unwrap().clear();

        // Wine no sabe comprobar sellos de tiempo.
        let sellada = |sin: Estado| match en_wine() {
            true => (sin, SinConfirmar),
            false => (Valida, AlFirmar),
        };
        let mut fallas = vec![];
        for (nombre, (estado, vigencia), quienes) in [
            // Primero lo que no debe preguntarle nada a nadie.
            ("alterada", (Alterada, SinConfirmar), "Ana Ejemplo"),
            ("falsificada", (Alterada, SinConfirmar), "Ana Ejemplo"),
            ("desconocida", (SinConfianza, SinConfirmar), "Ana Ejemplo"),
            ("sitio-web", (SinConfianza, SinConfirmar), "www.ejemplo.test"),
            ("falta-costa-rica", (FaltaAutoridad, SinConfirmar), "Ana Ejemplo"),
            // Trae una autoridad propia con el nombre de la verdadera.
            ("imita-costa-rica", (SinConfianza, SinConfirmar), "Ana Ejemplo"),
            ("valida", (Valida, Confirmada), "Ana Ejemplo"),
            ("dos-firmas", (Valida, Confirmada), "Ana Ejemplo, Luis Muestra"),
            ("largo-plazo", (Valida, Confirmada), "Ana Ejemplo"),
            ("agregada", (Agregados, Confirmada), "Ana Ejemplo"),
            ("agregada-con-sello", (Agregados, Confirmada), "Ana Ejemplo"),
            ("vencida", (Vencida, SinConfirmar), "Eva Vencida"),
            ("vencida-con-sello", sellada(Vencida), "Eva Vencida"),
            ("vencida-sello-tardio", (Vencida, SinConfirmar), "Eva Vencida"),
            ("anulada", (Revocada, SinConfirmar), "Nora Anulada"),
            ("anulada-con-sello", sellada(Revocada), "Nora Anulada"),
            ("anulada-sello-tardio", (Revocada, SinConfirmar), "Nora Anulada"),
        ] {
            if nombre == "valida" {
                assert_eq!(*pedidos.lock().unwrap(), Vec::<String>::new());
            }
            let r = revisar(nombre, autoridades).0.pop().unwrap().0;
            let vigencia_bien = r.vigencia == vigencia || estado != Valida;
            if r.estado != estado || !vigencia_bien || r.quienes.join(", ") != quienes {
                fallas.push(nombre);
            }
        }
        let emitidos = pedidos;
        let pedidos = emitidos.lock().unwrap();
        println!("pedidos: {pedidos:?}");
        assert!(fallas.is_empty(), "{fallas:?}");
        assert!(pedidos.iter().any(|p| p == "emisor.crl"));
        assert!(pedidos.iter().all(|p| !p.starts_with("otra")), "visitó a un desconocido");
        // La autoridad de prueba no vale fuera de las pruebas.
        if !en_wine() {
            let (r, _) = revisar("valida", HCERTCHAINENGINE::default());
            assert_eq!(r[0].0.estado, SinConfianza);
            // La ventana del certificado es de Windows, y tampoco puede visitar a un desconocido.
            drop(pedidos);
            let (_, firmantes) = revisar("desconocida", autoridades);
            let ventana = std::thread::spawn(move || mostrar(HWND::default(), &firmantes[0]));
            std::thread::sleep(std::time::Duration::from_secs(4));
            assert!(!ventana.is_finished(), "la ventana no se quedó abierta");
            let pedidos = emitidos.lock().unwrap();
            println!("pedidos: {pedidos:?}");
            assert!(pedidos.iter().all(|p| !p.starts_with("otra")), "la ventana visitó a otro");
        }
        let d = motor.abrir(&raiz().join("muestras/factura.pdf"), None).unwrap();
        assert!(!d.firmado());
    }

    /// Los certificados verdaderos, que son públicos. `raiz` dice si también viene la autoridad.
    fn politica_de_costa_rica(raiz_incluida: bool) -> Estado {
        let cripto = Cripto::cargar().unwrap();
        let leer = |n: &str| std::fs::read(raiz().join("muestras/costa-rica").join(n)).unwrap();
        unsafe {
            let a = (cripto.CertOpenStore)(CERT_STORE_PROV_MEMORY, 0, 0, 0, null());
            if raiz_incluida {
                cripto.sumar(a, &[leer("raiz-v2.crt")]);
            }
            let c = cripto.agregar(a, &leer("politica-persona-fisica-v2.crt"));
            assert!(!c.is_null());
            let medios = Medios { autoridades: Default::default(), otros: &[], consultar: false };
            let estado = cripto.confianza(c, a, medios, None, None).estado();
            _ = (cripto.CertFreeCertificateContext)(c);
            _ = (cripto.CertCloseStore)(a, 0);
            estado
        }
    }

    #[test]
    fn reconoce_a_la_autoridad_verdadera() {
        assert_eq!(politica_de_costa_rica(false), Estado::FaltaAutoridad);
        assert_eq!(politica_de_costa_rica(true), Estado::FaltaAutoridad);
        assert!(es_de_costa_rica("CA SINPE - PERSONA FISICA v2"));
        assert!(!es_de_costa_rica("Autoridad de Costa Rica"));
    }

    /// Confía en la autoridad de verdad: solo en un equipo que se descarta.
    #[test]
    #[ignore = "necesita los certificados de Costa Rica instalados"]
    fn con_los_certificados_instalados() {
        assert_eq!(politica_de_costa_rica(false), Estado::Valida);
        let motor = Motor::cargar(&raiz().join("terceros/pdfium/win-x64/bin/pdfium.dll")).unwrap();
        // Ya no falta nada: lo que siga sin reconocerse no se arregla instalando.
        for n in ["falta-costa-rica", "imita-costa-rica"] {
            let d = motor.abrir(&raiz().join(format!("muestras/firmas/{n}.pdf")), None).unwrap();
            let (firmas, archivo) = d.firmas();
            super::revisar(&firmas, archivo, "", |d, _, _| {
                assert_eq!(d.estado, Estado::SinConfianza, "{n}")
            });
        }
    }

    /// Dice qué piensa este Windows de un documento cualquiera, sin abrir ventanas. No imprime
    /// nombres. `PIDI_PDF=C:\ruta.pdf PIDI_DLL=C:\pdfium.dll pruebas.exe mirar --ignored --nocapture`
    #[test]
    #[ignore = "es para mirar un documento, no una prueba"]
    fn mirar() {
        let ver = |v| PathBuf::from(std::env::var_os(v).unwrap());
        let motor = Motor::cargar(&ver("PIDI_DLL")).unwrap();
        let (firmas, archivo) = motor.abrir(&ver("PIDI_PDF"), None).unwrap().firmas();
        println!("firmas: {}", firmas.len());
        super::revisar(&firmas, archivo, "", |d, falta, f| {
            println!("{:?} {:?} consultando={falta} firmantes={}", d.estado, d.vigencia, f.len());
        });
    }
}
