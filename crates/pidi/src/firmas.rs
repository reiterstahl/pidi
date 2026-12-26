//! Comprueba una firma con los servicios criptográficos de Windows: que lo firmado no cambió, y que
//! Windows confía en quien emitió el certificado.
//!
//! Todo sin conectarse: preguntar por un certificado le avisaría a un servidor ajeno que se abrió el
//! documento. A cambio, una revocación solo se conoce si Windows ya la tenía guardada.

use crate::dinamico::{Funcion, funcion};
use pidi_nucleo::firmas::{Comprobada, Dictamen, Estado, Firma, dictaminar};
use std::ffi::{CStr, c_void};
use std::fs::File;
use std::io;
use std::ptr::{null, null_mut};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Cryptography::*;
use windows::core::{BOOL, PCSTR, PSTR, PWSTR, Result, s, w};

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
    CertCloseStore: fn(HCERTSTORE, u32) -> BOOL;
    CertGetSubjectCertificateFromStore: fn(HCERTSTORE, u32, *const CERT_INFO) -> Certificado;
    CertFreeCertificateContext: fn(Certificado) -> BOOL;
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

/// Resume las firmas de un documento. Lee el archivo entero: va en su propio hilo.
pub fn revisar(firmas: &[Firma], archivo: io::Result<File>) -> Dictamen {
    revisar_con(firmas, archivo, HCERTCHAINENGINE::default())
}

fn revisar_con(
    firmas: &[Firma],
    archivo: io::Result<File>,
    autoridades: HCERTCHAINENGINE,
) -> Dictamen {
    let (Ok(archivo), Ok(cripto)) = (archivo, Cripto::cargar()) else {
        return Dictamen { estado: Estado::NoComprobable, quienes: vec![] };
    };
    dictaminar(firmas, &archivo, |f| unsafe { cripto.comprobar(f, &archivo, autoridades) })
}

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

impl Cripto {
    unsafe fn comprobar(
        &self,
        f: &Firma,
        archivo: &File,
        autoridades: HCERTCHAINENGINE,
    ) -> Comprobada {
        let mut quien = String::new();
        let estado = unsafe { self.estado(f, archivo, autoridades, &mut quien) };
        Comprobada { estado: estado.unwrap_or(Estado::NoComprobable), quien }
    }

    /// `None` si Pidi no sabe comprobarla.
    unsafe fn estado(
        &self,
        f: &Firma,
        archivo: &File,
        autoridades: HCERTCHAINENGINE,
        quien: &mut String,
    ) -> Option<Estado> {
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
            let cual = self.dato(m, CMSG_SIGNER_CERT_INFO_PARAM)?;
            let cert =
                (self.CertGetSubjectCertificateFromStore)(almacen, TIPO.0, cual.as_ptr().cast());
            if cert.is_null() {
                return None;
            }
            let _c = AlSalir(|| _ = (self.CertFreeCertificateContext)(cert));
            *quien = self.nombre(cert);

            let p = CMSG_CTRL_VERIFY_SIGNATURE_EX_PARA {
                cbSize: size_of::<CMSG_CTRL_VERIFY_SIGNATURE_EX_PARA>() as u32,
                dwSignerType: CMSG_VERIFY_SIGNER_CERT,
                pvSigner: cert.cast(),
                ..Default::default()
            };
            let p = (&raw const p).cast();
            if !(self.CryptMsgControl)(m, 0, CMSG_CTRL_VERIFY_SIGNATURE_EX, p).as_bool() {
                let error = GetLastError().to_hresult();
                let cambio = error == CRYPT_E_HASH_VALUE || error == NTE_BAD_SIGNATURE;
                return cambio.then_some(Estado::Alterada);
            }
            let firmante = self.dato(m, CMSG_SIGNER_INFO_PARAM)?;
            // SAFETY: `dato` alinea a 8 bytes, y Windows dejó ahí esta estructura.
            let firmante = &*firmante.as_ptr().cast::<CMSG_SIGNER_INFO>();
            // Lo que se firma no es el documento, sino una lista que incluye su resumen. Wine no los
            // compara, y no está documentado que Windows lo haga: lo hace Pidi.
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
                        if real.is_empty() || resto != real {
                            return Some(Estado::Alterada);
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
                return Some(Estado::SinConfianza);
            }
            let ahora = self.confianza(cert, almacen, autoridades, None, None);
            if ahora != Estado::Vencida {
                return Some(ahora);
            }
            // Venció, pero un sello de tiempo puede probar que se firmó antes.
            Some(match self.hora_sellada(firmante, almacen, autoridades) {
                Some(h) => self.confianza(cert, almacen, autoridades, Some(&h), None),
                None => Estado::Vencida,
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

    unsafe fn nombre(&self, cert: Certificado) -> String {
        const LARGO: usize = 60;
        let mut b = [0u16; 256];
        let tipo = CERT_NAME_SIMPLE_DISPLAY_TYPE;
        let n = unsafe {
            (self.CertGetNameStringW)(cert, tipo, 0, null(), PWSTR(b.as_mut_ptr()), b.len() as u32)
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
        autoridades: HCERTCHAINENGINE,
        hora: Option<&FILETIME>,
        uso: Option<PCSTR>,
    ) -> Estado {
        let mut uso = uso.map(|u| PSTR(u.0.cast_mut()));
        let mut p =
            CERT_CHAIN_PARA { cbSize: size_of::<CERT_CHAIN_PARA>() as u32, ..Default::default() };
        if let Some(u) = &mut uso {
            p.RequestedUsage.Usage = CTL_USAGE { cUsageIdentifier: 1, rgpszUsageIdentifier: u };
        }
        let opciones = CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL
            | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE
            | CERT_CHAIN_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT
            | CERT_CHAIN_REVOCATION_CHECK_CACHE_ONLY;
        let errores = unsafe {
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
                return Estado::SinConfianza;
            }
            let e = (*c).TrustStatus.dwErrorStatus;
            (self.CertFreeCertificateChain)(c);
            e & !(CERT_TRUST_REVOCATION_STATUS_UNKNOWN | CERT_TRUST_IS_OFFLINE_REVOCATION)
        };
        match errores {
            0 => Estado::Valida,
            e if e & CERT_TRUST_IS_REVOKED != 0 => Estado::Revocada,
            CERT_TRUST_IS_NOT_TIME_VALID => Estado::Vencida,
            _ => Estado::SinConfianza,
        }
    }

    /// La hora que certifica un tercero, si el sello es de esta firma y Windows confía en él.
    unsafe fn hora_sellada(
        &self,
        firmante: &CMSG_SIGNER_INFO,
        almacen: HCERTSTORE,
        autoridades: HCERTCHAINENGINE,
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
            let hora = (*(*contexto).pTimeStamp).ftTime;
            let uso = Some(s!("1.3.6.1.5.5.7.3.8")); // sellado de tiempo
            let vale = self.confianza(cert, suyo, autoridades, Some(&hora), uso) == Estado::Valida;
            vale.then_some(hora)
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use pidi_nucleo::Motor;
    use std::path::{Path, PathBuf};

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

    fn en_wine() -> bool {
        funcion(w!("ntdll.dll"), s!("wine_get_version")).is_ok()
    }

    #[test]
    fn cada_documento_recibe_lo_suyo() {
        let motor = Motor::cargar(&raiz().join("terceros/pdfium/win-x64/bin/pdfium.dll")).unwrap();
        let autoridades = autoridades();
        let revisar = |n: &str, a| {
            let d = motor.abrir(&raiz().join(format!("muestras/firmas/{n}.pdf"))).unwrap();
            assert!(d.firmado(), "{n}");
            let (firmas, archivo) = d.firmas();
            let r = revisar_con(&firmas, archivo, a);
            (r.estado, r.quienes.join(", "))
        };
        use Estado::*;
        // Wine no sabe comprobar sellos de tiempo.
        let con_sello = if en_wine() { Vencida } else { Valida };
        let mut fallas = vec![];
        for (nombre, estado, quienes) in [
            ("valida", Valida, "Ana Ejemplo"),
            ("dos-firmas", Valida, "Ana Ejemplo, Luis Muestra"),
            ("alterada", Alterada, "Ana Ejemplo"),
            ("falsificada", Alterada, "Ana Ejemplo"),
            ("agregada", Agregados, "Ana Ejemplo"),
            ("agregada-con-sello", Agregados, "Ana Ejemplo"),
            ("desconocida", SinConfianza, "Ana Ejemplo"),
            ("sitio-web", SinConfianza, "www.ejemplo.test"),
            ("vencida", Vencida, "Eva Vencida"),
            ("vencida-con-sello", con_sello, "Eva Vencida"),
            ("vencida-sello-tardio", Vencida, "Eva Vencida"),
        ] {
            let r = revisar(nombre, autoridades);
            println!("{nombre}: {r:?}");
            if r != (estado, quienes.to_string()) {
                fallas.push(nombre);
            }
        }
        assert!(fallas.is_empty(), "{fallas:?}");
        // La autoridad de prueba no vale fuera de las pruebas.
        if !en_wine() {
            assert_eq!(revisar("valida", HCERTCHAINENGINE::default()).0, SinConfianza);
        }
        let d = motor.abrir(&raiz().join("muestras/factura.pdf")).unwrap();
        assert!(!d.firmado());
    }
}
