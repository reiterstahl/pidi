//! El menú del clic derecho y la barra de menú.

use crate::app::{self, Id, ver};
use crate::delegado::Delegado;
use crate::textos::{self, sin_atajo};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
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

/// Sin destinatario fijo: macOS se lo ofrece a quien tenga el teclado, a la ventana y, al final, a la
/// aplicación.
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

fn paso(m: &NSMenu, texto: &str, p: Paso, tecla: &str, con: NSEventModifierFlags) {
    renglon(m, texto, sel!(pidiPaso:), tecla, con).setTag(etiqueta(p));
}

/// Cómo se ven las hojas. Las marcas las pone la ventana al mostrarlo. Los números son los de Vista
/// Previa.
fn presentaciones(m: &NSMenu, con_teclas: bool) {
    const NUMEROS: [&str; 4] = ["2", "1", "", "3"];
    for (i, texto) in textos::presentaciones().into_iter().enumerate() {
        let tecla = if con_teclas { NUMEROS[i] } else { "" };
        renglon(m, texto, sel!(pidiPresentar:), tecla, CMD).setTag(i as isize);
    }
}

/// Corto y sin teclas, como se acostumbra en macOS: lo demás está en la barra de menús.
pub fn del_clic(id: Id, hilo: MainThreadMarker) -> Retained<NSMenu> {
    let m = nuevo(hilo, "Pidi");
    renglon(&m, sin_atajo(textos::menu_copiar()), sel!(copy:), "", NADA);
    renglon(&m, sin_atajo(textos::menu_todo()), sel!(selectAll:), "", NADA);
    separar(&m);
    presentaciones(&m, false);
    separar(&m);
    if ver(id, |l| l.estado().indice.is_some()) == Some(true) {
        renglon(&m, sin_atajo(textos::menu_marcadores()), sel!(pidiMarcadores:), "", NADA);
    }
    renglon(&m, sin_atajo(textos::menu_buscar()), sel!(pidiBuscar:), "", NADA);
    renglon(&m, sin_atajo(textos::menu_imprimir()), sel!(pidiImprimir:), "", NADA);
    // Para la ventana del clic, aunque la activa sea otra.
    app::partes(id, |p| {
        for r in m.itemArray().iter() {
            let del_texto = [Some(sel!(copy:)), Some(sel!(selectAll:))].contains(&r.action());
            let a: &AnyObject = if del_texto { &p.contenido } else { &p.mando };
            if r.action().is_some() {
                unsafe { r.setTarget(Some(a)) };
            }
        }
    });
    m
}

/// Los últimos documentos. La lista la lleva macOS, que también la muestra en el Dock.
pub fn llenar_recientes(m: &NSMenu) {
    m.removeAllItems();
    let quien = NSDocumentController::sharedDocumentController(m.mtm());
    let urls = quien.recentDocumentURLs();
    for u in urls.iter() {
        let nombre = u.lastPathComponent().map(|n| n.to_string()).unwrap_or_default();
        let r = renglon(m, &nombre, sel!(pidiReciente:), "", NADA);
        unsafe { r.setRepresentedObject(Some(&u)) };
        if let Some(ruta) = u.path() {
            r.setToolTip(Some(&ruta));
        }
    }
    if !urls.is_empty() {
        separar(m);
    }
    let r = renglon(m, textos::borrar_recientes(), sel!(clearRecentDocuments:), "", NADA);
    unsafe { r.setTarget(Some(&quien)) };
}

define_class!(
    /// Entrega el menú Servicios recién cuando alguien abre el de Pidi. Si macOS lo conoce desde el arranque, lo llena
    /// con la primera tecla, por si alguna es un atajo suyo, y Pidi se queda quieto hasta unos segundos.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<NSMenu>]
    struct ConServicios;

    unsafe impl NSObjectProtocol for ConServicios {}

    unsafe impl NSMenuDelegate for ConServicios {
        #[unsafe(method(menuWillOpen:))]
        fn se_abre(&self, _: &NSMenu) {
            let app = NSApplication::sharedApplication(self.mtm());
            if app.servicesMenu().is_none() {
                app.setServicesMenu(Some(self.ivars()));
            }
        }
    }
);

/// La barra de arriba. Sin ella no funcionan ⌘Q, ⌘C ni ⌘V.
pub fn poner_barra(delegado: &Delegado) {
    let hilo = delegado.mtm();
    let app = NSApplication::sharedApplication(hilo);
    let (mayus, opcion) = (CMD | NSEventModifierFlags::Shift, CMD | NSEventModifierFlags::Option);
    let b = textos::botones();
    let barra = nuevo(hilo, "");

    let m = nuevo(hilo, "Pidi");
    renglon(&m, textos::acerca(), sel!(orderFrontStandardAboutPanel:), "", NADA);
    renglon(&m, textos::ver_si_hay_nueva(), sel!(pidiVersion:), "", NADA);
    separar(&m);
    let servicios = nuevo(hilo, textos::servicios());
    colgar(&m, &servicios);
    let al_abrir = ConServicios::alloc(hilo).set_ivars(servicios);
    let al_abrir: Retained<ConServicios> = unsafe { msg_send![super(al_abrir), init] };
    m.setDelegate(Some(ProtocolObject::from_ref(&*al_abrir)));
    // El menú no lo retiene, y dura lo mismo que la app.
    std::mem::forget(al_abrir);
    separar(&m);
    renglon(&m, textos::ocultar(), sel!(hide:), "h", CMD);
    renglon(&m, textos::ocultar_los_demas(), sel!(hideOtherApplications:), "h", opcion);
    renglon(&m, textos::mostrar_todo(), sel!(unhideAllApplications:), "", NADA);
    separar(&m);
    renglon(&m, textos::salir(), sel!(terminate:), "q", CMD);
    colgar(&barra, &m);

    let m = nuevo(hilo, textos::archivo());
    renglon(&m, sin_atajo(textos::menu_abrir()), sel!(pidiAbrir:), "o", CMD);
    let recientes = nuevo(hilo, textos::recientes());
    recientes.setDelegate(Some(ProtocolObject::from_ref(delegado)));
    colgar(&m, &recientes);
    separar(&m);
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
    presentaciones(&m, true);
    renglon(&m, textos::menu_suave(), sel!(pidiSuave:), "", NADA);
    separar(&m);
    // ⌘M es minimizar en todos los programas. Estas teclas son las de Vista Previa.
    renglon(&m, sin_atajo(textos::menu_marcadores()), sel!(pidiMarcadores:), "3", opcion);
    separar(&m);
    paso(&m, textos::tamano_real(), Paso::TamanoReal, "0", CMD);
    paso(&m, b.pagina.0, Paso::Pagina, "9", CMD);
    paso(&m, b.ancho.0, Paso::Ancho, "", NADA);
    paso(&m, b.acercar, Paso::Acercar, "+", CMD);
    paso(&m, b.alejar, Paso::Alejar, "-", CMD);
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
    renglon(&m, "Zoom", sel!(performZoom:), "", NADA);
    separar(&m);
    renglon(&m, textos::todo_al_frente(), sel!(arrangeInFront:), "", NADA);
    colgar(&barra, &m);
    app.setWindowsMenu(Some(&m));

    let m = nuevo(hilo, textos::ayuda());
    renglon(&m, textos::la_web(), sel!(pidiWeb:), "", NADA);
    colgar(&barra, &m);
    app.setHelpMenu(Some(&m));

    app.setMainMenu(Some(&barra));
}
