//! Une al lector con las partes de la ventana.
//!
//! El lector se usa siempre con `con`, que al terminar lo suelta y recién después lleva los cambios a
//! la pantalla: AppKit puede volver a entrar acá mientras tanto.

use crate::barra::Barra;
use crate::cartel::Cartel;
use crate::contenido::Contenido;
use crate::hoja::Hoja;
use crate::indice::Arbol;
use crate::textos;
use crate::ventana::{self, Ventana};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::formato::Copiado;
use pidi_nucleo::lector::{Cambios, ESPERA, Lector};
use pidi_nucleo::texto::Destino;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Duration;

/// Lo que la ventana, antes de aparecer, espera de más a que se dibuje la primera hoja.
const PACIENCIA: Duration = Duration::from_millis(500);

/// Cada ventana tiene el suyo, y no se repite.
pub type Id = usize;

/// Una ventana con su documento.
struct Juego {
    lector: RefCell<Lector>,
    partes: Partes,
}

thread_local! {
    static JUEGOS: RefCell<BTreeMap<Id, Rc<Juego>>> = const { RefCell::new(BTreeMap::new()) };
}

pub struct Partes {
    pub ventana: Retained<NSWindow>,
    /// Lo que se pide desde los menús y la barra le llega a él.
    pub mando: Retained<Ventana>,
    pub contenido: Retained<Contenido>,
    pub hoja: Retained<Hoja>,
    pub barra: Retained<Barra>,
    pub arbol: Retained<Arbol>,
    pub cartel: Retained<Cartel>,
    pub visible: Cell<bool>,
    /// Ya se está contando lo que se espera a la primera hoja.
    pub apurada: Cell<bool>,
    /// Anda mientras algo se mueva.
    pub reloj: RefCell<Option<Retained<NSTimer>>>,
    /// El documento que muestra.
    pub ruta: RefCell<Option<PathBuf>>,
}

pub fn instalar(id: Id, lector: Lector, partes: Partes) {
    JUEGOS
        .with_borrow_mut(|j| j.insert(id, Rc::new(Juego { lector: RefCell::new(lector), partes })));
}

/// La ventana se cerró. Todavía puede estar en uso: se suelta cuando macOS termine con ella.
pub fn despedir(id: Id) {
    if let Some(r) = partes(id, |p| p.reloj.take()).flatten() {
        r.invalidate();
    }
    DispatchQueue::main().exec_async(move || {
        let juego = JUEGOS.with_borrow_mut(|j| j.remove(&id));
        drop(juego);
    });
}

fn juego(id: Id) -> Option<Rc<Juego>> {
    JUEGOS.with_borrow(|j| j.get(&id).cloned())
}

pub fn todas() -> Vec<Id> {
    JUEGOS.with_borrow(|j| j.keys().copied().collect())
}

pub fn partes<R>(id: Id, f: impl FnOnce(&Partes) -> R) -> Option<R> {
    juego(id).map(|j| f(&j.partes))
}

/// Le da el teclado a la página.
pub fn al_teclado(id: Id) {
    partes(id, |p| p.ventana.makeFirstResponder(Some(&p.hoja)));
}

/// Solo para mirar.
pub fn ver<R>(id: Id, f: impl FnOnce(&Lector) -> R) -> Option<R> {
    let j = juego(id)?;
    let l = j.lector.try_borrow().ok()?;
    Some(f(&l))
}

/// Hace algo con el lector y muestra lo que haya cambiado. `None` si se llegó acá desde adentro de él,
/// o si esa ventana ya no está.
pub fn con<R>(id: Id, f: impl FnOnce(&mut Lector) -> R) -> Option<R> {
    let j = juego(id)?;
    let (r, cambios, moviendo) = {
        let mut l = j.lector.try_borrow_mut().ok()?;
        let r = f(&mut l);
        (r, l.cambios(), l.en_movimiento())
    };
    reflejar(id, &j.partes, cambios, moviendo);
    Some(r)
}

fn reflejar(id: Id, p: &Partes, c: Cambios, moviendo: bool) {
    if c.estado {
        let estado = ver(id, Lector::estado).unwrap_or_default();
        p.barra.mostrar(&estado);
        let nombre = ver(id, |l| l.nombre().map(String::from)).flatten();
        p.ventana.setTitle(&NSString::from_str(nombre.as_deref().unwrap_or("Pidi")));
        p.contenido.acomodar();
    }
    let otro_indice = c.indice.is_some();
    if let Some(marcadores) = c.indice {
        p.arbol.poner(marcadores);
    }
    if c.aviso {
        p.cartel.mostrar(ver(id, |l| l.aviso().cloned()).flatten());
    }
    if c.cuenta {
        p.barra.contar(&ver(id, Lector::cuenta).unwrap_or_default());
    }
    if c.hojas {
        p.hoja.sincronizar();
    }
    if c.hojas || otro_indice {
        let leyendo = juego(id).and_then(|j| j.lector.try_borrow_mut().ok()?.leyendo());
        if let Some((pagina, y)) = leyendo {
            p.arbol.seguir(pagina, y);
        }
    }
    if c.espera {
        let cuando = DispatchTime::try_from(ESPERA).unwrap_or(DispatchTime::NOW);
        _ = DispatchQueue::main().after(cuando, move || _ = con(id, Lector::espera_cumplida));
    }
    if let Some(copia) = c.copia {
        match copia {
            Some(copiado) => copiar(&copiado),
            None => decir(id, textos::demasiado_para_copiar()),
        }
    }
    if moviendo {
        andar(id);
    }
    if !p.visible.get() {
        let aviso = ver(id, |l| l.aviso().is_some()) == Some(true);
        if aviso || ver(id, |l| l.hay_pagina() && l.lista()) == Some(true) {
            aparecer(id, p);
        } else if ver(id, Lector::hay_pagina) == Some(true) && !p.apurada.replace(true) {
            // Una hoja que tarda en dibujarse: la ventana la espera un poco más, para no salir en
            // blanco, pero no para siempre.
            let cuando = DispatchTime::try_from(PACIENCIA).unwrap_or(DispatchTime::NOW);
            _ = DispatchQueue::main().after(cuando, move || {
                partes(id, |p| {
                    if !p.visible.get() {
                        aparecer(id, p)
                    }
                });
            });
        }
    }
}

/// Con la primera página ya dibujada.
fn aparecer(id: Id, p: &Partes) {
    p.visible.set(true);
    p.ventana.makeKeyAndOrderFront(None);
    #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
    NSApplication::sharedApplication(p.ventana.mtm()).activateIgnoringOtherApps(true);
    con(id, Lector::ya_se_ve);
}

/// Pone en marcha el reloj, si no lo estaba.
pub fn andar(id: Id) {
    partes(id, |p| {
        let mut reloj = p.reloj.borrow_mut();
        if reloj.is_some() {
            return;
        }
        let paso = RcBlock::new(move |r: NonNull<NSTimer>| {
            let sigue = con(id, |l| {
                l.avanzar();
                l.en_movimiento()
            });
            let persigue = partes(id, |p| p.hoja.perseguir()) == Some(true);
            if sigue != Some(true) && !persigue {
                partes(id, |p| p.reloj.take());
                unsafe { r.as_ref() }.invalidate();
            }
        });
        let cada = 1.0 / 120.0;
        // También mientras se arrastra algo o hay un menú abierto.
        unsafe {
            let r = NSTimer::timerWithTimeInterval_repeats_block(cada, true, &paso);
            NSRunLoop::mainRunLoop().addTimer_forMode(&r, NSRunLoopCommonModes);
            *reloj = Some(r);
        }
    });
}

fn copiar(c: &Copiado) {
    let papel = NSPasteboard::generalPasteboard();
    papel.clearContents();
    // Quien pega elige lo primero que entiende: con formato, y si no, el texto.
    unsafe {
        if !c.html.is_empty() {
            let html = format!("<meta charset=\"utf-8\">{}", c.html);
            papel.setString_forType(&NSString::from_str(&html), NSPasteboardTypeHTML);
        }
        papel.setString_forType(&NSString::from_str(&c.texto), NSPasteboardTypeString);
    }
}

pub fn decir(id: Id, que: &str) {
    partes(id, |p| {
        let a = NSAlert::new(p.ventana.mtm());
        a.setMessageText(&NSString::from_str("Pidi"));
        a.setInformativeText(&NSString::from_str(que));
        a.addButtonWithTitle(&NSString::from_str(textos::entendido()));
        a.beginSheetModalForWindow_completionHandler(&p.ventana, None);
    });
}

pub fn seguir(id: Id, d: &Destino) {
    match d {
        Destino::Web(direccion) => {
            let url = NSURL::URLWithString(&NSString::from_str(direccion));
            if !url.is_some_and(|u| NSWorkspace::sharedWorkspace().openURL(&u)) {
                decir(id, textos::no_se_abrio());
            }
        }
        Destino::Pagina { .. } => _ = con(id, |l| l.seguir_enlace(d)),
        // Lo mismo que dice la franja.
        Destino::Firma if ver(id, |l| l.estado().firmado) == Some(true) => {
            decir(id, &format!("{}. {}", textos::firmado(), textos::sin_comprobar()));
        }
        Destino::Firma => decir(id, textos::sena_sin_firma()),
    }
}

/// Pregunta qué abrir. Corre con el lector libre: el diálogo atiende mensajes por su cuenta.
pub fn elegir(hilo: MainThreadMarker) {
    let panel = NSOpenPanel::openPanel(hilo);
    panel.setAllowsMultipleSelection(true);
    #[allow(deprecated)] // La que la reemplaza necesita otra biblioteca del sistema.
    panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("pdf")])));
    if panel.runModal() == NSModalResponseOK {
        panel.URLs().iter().for_each(|u| abrir(hilo, &u));
    }
}

/// Si ya está abierto, trae su ventana. Si no, usa la que no tenga documento, o una nueva.
pub fn abrir(hilo: MainThreadMarker, url: &NSURL) {
    let Some(ruta) = url.path().map(|r| PathBuf::from(r.to_string())) else { return };
    let ids = todas();
    let ya = ids.iter().find(|i| {
        partes(**i, |p| p.ruta.borrow().as_ref() == Some(&ruta)) == Some(true)
            && ver(**i, Lector::hay_documento) == Some(true)
    });
    if let Some(ya) = ya {
        partes(*ya, |p| {
            if p.visible.get() {
                p.ventana.makeKeyAndOrderFront(None);
            }
        });
        return;
    }
    let vacia = ids.iter().copied().find(|i| ver(*i, |l| l.nombre().is_none()) == Some(true));
    let id = vacia.unwrap_or_else(|| ventana::nueva(hilo));
    partes(id, |p| {
        p.ruta.replace(Some(ruta.clone()));
        p.ventana.setRepresentedURL(Some(url));
    });
    con(id, |l| l.abrir(ruta));
    NSDocumentController::sharedDocumentController(hilo).noteNewRecentDocumentURL(url);
}

/// La ventana de siempre cuando no hay nada abierto.
pub fn bienvenida(hilo: MainThreadMarker) {
    if todas().is_empty() {
        con(ventana::nueva(hilo), Lector::dar_bienvenida);
    }
}

pub fn alternar_indice(id: Id) {
    if con(id, |l| l.alternar_indice()) == Some(true) {
        recordar(id);
    }
}

/// Guarda cómo se prefiere ver los documentos.
pub fn recordar(id: Id) {
    if let Some(g) = ver(id, Lector::gustos) {
        crate::preferencias::guardar(&g);
    }
}
