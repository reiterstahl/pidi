//! El arranque, lo que macOS le avisa a la aplicación y lo que se pide desde los menús.

use crate::app::{self, Partes, con, ver};
use crate::barra::Barra;
use crate::cartel::Cartel;
use crate::contenido::{Contenido, marco};
use crate::hoja::Hoja;
use crate::indice::Arbol;
use crate::{imprimir, menu, preferencias, textos};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::Trabajador;
use pidi_nucleo::lector::Lector;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

const MINIMO: NSSize = NSSize::new(560.0, 360.0);

pub fn ejecutar() {
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let pedido = preferencias::idioma().or_else(|| {
        let primero = NSLocale::preferredLanguages().firstObject();
        primero.map(|i| i.to_string())
    });
    textos::elegir_idioma(!pedido.is_some_and(|i| i.starts_with("es")));
    let app = NSApplication::sharedApplication(hilo);
    let delegado = Delegado::alloc(hilo).set_ivars(());
    let delegado: Retained<Delegado> = unsafe { msg_send![super(delegado), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegado)));
    app.run();
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct Delegado;

    unsafe impl NSObjectProtocol for Delegado {}

    unsafe impl NSApplicationDelegate for Delegado {
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn por_arrancar(&self, _: &NSNotification) {
            preparar(self.mtm());
        }

        /// La primera vez llega antes de que termine el arranque: es el documento del doble clic.
        #[unsafe(method(application:openURLs:))]
        fn abrir_documentos(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            urls.iter().for_each(|u| app::abrir(&u));
        }

        #[unsafe(method(applicationDidFinishLaunching:))]
        fn arranco(&self, _: &NSNotification) {
            menu::poner_barra(&NSApplication::sharedApplication(self.mtm()));
            if ver(|l| l.nombre().is_none()) == Some(true) {
                con(Lector::dar_bienvenida);
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn cerrar_con_la_ventana(&self, _: &NSApplication) -> bool {
            true
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn restauracion_segura(&self, _: &NSApplication) -> bool {
            true
        }
    }

    impl Delegado {
        #[unsafe(method(pidiAbrir:))]
        fn abrir(&self, _: Option<&AnyObject>) {
            app::elegir();
        }

        #[unsafe(method(pidiMarcadores:))]
        fn marcadores(&self, _: Option<&AnyObject>) {
            app::alternar_indice();
        }

        #[unsafe(method(pidiPaso:))]
        fn paso(&self, de: &AnyObject) {
            if let Some(p) = menu::PASOS.get(etiqueta(de) as usize) {
                con(|l| l.hacer(*p));
            }
        }

        #[unsafe(method(pidiBuscar:))]
        fn buscar(&self, _: Option<&AnyObject>) {
            app::partes(|p| p.barra.empezar_a_buscar());
        }

        #[unsafe(method(pidiHallazgo:))]
        fn hallazgo(&self, de: &AnyObject) {
            con(|l| l.otro_hallazgo(etiqueta(de) == 1));
        }

        #[unsafe(method(pidiImprimir:))]
        fn imprimir(&self, _: Option<&AnyObject>) {
            imprimir::imprimir();
        }

        #[unsafe(method(pidiIrAPagina:))]
        fn ir_a_pagina(&self, _: Option<&AnyObject>) {
            app::partes(|p| p.barra.escribir_pagina());
        }

        #[unsafe(method(pidiPresentar:))]
        fn presentar(&self, de: &AnyObject) {
            if let Some(p) = menu::PRESENTACIONES.get(etiqueta(de) as usize) {
                con(|l| l.presentar(*p));
                app::recordar();
            }
        }

        #[unsafe(method(pidiSuave:))]
        fn suave(&self, _: Option<&AnyObject>) {
            con(Lector::alternar_suave);
            app::recordar();
        }

        /// Pidi no se conecta: la página la abre el navegador, y ahí se comparan las versiones.
        #[unsafe(method(pidiVersion:))]
        fn version(&self, _: Option<&AnyObject>) {
            let pagina = NSURL::URLWithString(&NSString::from_str(textos::pagina_version()));
            if !pagina.is_some_and(|p| NSWorkspace::sharedWorkspace().openURL(&p)) {
                app::decir(textos::sin_navegador());
            }
        }

        #[unsafe(method(validateMenuItem:))]
        fn renglon_activo(&self, r: &NSMenuItem) -> bool {
            let marcado = match r.action() {
                Some(a) if a == sel!(pidiPresentar:) => {
                    let p = menu::PRESENTACIONES.get(r.tag() as usize);
                    ver(|l| Some(&l.gustos().presentacion) == p)
                }
                Some(a) if a == sel!(pidiSuave:) => ver(|l| l.gustos().suave),
                Some(a) if a == sel!(pidiMarcadores:) => {
                    ver(|l| l.estado().indice == Some(true))
                }
                _ => None,
            };
            if let Some(si) = marcado {
                r.setState(if si { NSControlStateValueOn } else { NSControlStateValueOff });
            }
            se_puede(r.action(), r.tag())
        }

        #[unsafe(method(validateToolbarItem:))]
        fn boton_activo(&self, b: &NSToolbarItem) -> bool {
            se_puede(b.action(), b.tag())
        }
    }
);

fn etiqueta(de: &AnyObject) -> isize {
    unsafe { msg_send![de, tag] }
}

fn se_puede(que: Option<Sel>, tag: isize) -> bool {
    let Some(que) = que else { return true };
    let siempre = [sel!(pidiAbrir:), sel!(pidiVersion:), sel!(pidiPresentar:), sel!(pidiSuave:)];
    if siempre.contains(&que) {
        return true;
    }
    let e = ver(Lector::estado).unwrap_or_default();
    if que == sel!(pidiMarcadores:) {
        return e.indice.is_some();
    }
    use pidi_nucleo::lector::Paso::*;
    match menu::PASOS.get(tag as usize).filter(|_| que == sel!(pidiPaso:)) {
        Some(Anterior | Primera) => e.pagina > 1,
        Some(Siguiente | Ultima) => e.hay_mas,
        _ => e.paginas > 0,
    }
}

/// Crea todo, todavía sin mostrarlo. PDFium empieza a cargarse antes que la ventana.
fn preparar(hilo: MainThreadMarker) {
    let trabajador = Trabajador::nuevo(pdfium(), |r| {
        DispatchQueue::main().exec_async(move || _ = con(|l| l.recibir(r)));
    });
    NSApplication::sharedApplication(hilo)
        .setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let estilo = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    let ventana = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(hilo),
            NSRect::new(NSPoint::ZERO, NSSize::new(1100.0, 800.0)),
            estilo,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { ventana.setReleasedWhenClosed(false) };
    ventana.setRestorable(false);
    ventana.setAnimationBehavior(NSWindowAnimationBehavior::None);
    ventana.setTabbingMode(NSWindowTabbingMode::Disallowed);
    ventana.setMinSize(MINIMO);
    ventana.setTitle(ns_string!("Pidi"));
    let barra = Barra::nueva(hilo);
    barra.poner(&ventana);
    let contenido = Contenido::nuevo(hilo);
    let (hoja, arbol, cartel) = (Hoja::nueva(hilo), Arbol::nuevo(hilo), Cartel::nuevo(hilo));
    contenido.llenar(&[&hoja, &cartel, arbol.vista()]);
    ventana.setContentView(Some(&contenido));
    // Donde quedó la última vez; si no, alta y en el medio.
    let nombre = ns_string!("Pidi");
    if !ventana.setFrameUsingName(nombre)
        && let Some(pantalla) = NSScreen::mainScreen(hilo)
    {
        let libre = pantalla.visibleFrame();
        let ancho = (libre.size.width * 0.9).min(1180.0).round();
        let alto = (libre.size.height * 0.94).round();
        let x = libre.origin.x + ((libre.size.width - ancho) / 2.0).round();
        let y = libre.origin.y + libre.size.height - alto;
        let lugar = NSRect::new(NSPoint::new(x, y), NSSize::new(ancho, alto));
        ventana.setFrame_display(lugar, false);
    }
    ventana.setFrameAutosaveName(nombre);
    ventana.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
    contenido.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));

    let medida = marco(contenido.frame().size, ventana.backingScaleFactor());
    let lector = Lector::nuevo(trabajador, medida, preferencias::leer());
    let partes = Partes {
        ventana: ventana.clone(),
        contenido: contenido.clone(),
        hoja: hoja.clone(),
        barra,
        arbol,
        cartel,
        visible: Cell::new(false),
        reloj: RefCell::default(),
    };
    app::instalar(lector, partes);
    contenido.colorear();
    contenido.acomodar();
    ventana.makeFirstResponder(Some(&hoja));
}

/// Va adentro de la aplicación. Por su ruta completa: nunca se busca en otro lado.
fn pdfium() -> PathBuf {
    let programa = std::env::current_exe().unwrap_or_default();
    let programa = programa.canonicalize().unwrap_or(programa);
    let contenido = programa.parent().and_then(|p| p.parent()).map(PathBuf::from);
    contenido.unwrap_or_default().join("Frameworks/libpdfium.dylib")
}
