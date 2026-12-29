//! El menú del clic derecho y la barra de menú.

use crate::app::ver;
use crate::textos::{self, sin_atajo};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{MainThreadMarker, MainThreadOnly, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::lector::Paso;
use pidi_nucleo::vista::Presentacion;

/// En el mismo orden que sus nombres en `textos`. Su lugar es la etiqueta de cada renglón.
pub const PRESENTACIONES: [Presentacion; 4] = [
    Presentacion { continua: false, doble: false },
    Presentacion { continua: true, doble: false },
    Presentacion { continua: false, doble: true },
    Presentacion { continua: true, doble: true },
];

/// Los pasos que se piden desde un botón o un menú. Su lugar es la etiqueta.
pub const PASOS: [Paso; 9] = [
    Paso::Anterior,
    Paso::Siguiente,
    Paso::Primera,
    Paso::Ultima,
    Paso::Acercar,
    Paso::Alejar,
    Paso::TamanoReal,
    Paso::Ancho,
    Paso::Pagina,
];

pub fn etiqueta(p: Paso) -> isize {
    PASOS.iter().position(|q| *q == p).map_or(-1, |i| i as isize)
}

const NADA: NSEventModifierFlags = NSEventModifierFlags::empty();
const CMD: NSEventModifierFlags = NSEventModifierFlags::Command;

/// Sin destinatario fijo: macOS se lo ofrece a quien tenga el teclado y, al final, al delegado.
fn renglon(
    m: &NSMenu,
    texto: &str,
    accion: Sel,
    tecla: &str,
    con: NSEventModifierFlags,
) -> Retained<NSMenuItem> {
    let (texto, tecla) = (NSString::from_str(texto), NSString::from_str(tecla));
    let r = unsafe { m.addItemWithTitle_action_keyEquivalent(&texto, Some(accion), &tecla) };
    r.setKeyEquivalentModifierMask(con);
    r
}

fn nuevo(hilo: MainThreadMarker, titulo: &str) -> Retained<NSMenu> {
    NSMenu::initWithTitle(NSMenu::alloc(hilo), &NSString::from_str(titulo))
}

fn colgar(m: &NSMenu, hijo: &NSMenu) {
    let r = NSMenuItem::new(m.mtm());
    r.setTitle(&hijo.title());
    m.addItem(&r);
    m.setSubmenu_forItem(Some(hijo), &r);
}

fn separar(m: &NSMenu) {
    m.addItem(&NSMenuItem::separatorItem(m.mtm()));
}

fn version() -> String {
    format!("Pidi {} · {}", env!("CARGO_PKG_VERSION"), textos::ver_si_hay_nueva())
}

fn paso(m: &NSMenu, texto: &str, p: Paso, tecla: &str, con: NSEventModifierFlags) {
    renglon(m, texto, sel!(pidiPaso:), tecla, con).setTag(etiqueta(p));
}

/// Cómo se ven las hojas. Las marcas las pone el delegado al mostrarlo.
fn presentaciones(m: &NSMenu) {
    for (i, texto) in textos::presentaciones().into_iter().enumerate() {
        renglon(m, texto, sel!(pidiPresentar:), "", NADA).setTag(i as isize);
    }
    separar(m);
    renglon(m, textos::menu_suave(), sel!(pidiSuave:), "", NADA);
}

pub fn del_clic(hilo: MainThreadMarker) -> Retained<NSMenu> {
    let m = nuevo(hilo, "Pidi");
    let letra = |l: u8| (l as char).to_lowercase().to_string();
    let letras = textos::letras();
    renglon(&m, sin_atajo(textos::menu_abrir()), sel!(pidiAbrir:), "o", CMD);
    renglon(&m, sin_atajo(textos::menu_imprimir()), sel!(pidiImprimir:), "p", NADA);
    let buscar = letra(letras.buscar);
    renglon(&m, sin_atajo(textos::menu_buscar()), sel!(pidiBuscar:), &buscar, NADA);
    if ver(|l| l.estado().indice.is_some()) == Some(true) {
        let marcadores = letra(letras.marcadores);
        let texto = sin_atajo(textos::menu_marcadores());
        renglon(&m, texto, sel!(pidiMarcadores:), &marcadores, NADA);
    }
    separar(&m);
    renglon(&m, sin_atajo(textos::menu_copiar()), sel!(copy:), "c", CMD);
    renglon(&m, sin_atajo(textos::menu_todo()), sel!(selectAll:), "a", CMD);
    separar(&m);
    presentaciones(&m);
    separar(&m);
    renglon(&m, sin_atajo(textos::menu_cerrar()), sel!(performClose:), "w", CMD);
    separar(&m);
    renglon(&m, &version(), sel!(pidiVersion:), "", NADA);
    m
}

/// La barra de arriba. Sin ella no funcionan ⌘Q, ⌘C ni ⌘V.
pub fn poner_barra(app: &NSApplication) {
    let hilo = app.mtm();
    let (mayus, opcion) = (CMD | NSEventModifierFlags::Shift, CMD | NSEventModifierFlags::Option);
    let b = textos::botones();
    let barra = nuevo(hilo, "");

    let m = nuevo(hilo, "Pidi");
    renglon(&m, &version(), sel!(pidiVersion:), "", NADA);
    separar(&m);
    renglon(&m, textos::ocultar(), sel!(hide:), "h", CMD);
    renglon(&m, textos::ocultar_los_demas(), sel!(hideOtherApplications:), "h", opcion);
    separar(&m);
    renglon(&m, textos::salir(), sel!(terminate:), "q", CMD);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::archivo());
    renglon(&m, sin_atajo(textos::menu_abrir()), sel!(pidiAbrir:), "o", CMD);
    renglon(&m, sin_atajo(textos::menu_cerrar()), sel!(performClose:), "w", CMD);
    separar(&m);
    renglon(&m, sin_atajo(textos::menu_imprimir()), sel!(pidiImprimir:), "p", CMD);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::edicion());
    renglon(&m, textos::cortar(), sel!(cut:), "x", CMD);
    renglon(&m, sin_atajo(textos::menu_copiar()), sel!(copy:), "c", CMD);
    renglon(&m, textos::pegar(), sel!(paste:), "v", CMD);
    renglon(&m, sin_atajo(textos::menu_todo()), sel!(selectAll:), "a", CMD);
    separar(&m);
    renglon(&m, sin_atajo(textos::menu_buscar()), sel!(pidiBuscar:), "f", CMD);
    let otro = |texto, tag, con| {
        renglon(&m, texto, sel!(pidiHallazgo:), "g", con).setTag(tag);
    };
    otro(textos::siguiente_resultado(), 1, CMD);
    otro(textos::resultado_anterior(), 0, mayus);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::ver());
    // ⌘M es minimizar en todos los programas: los marcadores llevan además la tecla Opción.
    let letra = (textos::letras().marcadores as char).to_lowercase().to_string();
    renglon(&m, sin_atajo(textos::menu_marcadores()), sel!(pidiMarcadores:), &letra, opcion);
    separar(&m);
    presentaciones(&m);
    separar(&m);
    paso(&m, b.acercar, Paso::Acercar, "+", CMD);
    paso(&m, b.alejar, Paso::Alejar, "-", CMD);
    paso(&m, textos::tamano_real(), Paso::TamanoReal, "0", CMD);
    paso(&m, b.ancho.0, Paso::Ancho, "8", CMD);
    paso(&m, b.pagina.0, Paso::Pagina, "9", CMD);
    separar(&m);
    let completa = CMD | NSEventModifierFlags::Control;
    renglon(&m, textos::pantalla_completa(), sel!(toggleFullScreen:), "f", completa);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::ir());
    paso(&m, b.siguiente, Paso::Siguiente, "", NADA);
    paso(&m, b.anterior, Paso::Anterior, "", NADA);
    paso(&m, textos::primera(), Paso::Primera, "", NADA);
    paso(&m, textos::ultima(), Paso::Ultima, "", NADA);
    separar(&m);
    renglon(&m, textos::ir_a(), sel!(pidiIrAPagina:), "g", opcion);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::ventana());
    renglon(&m, textos::minimizar(), sel!(performMiniaturize:), "m", CMD);
    colgar(&barra, &m);
    app.setWindowsMenu(Some(&m));

    app.setMainMenu(Some(&barra));
}
