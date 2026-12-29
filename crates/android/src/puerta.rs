//! Las funciones que `Nucleo.kt` declara. Salvo `copiarLamina`, corren en el hilo de la pantalla.
//!
//! `mesa` es la dirección de una `Mesa`, o cero. La pantalla la pide con `crear`, la usa desde un solo
//! hilo y la devuelve una vez con `soltar`: es lo que hace falta para que lo de abajo sea seguro.

use crate::mapa::{copiar, copiar_mapa};
use crate::mesa::Mesa;
use jni::errors::{Error, LogErrorAndDefault};
use jni::objects::{JClass, JIntArray, JObject, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use jni::{Env, EnvUnowned};
use pidi_nucleo::Mapa;
use pidi_nucleo::lector::{Paso, Unidad};
use pidi_nucleo::marca::{self, Pose};
use pidi_nucleo::textos;
use std::fs::File;
use std::os::fd::{FromRawFd, IntoRawFd};
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

/// Nada de lo que falle adentro puede cruzar a Java: se anota, y se contesta lo vacío.
fn dentro<'a, T: Default>(
    mut env: EnvUnowned<'a>,
    f: impl FnOnce(&mut Env<'a>) -> Result<T, Error>,
) -> T {
    env.with_env(f).resolve::<LogErrorAndDefault>()
}

fn con<T: Default>(mesa: jlong, f: impl FnOnce(&mut Mesa) -> T) -> T {
    // SAFETY: lo que se explica arriba.
    let mesa = unsafe { (mesa as *mut Mesa).as_mut() };
    let f = |m| std::panic::catch_unwind(AssertUnwindSafe(|| f(m))).ok();
    mesa.and_then(f).unwrap_or_default()
}

macro_rules! funciones {
    ($($nombre:ident($($a:ident: $t:ty),*) $(-> $r:ty)? = |$m:ident| $que:expr;)*) => {
        $(#[unsafe(no_mangle)]
        extern "system" fn $nombre(_: EnvUnowned, _: JClass, mesa: jlong $(, $a: $t)*) $(-> $r)? {
            con(mesa, |$m| $que)
        })*
    };
}

funciones! {
    Java_com_centeran_pidi_Nucleo_medir(ancho: jint, alto: jint, ppp: jint) = |m| m.medir(ancho, alto, ppp);
    Java_com_centeran_pidi_Nucleo_recibir() = |m| m.recibir();
    Java_com_centeran_pidi_Nucleo_cambios() -> jint = |m| m.cambios();
    Java_com_centeran_pidi_Nucleo_esperaCumplida() = |m| m.lector.espera_cumplida();
    Java_com_centeran_pidi_Nucleo_bienvenida() = |m| m.lector.dar_bienvenida();

    Java_com_centeran_pidi_Nucleo_mover(dx: jint, dy: jint) -> jboolean = |m| m.lector.mover(dx, dy);
    Java_com_centeran_pidi_Nucleo_acercar(k: jfloat, x: jfloat, y: jfloat) = |m| m.acercar(k, x, y);
    Java_com_centeran_pidi_Nucleo_aLoAncho(y: jfloat) -> jfloat = |m| m.a_lo_ancho(y);
    Java_com_centeran_pidi_Nucleo_frenar() = |m| m.lector.frenar();
    Java_com_centeran_pidi_Nucleo_avanzar() -> jboolean = |m| {
        m.lector.avanzar();
        m.lector.en_movimiento()
    };
    Java_com_centeran_pidi_Nucleo_saltar(pagina: jint) = |m| m.lector.saltar(pagina.max(1) as usize);
    Java_com_centeran_pidi_Nucleo_pantalla(abajo: jboolean) = |m| {
        m.lector.hacer(if abajo { Paso::PantallaAbajo } else { Paso::PantallaArriba })
    };
    Java_com_centeran_pidi_Nucleo_irAlMarcador(cual: jint) = |m| {
        if let Some(meta) = m.indice.get(cual as usize).and_then(|x| x.meta) {
            m.lector.ir_al_marcador(meta);
        }
    };

    Java_com_centeran_pidi_Nucleo_elegirPalabra(x: jint, y: jint) -> jboolean = |m| {
        m.lector.sobre_texto(x, y) && m.lector.empezar_seleccion(x, y, Unidad::Palabra, false)
    };
    Java_com_centeran_pidi_Nucleo_perseguir(x: jint, y: jint) -> jboolean = |m| m.lector.perseguir(x, y);
    Java_com_centeran_pidi_Nucleo_haySeleccion() -> jboolean = |m| m.lector.hay_seleccion();
    Java_com_centeran_pidi_Nucleo_soltarSeleccion() -> jboolean = |m| m.lector.soltar_seleccion();
    Java_com_centeran_pidi_Nucleo_elegirTodo() = |m| m.lector.seleccionar_todo();
    Java_com_centeran_pidi_Nucleo_copiar() -> jboolean = |m| m.lector.copiar();

    Java_com_centeran_pidi_Nucleo_dejarDeBuscar() = |m| m.lector.dejar_de_buscar();
    Java_com_centeran_pidi_Nucleo_otroHallazgo(adelante: jboolean) = |m| m.lector.otro_hallazgo(adelante);
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_crear(
    env: EnvUnowned,
    _: JClass,
    pdfium: JString,
    ingles: jboolean,
    ancho: jint,
    alto: jint,
    ppp: jint,
) -> jlong {
    dentro(env, |env| {
        textos::elegir_idioma(ingles);
        let mesa = Mesa::nueva(pdfium.try_to_string(env)?.into(), ancho, alto, ppp);
        Ok(mesa.map_or(0, |m| Box::into_raw(Box::new(m)) as jlong))
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_soltar(_: EnvUnowned, _: JClass, mesa: jlong) {
    if mesa != 0 {
        // SAFETY: salió de `crear`, y la pantalla ya no la usa.
        let mesa = unsafe { Box::from_raw(mesa as *mut Mesa) };
        // Hay que esperar a que PDFium suelte lo que esté haciendo: que no lo espere la pantalla.
        std::thread::spawn(move || drop(mesa));
    }
}

/// La punta del timbre, que desde acá es de la pantalla. Menos uno si ya se entregó.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_timbre(
    _: EnvUnowned,
    _: JClass,
    mesa: jlong,
) -> jint {
    con(mesa, |m| m.entregar_timbre().map(IntoRawFd::into_raw_fd)).unwrap_or(-1)
}

/// `archivo` es un descriptor que desde acá es nuestro.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_abrir(
    env: EnvUnowned,
    _: JClass,
    mesa: jlong,
    nombre: JString,
    archivo: jint,
) {
    if archivo < 0 {
        return;
    }
    // SAFETY: la pantalla lo soltó con `detachFd` para dárnoslo.
    let archivo = unsafe { File::from_raw_fd(archivo) };
    dentro(env, |env| {
        let nombre = nombre.try_to_string(env)?;
        con(mesa, |m| m.lector.abrir_archivo(nombre, archivo));
        Ok(())
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_entrar(
    env: EnvUnowned,
    _: JClass,
    mesa: jlong,
    clave: JString,
) {
    dentro(env, |env| {
        let clave = clave.try_to_string(env)?;
        con(mesa, |m| m.lector.entrar(clave));
        Ok(())
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_buscar(
    env: EnvUnowned,
    _: JClass,
    mesa: jlong,
    que: JString,
) {
    dentro(env, |env| {
        let que = que.try_to_string(env)?;
        con(mesa, |m| m.lector.buscar(que));
        Ok(())
    })
}

/// Cero, la cuenta de la búsqueda; uno, el aviso; dos, el índice; tres y cuatro, lo copiado, como
/// texto y con formato; cinco, con qué empezar a buscar.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_texto<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    mesa: jlong,
    cual: jint,
) -> JString<'a> {
    let t = con(mesa, |m| match cual {
        0 => m.lector.cuenta(),
        1 => m.aviso(),
        2 => m.indice(),
        3 => m.copia.as_ref().map(|c| c.texto.replace("\r\n", "\n")).unwrap_or_default(),
        4 => m.copia.take().map(|c| c.html).unwrap_or_default(),
        _ => m.lector.para_buscar(),
    });
    dentro(env, |env| env.new_string(t))
}

/// Un toque. Nulo si ahí no hay un enlace, y vacío si ya se lo siguió.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_tocar<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    mesa: jlong,
    x: jint,
    y: jint,
) -> JString<'a> {
    let a_donde = con(mesa, |m| m.tocar(x, y));
    dentro(env, |env| a_donde.map_or(Ok(JString::default()), |d| env.new_string(d)))
}

fn enteros<'a>(env: EnvUnowned<'a>, v: Vec<i32>) -> JIntArray<'a> {
    dentro(env, |env| {
        let a = env.new_int_array(v.len())?;
        a.set_region(env, 0, &v)?;
        Ok(a)
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_pintar<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    mesa: jlong,
) -> JIntArray<'a> {
    enteros(env, con(mesa, |m| m.pintar()))
}

/// Página, páginas, si trae índice y si está firmado.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_estado<'a>(
    env: EnvUnowned<'a>,
    _: JClass,
    mesa: jlong,
) -> JIntArray<'a> {
    let e = con(mesa, |m| m.lector.estado());
    let si = |b: bool| b as i32;
    enteros(env, vec![e.pagina as i32, e.paginas as i32, si(e.indice.is_some()), si(e.firmado)])
}

/// Un resalte de los que dijo `pintar`. Son chicos: se copian en el momento.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_copiarResalte(
    env: EnvUnowned,
    _: JClass,
    mesa: jlong,
    cual: jint,
    destino: JObject,
) -> jboolean {
    dentro(env, |env| {
        Ok(con(mesa, |m| m.resalte(cual as usize).is_some_and(|r| copiar_mapa(env, &destino, r))))
    })
}

/// La lámina de una página, para copiarla desde otro hilo. Hay que pedirla después de `pintar`, y
/// entregarla una vez a `copiarLamina`. Cero si no hay.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_tomarLamina(
    _: EnvUnowned,
    _: JClass,
    mesa: jlong,
    pagina: jint,
) -> jlong {
    con(mesa, |m| m.lamina(pagina as usize).map(|l| Arc::into_raw(l) as jlong)).unwrap_or(0)
}

/// La única que se puede llamar desde cualquier hilo.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_copiarLamina(
    env: EnvUnowned,
    _: JClass,
    lamina: jlong,
    destino: JObject,
) -> jboolean {
    if lamina == 0 {
        return false;
    }
    // SAFETY: salió de `tomarLamina`, y se entrega una sola vez.
    let lamina = unsafe { Arc::from_raw(lamina as *const Mapa) };
    dentro(env, |env| Ok(copiar_mapa(env, &destino, &lamina)))
}

/// El logo de la bienvenida en ese instante. Devuelve si todavía se mueve.
#[unsafe(no_mangle)]
extern "system" fn Java_com_centeran_pidi_Nucleo_logo(
    env: EnvUnowned,
    _: JClass,
    destino: JObject,
    escala: jfloat,
    segundos: jfloat,
    oscuro: jboolean,
    fondo: jint,
) -> jboolean {
    dentro(env, |env| {
        let (escala, pose) = (escala as f64, marca::pose(segundos as f64));
        let [_, r, g, b] = fondo.to_be_bytes();
        let (ancho, alto) = marca::medidas(escala);
        let pixeles = marca::dibujar(&pose.unwrap_or(Pose::QUIETA), escala, oscuro, [r, g, b]);
        Ok(copiar(env, &destino, ancho, alto, &pixeles) && pose.is_some())
    })
}
