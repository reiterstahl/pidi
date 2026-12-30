//! Las funciones que `Firma.kt` declara. Los documentos llegan y salen por descriptores: Kotlin nunca los
//! tiene en la memoria. Casi todas tardan, así que no van en el hilo de la pantalla.

use crate::respuesta::{Firmante, Respuesta, firmado_por};
use crate::sesion::Sesion;
use esign_motor::persona::Persona;
use jni::errors::{Error, LogErrorAndDefault};
use jni::objects::{JClass, JFloatArray, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, EnvUnowned};
use pidi_firma::disenos;
use pidi_firma::firma::Fallo;
use pidi_firma::telefono::{self, TIPOS};
use pidi_nucleo::complemento::Sitio;
use pidi_nucleo::firmas::{Estado, Vigencia};
use std::fs::File;
use std::io::Write;
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;
use std::os::unix::fs::FileExt;

/// Comprobar una firma lleva varias copias en la memoria.
const LARGO_MAXIMO: u64 = 80 * 1024 * 1024;

fn dentro<'a, T: Default>(
    mut env: EnvUnowned<'a>,
    f: impl FnOnce(&mut Env<'a>) -> Result<T, Error>,
) -> T {
    env.with_env(f).resolve::<LogErrorAndDefault>()
}

fn contestar<'a>(
    env: EnvUnowned<'a>,
    f: impl FnOnce(&mut Env<'a>) -> Result<String, Error>,
) -> JString<'a> {
    dentro(env, |env| {
        let t = f(env)?;
        env.new_string(t)
    })
}

/// El archivo es de Kotlin: se usa y no se cierra. `None` si no hay ninguno.
fn prestado(archivo: jint) -> Option<ManuallyDrop<File>> {
    // SAFETY: Kotlin lo tiene abierto mientras dura la llamada.
    (archivo >= 0).then(|| ManuallyDrop::new(unsafe { File::from_raw_fd(archivo) }))
}

/// Sin mover la posición, que comparte con el lector.
fn leer(archivo: jint) -> Result<Vec<u8>, Fallo> {
    let f = prestado(archivo).ok_or(Fallo::NoSeLee)?;
    let largo = f.metadata().map_err(|_| Fallo::NoSeLee)?.len();
    if largo > LARGO_MAXIMO {
        return Err(Fallo::Otro("GRANDE".into()));
    }
    let mut v = vec![0; largo as usize];
    f.read_exact_at(&mut v, 0).map_err(|_| Fallo::NoSeLee)?;
    Ok(v)
}

fn escribir(archivo: jint, que: &[u8]) -> Result<(), Fallo> {
    let mut f = prestado(archivo).ok_or(Fallo::NoSeGuarda)?;
    f.write_all(que).and_then(|()| f.sync_all()).map_err(|_| Fallo::NoSeGuarda)
}

/// Un renglón por dato: ninguno puede traer otro adentro, ni desordenar el texto de la pantalla. Lo que dice
/// un certificado lo escribió quien lo pidió.
fn llano(t: &str) -> String {
    let raro = |c: &char| matches!(c, '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}');
    let limpio = t.chars().filter(|c| !raro(c)).map(|c| if c.is_control() { ' ' } else { c });
    limpio.take(200).collect()
}

/// Con qué palabra conoce Kotlin cada resultado.
fn resultado(r: &Respuesta) -> &'static str {
    match (r.estado, r.vigencia) {
        (Estado::Valida, Vigencia::SinConfirmar) => "sinconfirmar",
        (Estado::Valida, Vigencia::Confirmada) => "confirmada",
        (Estado::Valida, Vigencia::AlFirmar) => "alfirmar",
        (Estado::Agregados, _) => "agregada",
        (Estado::Vencida, _) => "vencida",
        // Lo segundo lo usa Windows: acá las autoridades de Costa Rica van adentro.
        (Estado::SinConfianza | Estado::FaltaAutoridad, _) => "desconocida",
        (Estado::NoComprobable, _) => "novale",
        (Estado::Revocada, _) => "anulada",
        (Estado::Alterada, _) => "alterada",
    }
}

/// «mal», cuál y el detalle. Los textos los pone Kotlin.
fn mal(f: Fallo) -> String {
    let (cual, detalle) = match f {
        Fallo::NoSeLee => ("lee", String::new()),
        Fallo::ConClave | Fallo::Protegido => ("clave", String::new()),
        Fallo::NoPermite | Fallo::NoAdmite => ("permite", String::new()),
        Fallo::YaFirmado => ("firmado", String::new()),
        Fallo::PdfRaro(d) => ("raro", d),
        Fallo::OtraPersona => ("persona", String::new()),
        Fallo::OtroNombre(n) => ("nombre", n),
        Fallo::CopiaCambiada(d) => ("cambiada", d),
        Fallo::CertificadoAnulado => ("anulado", String::new()),
        Fallo::NoVale(d) if d.contains("no coincide con lo que se firmó") => {
            ("alterada", String::new())
        }
        Fallo::NoVale(d) => ("novale", d),
        Fallo::SinFirma => ("sinfirma", String::new()),
        Fallo::NoSeGuarda => ("guarda", String::new()),
        Fallo::Otro(d) if d == "GRANDE" => ("grande", String::new()),
        Fallo::Otro(d) => ("otro", d),
        f => ("otro", format!("{f:?}")),
    };
    format!("mal\n{cual}\n{}", llano(&detalle))
}

fn hecho(r: Result<(), Fallo>) -> String {
    r.map_or_else(mal, |()| "bien".into())
}

fn tipo(cual: jint) -> &'static str {
    usize::try_from(cual).ok().and_then(|n| TIPOS.get(n)).copied().unwrap_or(telefono::CEDULA)
}

fn persona(nombre: &str, cual: jint, numero: &str) -> Result<Persona, Fallo> {
    telefono::persona(nombre, tipo(cual), numero).ok_or(Fallo::OtraPersona)
}

/// `sesion` es la dirección de una `Sesion`. Sale de `abrir`, no cambia nunca y se devuelve una vez con
/// `cerrar`, cuando ya nadie la usa.
fn con<T>(sesion: jlong, f: impl FnOnce(&Sesion) -> Result<T, Fallo>) -> Result<T, Fallo> {
    // SAFETY: lo de arriba.
    f(unsafe { (sesion as *const Sesion).as_ref() }.ok_or(Fallo::NoSeLee)?)
}

/// «bien» y la sesión, o por qué no se puede firmar.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_abrir<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    archivo: jint,
) -> JString<'a> {
    contestar(env, |_| {
        Ok(match leer(archivo).and_then(Sesion::nueva) {
            Ok(s) => format!("bien\n{}", Box::into_raw(Box::new(s)) as jlong),
            Err(f) => mal(f),
        })
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_cerrar(_: EnvUnowned, _: JClass, sesion: jlong) {
    if sesion != 0 {
        // SAFETY: salió de `abrir` y ya nadie la usa.
        drop(unsafe { Box::from_raw(sesion as *mut Sesion) });
    }
}

/// Ancho y alto de cada página, en puntos.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_medidas<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    sesion: jlong,
) -> JFloatArray<'a> {
    dentro(env, |env| {
        let todas =
            |s: &Sesion| Ok(s.medidas.iter().flat_map(|m| [m.0 as f32, m.1 as f32]).collect());
        let m: Vec<f32> = con(sesion, todas).unwrap_or_default();
        let a = env.new_float_array(m.len())?;
        a.set_region(env, 0, &m)?;
        Ok(a)
    })
}

/// Deja en `salida` un PDF con solo la seña.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_sena<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    sesion: jlong,
    nombre: JString,
    cual: jint,
    numero: JString,
    diseno: jint,
    salida: jint,
) -> JString<'a> {
    contestar(env, |env| {
        let (nombre, numero) = (nombre.try_to_string(env)?, numero.try_to_string(env)?);
        let hacer = |s: &Sesion| {
            escribir(salida, &s.sena(&persona(&nombre, cual, &numero)?, diseno as usize)?)
        };
        Ok(hecho(con(sesion, hacer)))
    })
}

/// Deja en `salida` la copia para GAUDI, con la seña en ese lugar.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_preparar<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    sesion: jlong,
    nombre: JString,
    cual: jint,
    numero: JString,
    diseno: jint,
    pagina: jint,
    x: jfloat,
    y: jfloat,
    escala: jfloat,
    salida: jint,
) -> JString<'a> {
    contestar(env, |env| {
        let (nombre, numero) = (nombre.try_to_string(env)?, numero.try_to_string(env)?);
        let sitio = Sitio { pagina: pagina as usize, x, y, escala };
        let hacer = |s: &Sesion| {
            escribir(
                salida,
                &s.preparar(&persona(&nombre, cual, &numero)?, diseno as usize, sitio)?,
            )
        };
        Ok(hecho(con(sesion, hacer)))
    })
}

/// Si lo que llegó es la copia que se le dio a GAUDI: «ajena», «pendiente», «bien», o qué tiene de malo.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_revisar<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    preparado: jint,
    llego: jint,
    nombre: JString,
    cual: jint,
    numero: JString,
) -> JString<'a> {
    contestar(env, |env| {
        let (nombre, numero) = (nombre.try_to_string(env)?, numero.try_to_string(env)?);
        let revisar = || {
            let (preparado, llego) = (leer(preparado)?, leer(llego)?);
            if !llego.starts_with(&preparado) {
                return Ok("ajena");
            }
            let firmo = telefono::comprobar(&preparado, &llego, &persona(&nombre, cual, &numero)?)?;
            Ok(if firmo.is_some() { "bien" } else { "pendiente" })
        };
        Ok(revisar().map_or_else(mal, String::from))
    })
}

/// Qué se sabe de las firmas de un documento: «bien», el resultado, si se puede saber más en línea y un renglón por persona, con el nombre, su
/// identificación, la hora en segundos si alguien la certifica y quién emitió su certificado.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_comprobar<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    archivo: jint,
    en_linea: jboolean,
) -> JString<'a> {
    let uno = |f: Firmante| {
        let p = f.persona;
        let hora = f.hora.map(|h| h.to_string()).unwrap_or_default();
        let datos = [p.nombre, p.tipo, p.identificacion, hora, f.emisor];
        format!("\n{}", datos.map(|d| llano(&d)).join("\t"))
    };
    contestar(env, |_| {
        let abierto = prestado(archivo).ok_or(Fallo::NoSeLee);
        Ok(match abierto.and_then(|a| firmado_por(&leer(archivo)?, &a, en_linea)) {
            Ok(r) => {
                let falta = if r.falta { "falta" } else { "" };
                let principio = format!("bien\n{}\n{falta}", resultado(&r));
                std::iter::once(principio).chain(r.firmantes.into_iter().map(uno)).collect()
            }
            Err(f) => mal(f),
        })
    })
}

/// Un número a medio escribir, con su forma, y después de un espacio dónde queda el cursor.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_forma<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    cual: jint,
    texto: JString,
    cursor: jint,
) -> JString<'a> {
    contestar(env, |env| {
        let t = texto.try_to_string(env)?;
        let va = telefono::cursor(tipo(cual), &t, cursor.max(0) as usize);
        Ok(format!("{} {va}", telefono::con_forma(tipo(cual), &t)))
    })
}

/// El nombre y el número, ordenados. Vacío si falta algo o el número no puede ser.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_persona<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    nombre: JString,
    cual: jint,
    numero: JString,
) -> JString<'a> {
    contestar(env, |env| {
        let (nombre, numero) = (nombre.try_to_string(env)?, numero.try_to_string(env)?);
        let p = persona(&nombre, cual, &numero);
        Ok(p.map(|p| format!("{}\n{}", p.nombre, p.identificacion)).unwrap_or_default())
    })
}

/// Los diseños, un renglón cada uno: con qué se lo recuerda y cómo se llama.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Firma_disenos<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    ingles: bool,
) -> JString<'a> {
    contestar(env, |_| {
        pidi_nucleo::textos::elegir_idioma(ingles);
        let nombres = disenos::nombres();
        let uno = |n: usize| format!("{}\t{}", disenos::clave(n), nombres[n]);
        Ok((0..disenos::CUANTOS).map(uno).collect::<Vec<_>>().join("\n"))
    })
}
