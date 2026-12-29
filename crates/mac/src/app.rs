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
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::MainThreadOnly;
use objc2::rc::Retained;
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::formato::Copiado;
use pidi_nucleo::lector::{Cambios, ESPERA, Lector};
use pidi_nucleo::texto::Destino;
use std::cell::{Cell, OnceCell, RefCell};
use std::ptr::NonNull;
use std::time::Duration;

/// Lo que la ventana, antes de aparecer, espera de más a que se dibuje la primera hoja.
const PACIENCIA: Duration = Duration::from_millis(500);

thread_local! {
    static LECTOR: RefCell<Option<Lector>> = const { RefCell::new(None) };
    static PARTES: OnceCell<Partes> = const { OnceCell::new() };
}

pub struct Partes {
    pub ventana: Retained<NSWindow>,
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
}

pub fn instalar(lector: Lector, partes: Partes) {
    LECTOR.set(Some(lector));
    PARTES.with(|p| _ = p.set(partes));
}

pub fn partes<R>(f: impl FnOnce(&Partes) -> R) -> Option<R> {
    PARTES.with(|p| p.get().map(f))
}

/// Solo para mirar.
pub fn ver<R>(f: impl FnOnce(&Lector) -> R) -> Option<R> {
    LECTOR.with(|l| l.try_borrow().ok()?.as_ref().map(f))
}

/// Hace algo con el lector y muestra lo que haya cambiado. `None` si se llegó acá desde adentro de él.
pub fn con<R>(f: impl FnOnce(&mut Lector) -> R) -> Option<R> {
    let (r, cambios, moviendo) = LECTOR.with(|l| {
        let mut l = l.try_borrow_mut().ok()?;
        let l = l.as_mut()?;
        let r = f(l);
        Some((r, l.cambios(), l.en_movimiento()))
    })?;
    partes(|p| reflejar(p, cambios, moviendo));
    Some(r)
}

fn reflejar(p: &Partes, c: Cambios, moviendo: bool) {
    if c.estado {
        let estado = ver(Lector::estado).unwrap_or_default();
        p.barra.mostrar(&estado);
        let nombre = ver(|l| l.nombre().map(String::from)).flatten();
        p.ventana.setTitle(&NSString::from_str(nombre.as_deref().unwrap_or("Pidi")));
        p.contenido.acomodar();
    }
    let otro_indice = c.indice.is_some();
    if let Some(marcadores) = c.indice {
        p.arbol.poner(marcadores);
    }
    if c.aviso {
        p.cartel.mostrar(ver(|l| l.aviso().cloned()).flatten());
    }
    if c.cuenta {
        p.barra.contar(&ver(Lector::cuenta).unwrap_or_default());
    }
    if c.hojas {
        p.hoja.sincronizar();
    }
    if c.hojas || otro_indice {
        let leyendo = LECTOR.with(|l| l.try_borrow_mut().ok()?.as_mut()?.leyendo());
        if let Some((pagina, y)) = leyendo {
            p.arbol.seguir(pagina, y);
        }
    }
    if c.espera {
        let cuando = DispatchTime::try_from(ESPERA).unwrap_or(DispatchTime::NOW);
        _ = DispatchQueue::main().after(cuando, || _ = con(Lector::espera_cumplida));
    }
    if let Some(copia) = c.copia {
        match copia {
            Some(copiado) => copiar(&copiado),
            None => decir(textos::demasiado_para_copiar()),
        }
    }
    if moviendo {
        andar();
    }
    if !p.visible.get() {
        let aviso = ver(|l| l.aviso().is_some()) == Some(true);
        if aviso || ver(|l| l.hay_pagina() && l.lista()) == Some(true) {
            aparecer(p);
        } else if ver(Lector::hay_pagina) == Some(true) && !p.apurada.replace(true) {
            // Una hoja que tarda en dibujarse: la ventana la espera un poco más, para no salir en
            // blanco, pero no para siempre.
            let cuando = DispatchTime::try_from(PACIENCIA).unwrap_or(DispatchTime::NOW);
            _ = DispatchQueue::main().after(cuando, || {
                partes(|p| {
                    if !p.visible.get() {
                        aparecer(p)
                    }
                });
            });
        }
    }
}

/// Con la primera página ya dibujada.
fn aparecer(p: &Partes) {
    p.visible.set(true);
    p.ventana.makeKeyAndOrderFront(None);
    #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
    NSApplication::sharedApplication(p.ventana.mtm()).activateIgnoringOtherApps(true);
    con(Lector::ya_se_ve);
}

/// Pone en marcha el reloj, si no lo estaba.
pub fn andar() {
    partes(|p| {
        let mut reloj = p.reloj.borrow_mut();
        if reloj.is_some() {
            return;
        }
        let paso = RcBlock::new(|_: NonNull<NSTimer>| {
            let sigue = con(|l| {
                l.avanzar();
                l.en_movimiento()
            });
            let persigue = partes(|p| p.hoja.perseguir()) == Some(true);
            if sigue != Some(true) && !persigue {
                let reloj = partes(|p| p.reloj.take()).flatten();
                if let Some(r) = reloj {
                    r.invalidate();
                }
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

pub fn decir(que: &str) {
    partes(|p| {
        let a = NSAlert::new(p.ventana.mtm());
        a.setMessageText(&NSString::from_str("Pidi"));
        a.setInformativeText(&NSString::from_str(que));
        a.addButtonWithTitle(&NSString::from_str(textos::entendido()));
        a.beginSheetModalForWindow_completionHandler(&p.ventana, None);
    });
}

pub fn seguir(d: &Destino) {
    match d {
        Destino::Web(direccion) => {
            let url = NSURL::URLWithString(&NSString::from_str(direccion));
            if !url.is_some_and(|u| NSWorkspace::sharedWorkspace().openURL(&u)) {
                decir(textos::no_se_abrio());
            }
        }
        Destino::Pagina { .. } => _ = con(|l| l.seguir_enlace(d)),
    }
}

/// Pregunta qué abrir. Corre con el lector libre: el diálogo atiende mensajes por su cuenta.
pub fn elegir() {
    let Some(ventana) = partes(|p| p.ventana.clone()) else { return };
    let panel = NSOpenPanel::openPanel(ventana.mtm());
    #[allow(deprecated)] // La que la reemplaza necesita otra biblioteca del sistema.
    panel.setAllowedFileTypes(Some(&NSArray::from_slice(&[ns_string!("pdf")])));
    if panel.runModal() == NSModalResponseOK
        && let Some(url) = panel.URL()
    {
        abrir(&url);
    }
}

/// Lo muestra acá si todavía no hay ninguno; si no, en otro Pidi. Así se pueden ver dos a la vez.
pub fn abrir(url: &NSURL) {
    if ver(|l| l.nombre().is_some()) == Some(true) {
        let opciones = NSWorkspaceOpenConfiguration::configuration();
        opciones.setCreatesNewApplicationInstance(true);
        let yo = NSBundle::mainBundle().bundleURL();
        NSWorkspace::sharedWorkspace()
            .openURLs_withApplicationAtURL_configuration_completionHandler(
                &NSArray::from_slice(&[url]),
                &yo,
                &opciones,
                None,
            );
    } else {
        abrir_aca(url);
    }
}

pub fn abrir_aca(url: &NSURL) {
    if let Some(ruta) = url.path() {
        con(|l| l.abrir(ruta.to_string().into()));
    }
}

pub fn alternar_indice() {
    if con(|l| l.alternar_indice()) == Some(true) {
        recordar();
    }
}

/// Guarda cómo se prefiere ver los documentos.
pub fn recordar() {
    if let Some(g) = ver(Lector::gustos) {
        crate::preferencias::guardar(&g);
    }
}
