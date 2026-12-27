//! Una tarjeta de mentira. Habla PKCS#11, como el controlador de una de verdad, pero la clave está en un
//! archivo. Solo sirve para probar: nada de esto se entrega.
//!
//! `PIDI_PRUEBA_TARJETA` es una carpeta con `firma.key`, `firma.crt` y `otra.crt`. Si hay un archivo
//! `sin-tarjeta`, el lector está vacío. `intentos` guarda cuántos PIN quedan: así dos programas ven lo
//! mismo, como con una tarjeta.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use cryptoki_sys::*;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use rsa::{RsaPrivateKey, pkcs1v15::SigningKey};
use sha2::Sha256;
use std::path::PathBuf;
use std::sync::Mutex;

const PIN: &[u8] = b"123456";
const INTENTOS: u8 = 3;
/// Los objetos de la tarjeta: la clave, su certificado y el de autenticación.
const CLAVE: CK_OBJECT_HANDLE = 1;
const FIRMA: CK_OBJECT_HANDLE = 2;
const OTRO: CK_OBJECT_HANDLE = 3;

struct Estado {
    abierta: bool,
    entro: bool,
    hallados: Vec<CK_OBJECT_HANDLE>,
}
static ESTADO: Mutex<Estado> =
    Mutex::new(Estado { abierta: false, entro: false, hallados: vec![] });

fn carpeta() -> PathBuf {
    std::env::var_os("PIDI_PRUEBA_TARJETA").unwrap_or_default().into()
}

fn hay_tarjeta() -> bool {
    carpeta().join("firma.crt").exists() && !carpeta().join("sin-tarjeta").exists()
}

fn intentos() -> u8 {
    let s = std::fs::read_to_string(carpeta().join("intentos")).unwrap_or_default();
    s.trim().parse().unwrap_or(INTENTOS)
}

unsafe extern "C" fn C_Initialize(_: CK_VOID_PTR) -> CK_RV {
    let mut e = ESTADO.lock().unwrap();
    if e.abierta {
        return CKR_CRYPTOKI_ALREADY_INITIALIZED;
    }
    e.abierta = true;
    CKR_OK
}

unsafe extern "C" fn C_Finalize(_: CK_VOID_PTR) -> CK_RV {
    *ESTADO.lock().unwrap() = Estado { abierta: false, entro: false, hallados: vec![] };
    CKR_OK
}

unsafe extern "C" fn C_GetSlotList(
    _: CK_BBOOL,
    lista: *mut CK_SLOT_ID,
    cuantos: *mut CK_ULONG,
) -> CK_RV {
    unsafe {
        let hay = hay_tarjeta() as CK_ULONG;
        if !lista.is_null() && hay == 1 {
            if cuantos.read_unaligned() == 0 {
                return CKR_BUFFER_TOO_SMALL;
            }
            lista.write_unaligned(0);
        }
        cuantos.write_unaligned(hay);
    }
    CKR_OK
}

unsafe extern "C" fn C_GetTokenInfo(_: CK_SLOT_ID, info: *mut CK_TOKEN_INFO) -> CK_RV {
    if !hay_tarjeta() {
        return CKR_TOKEN_NOT_PRESENT;
    }
    let quedan = intentos();
    let mut i: CK_TOKEN_INFO = unsafe { std::mem::zeroed() };
    (i.label, i.manufacturerID) = ([b' '; 32], [b' '; 32]);
    (i.model, i.serialNumber, i.utcTime) = ([b' '; 16], [b' '; 16], [b'0'; 16]);
    i.flags = CKF_TOKEN_INITIALIZED | CKF_LOGIN_REQUIRED | CKF_USER_PIN_INITIALIZED;
    i.flags |= match quedan {
        0 => CKF_USER_PIN_LOCKED,
        1 => CKF_USER_PIN_FINAL_TRY | CKF_USER_PIN_COUNT_LOW,
        INTENTOS => 0,
        _ => CKF_USER_PIN_COUNT_LOW,
    };
    unsafe { info.write_unaligned(i) };
    CKR_OK
}

unsafe extern "C" fn C_OpenSession(
    _: CK_SLOT_ID,
    _: CK_FLAGS,
    _: CK_VOID_PTR,
    _: CK_NOTIFY,
    sesion: *mut CK_SESSION_HANDLE,
) -> CK_RV {
    if !hay_tarjeta() {
        return CKR_TOKEN_NOT_PRESENT;
    }
    unsafe { sesion.write_unaligned(1) };
    CKR_OK
}

unsafe extern "C" fn C_CloseSession(_: CK_SESSION_HANDLE) -> CK_RV {
    CKR_OK
}

unsafe extern "C" fn C_Login(
    _: CK_SESSION_HANDLE,
    _: CK_USER_TYPE,
    pin: *mut CK_UTF8CHAR,
    largo: CK_ULONG,
) -> CK_RV {
    let quedan = intentos();
    if quedan == 0 {
        return CKR_PIN_LOCKED;
    }
    let bien = unsafe { std::slice::from_raw_parts(pin, largo as usize) } == PIN;
    let quedan = if bien { INTENTOS } else { quedan - 1 };
    _ = std::fs::write(carpeta().join("intentos"), quedan.to_string());
    ESTADO.lock().unwrap().entro = bien;
    if bien { CKR_OK } else { CKR_PIN_INCORRECT }
}

unsafe extern "C" fn C_Logout(_: CK_SESSION_HANDLE) -> CK_RV {
    ESTADO.lock().unwrap().entro = false;
    CKR_OK
}

fn dato(objeto: CK_OBJECT_HANDLE, cual: CK_ATTRIBUTE_TYPE) -> Option<Vec<u8>> {
    let clase = if objeto == CLAVE { CKO_PRIVATE_KEY } else { CKO_CERTIFICATE };
    match cual {
        CKA_CLASS => Some(clase.to_ne_bytes().to_vec()),
        CKA_ID => Some(vec![if objeto == OTRO { 2 } else { 1 }]),
        CKA_VALUE if objeto == FIRMA => std::fs::read(carpeta().join("firma.crt")).ok(),
        CKA_VALUE if objeto == OTRO => std::fs::read(carpeta().join("otra.crt")).ok(),
        _ => None,
    }
}

unsafe extern "C" fn C_FindObjectsInit(
    _: CK_SESSION_HANDLE,
    molde: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
) -> CK_RV {
    let mut e = ESTADO.lock().unwrap();
    let entro = e.entro;
    e.hallados = [CLAVE, FIRMA, OTRO]
        .into_iter()
        // La clave solo se ve después del PIN.
        .filter(|&o| o != CLAVE || entro)
        .filter(|&o| {
            (0..n as usize).all(|i| unsafe {
                let a = molde.add(i).read_unaligned();
                let largo = a.ulValueLen as usize;
                let pedido = std::slice::from_raw_parts(a.pValue.cast::<u8>(), largo);
                dato(o, a.type_).is_some_and(|d| d == pedido)
            })
        })
        .collect();
    CKR_OK
}

unsafe extern "C" fn C_FindObjects(
    _: CK_SESSION_HANDLE,
    lista: *mut CK_OBJECT_HANDLE,
    caben: CK_ULONG,
    cuantos: *mut CK_ULONG,
) -> CK_RV {
    let mut e = ESTADO.lock().unwrap();
    let n = e.hallados.len().min(caben as usize);
    for (i, o) in e.hallados.drain(..n).enumerate() {
        unsafe { lista.add(i).write_unaligned(o) };
    }
    unsafe { cuantos.write_unaligned(n as CK_ULONG) };
    CKR_OK
}

unsafe extern "C" fn C_FindObjectsFinal(_: CK_SESSION_HANDLE) -> CK_RV {
    CKR_OK
}

unsafe extern "C" fn C_GetAttributeValue(
    _: CK_SESSION_HANDLE,
    objeto: CK_OBJECT_HANDLE,
    molde: *mut CK_ATTRIBUTE,
    n: CK_ULONG,
) -> CK_RV {
    let mut r = CKR_OK;
    for i in 0..n as usize {
        unsafe {
            let mut a = molde.add(i).read_unaligned();
            match dato(objeto, a.type_) {
                Some(d) if a.pValue.is_null() => a.ulValueLen = d.len() as CK_ULONG,
                Some(d) if a.ulValueLen as usize >= d.len() => {
                    std::ptr::copy_nonoverlapping(d.as_ptr(), a.pValue.cast(), d.len());
                    a.ulValueLen = d.len() as CK_ULONG;
                }
                Some(_) => r = CKR_BUFFER_TOO_SMALL,
                None => {
                    a.ulValueLen = CK_ULONG::MAX; // CK_UNAVAILABLE_INFORMATION
                    r = CKR_ATTRIBUTE_TYPE_INVALID;
                }
            }
            molde.add(i).write_unaligned(a);
        }
    }
    r
}

unsafe extern "C" fn C_SignInit(
    _: CK_SESSION_HANDLE,
    como: *mut CK_MECHANISM,
    clave: CK_OBJECT_HANDLE,
) -> CK_RV {
    let como = unsafe { como.read_unaligned() }.mechanism;
    if !ESTADO.lock().unwrap().entro {
        CKR_USER_NOT_LOGGED_IN
    } else if como != CKM_SHA256_RSA_PKCS {
        CKR_MECHANISM_INVALID
    } else if clave != CLAVE {
        CKR_KEY_HANDLE_INVALID
    } else {
        CKR_OK
    }
}

unsafe extern "C" fn C_Sign(
    _: CK_SESSION_HANDLE,
    datos: *mut CK_BYTE,
    largo: CK_ULONG,
    firma: *mut CK_BYTE,
    cabe: *mut CK_ULONG,
) -> CK_RV {
    let clave = std::fs::read(carpeta().join("firma.key")).unwrap_or_default();
    let Ok(clave) = RsaPrivateKey::from_pkcs8_der(&clave) else { return CKR_DEVICE_ERROR };
    let datos = unsafe { std::slice::from_raw_parts(datos, largo as usize) };
    let f = SigningKey::<Sha256>::new(clave).sign(datos).to_vec();
    unsafe {
        let entra = cabe.read_unaligned() as usize >= f.len();
        cabe.write_unaligned(f.len() as CK_ULONG);
        if firma.is_null() {
            return CKR_OK;
        }
        if !entra {
            return CKR_BUFFER_TOO_SMALL;
        }
        // Una de verdad tarda: que se alcance a ver el aviso de no sacarla.
        std::thread::sleep(std::time::Duration::from_millis(600));
        std::ptr::copy_nonoverlapping(f.as_ptr(), firma, f.len());
    }
    CKR_OK
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn C_GetFunctionList(lista: *mut *mut CK_FUNCTION_LIST) -> CK_RV {
    // SAFETY: una función que falta es un puntero nulo, que acá es `None`.
    let mut l: Box<CK_FUNCTION_LIST> = Box::new(unsafe { std::mem::zeroed() });
    l.version = CK_VERSION { major: 2, minor: 40 };
    l.C_Initialize = Some(C_Initialize);
    l.C_Finalize = Some(C_Finalize);
    l.C_GetFunctionList = Some(C_GetFunctionList);
    l.C_GetSlotList = Some(C_GetSlotList);
    l.C_GetTokenInfo = Some(C_GetTokenInfo);
    l.C_OpenSession = Some(C_OpenSession);
    l.C_CloseSession = Some(C_CloseSession);
    l.C_Login = Some(C_Login);
    l.C_Logout = Some(C_Logout);
    l.C_FindObjectsInit = Some(C_FindObjectsInit);
    l.C_FindObjects = Some(C_FindObjects);
    l.C_FindObjectsFinal = Some(C_FindObjectsFinal);
    l.C_GetAttributeValue = Some(C_GetAttributeValue);
    l.C_SignInit = Some(C_SignInit);
    l.C_Sign = Some(C_Sign);
    // El programa la usa hasta que termina.
    unsafe { lista.write_unaligned(Box::leak(l)) };
    CKR_OK
}
