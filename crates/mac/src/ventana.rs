//! Una ventana: cómo se arma, y lo que se le pide desde los menús y la barra.

use crate::app::{self, Id, Partes, con, ver};
use crate::barra::Barra;
use crate::cartel::Cartel;
use crate::contenido::{Contenido, marco};
use crate::hoja::Hoja;
use crate::indice::Arbol;
use crate::{imprimir, menu, preferencias};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::Trabajador;
use pidi_nucleo::lector::Lector;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;

const MINIMO: NSSize = NSSize::new(560.0, 360.0);
/// Con este nombre recuerda macOS dónde quedó la última.
const LUGAR: &str = "Pidi";

define_class!(
    /// El delegado de la ventana: macOS le ofrece lo que nadie más adentro de ella atendió.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Id]
    pub struct Ventana;

    unsafe impl NSObjectProtocol for Ventana {}

    unsafe impl NSWindowDelegate for Ventana {
        #[unsafe(method(windowWillClose:))]
        fn se_cierra(&self, _: &NSNotification) {
            self.recordar_lugar();
            app::despedir(*self.ivars());
        }

        /// Al salir de Pidi, macOS no avisa que cierra cada ventana.
        #[unsafe(method(windowDidResignMain:))]
        fn deja_de_ser_la_principal(&self, _: &NSNotification) {
            self.recordar_lugar();
        }
    }

    impl Ventana {
        #[unsafe(method(pidiMarcadores:))]
        fn marcadores(&self, _: Option<&AnyObject>) {
            app::alternar_indice(*self.ivars());
        }

        #[unsafe(method(pidiPaso:))]
        fn paso(&self, de: &AnyObject) {
            if let Some(p) = menu::PASOS.get(etiqueta(de) as usize) {
                con(*self.ivars(), |l| l.hacer(*p));
            }
        }

        #[unsafe(method(pidiBuscar:))]
        fn buscar(&self, _: Option<&AnyObject>) {
            app::partes(*self.ivars(), |p| p.barra.empezar_a_buscar());
        }

        #[unsafe(method(pidiHallazgo:))]
        fn hallazgo(&self, de: &AnyObject) {
            con(*self.ivars(), |l| l.otro_hallazgo(etiqueta(de) == 1));
        }

        #[unsafe(method(pidiImprimir:))]
        fn imprimir(&self, _: Option<&AnyObject>) {
            imprimir::imprimir(*self.ivars());
        }

        #[unsafe(method(pidiIrAPagina:))]
        fn ir_a_pagina(&self, _: Option<&AnyObject>) {
            app::partes(*self.ivars(), |p| p.barra.escribir_pagina());
        }

        #[unsafe(method(pidiPresentar:))]
        fn presentar(&self, de: &AnyObject) {
            if let Some(p) = menu::PRESENTACIONES.get(etiqueta(de) as usize) {
                con(*self.ivars(), |l| l.presentar(*p));
                app::recordar(*self.ivars());
            }
        }

        #[unsafe(method(pidiSuave:))]
        fn suave(&self, _: Option<&AnyObject>) {
            con(*self.ivars(), Lector::alternar_suave);
            app::recordar(*self.ivars());
        }

        #[unsafe(method(validateMenuItem:))]
        fn renglon_activo(&self, r: &NSMenuItem) -> bool {
            let id = *self.ivars();
            let marcado = match r.action() {
                Some(a) if a == sel!(pidiPresentar:) => {
                    let p = menu::PRESENTACIONES.get(r.tag() as usize);
                    ver(id, |l| Some(&l.gustos().presentacion) == p)
                }
                Some(a) if a == sel!(pidiSuave:) => ver(id, |l| l.gustos().suave),
                Some(a) if a == sel!(pidiMarcadores:) => {
                    ver(id, |l| l.estado().indice == Some(true))
                }
                _ => None,
            };
            if let Some(si) = marcado {
                r.setState(if si { NSControlStateValueOn } else { NSControlStateValueOff });
            }
            self.se_puede(r.action(), r.tag())
        }

        #[unsafe(method(validateToolbarItem:))]
        fn boton_activo(&self, b: &NSToolbarItem) -> bool {
            self.se_puede(b.action(), b.tag())
        }
    }
);

fn etiqueta(de: &AnyObject) -> isize {
    unsafe { msg_send![de, tag] }
}

impl Ventana {
    fn se_puede(&self, que: Option<Sel>, tag: isize) -> bool {
        let Some(que) = que else { return true };
        if que == sel!(pidiPresentar:) || que == sel!(pidiSuave:) {
            return true;
        }
        let e = ver(*self.ivars(), Lector::estado).unwrap_or_default();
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

    fn recordar_lugar(&self) {
        app::partes(*self.ivars(), |p| {
            let completa = p.ventana.styleMask().contains(NSWindowStyleMask::FullScreen);
            if p.visible.get() && !completa {
                p.ventana.saveFrameUsingName(&NSString::from_str(LUGAR));
            }
        });
    }
}

/// Crea todo, todavía sin mostrarlo. PDFium empieza a cargarse antes que la ventana.
pub fn nueva(hilo: MainThreadMarker) -> Id {
    thread_local!(static ULTIMA: Cell<Id> = const { Cell::new(0) });
    let id = ULTIMA.get() + 1;
    ULTIMA.set(id);
    let trabajador = Trabajador::nuevo(pdfium(), move |r| {
        DispatchQueue::main().exec_async(move || _ = con(id, |l| l.recibir(r)));
    });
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
    // Quien prefiera pestañas lo elige en los ajustes de macOS.
    ventana.setTabbingIdentifier(ns_string!("documento"));
    ventana.setMinSize(MINIMO);
    ventana.setTitle(ns_string!("Pidi"));
    let mando = Ventana::alloc(hilo).set_ivars(id);
    let mando: Retained<Ventana> = unsafe { msg_send![super(mando), init] };
    ventana.setDelegate(Some(ProtocolObject::from_ref(&*mando)));
    let barra = Barra::nueva(id, hilo);
    barra.poner(&ventana);
    let contenido = Contenido::nuevo(id, hilo);
    let hoja = Hoja::nueva(id, hilo);
    let (arbol, cartel) = (Arbol::nuevo(id, hilo), Cartel::nuevo(id, hilo));
    contenido.llenar(&[&hoja, &cartel, arbol.vista()]);
    ventana.setContentView(Some(&contenido));
    ubicar(&ventana, hilo);
    contenido.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));

    let medida = marco(contenido.frame().size, ventana.backingScaleFactor());
    let lector = Lector::nuevo(trabajador, medida, preferencias::leer());
    let partes = Partes {
        ventana: ventana.clone(),
        mando,
        contenido: contenido.clone(),
        hoja: hoja.clone(),
        barra,
        arbol,
        cartel,
        visible: Cell::new(false),
        apurada: Cell::new(false),
        reloj: RefCell::default(),
        ruta: RefCell::default(),
    };
    app::instalar(id, lector, partes);
    contenido.colorear();
    contenido.acomodar();
    ventana.makeFirstResponder(Some(&hoja));
    id
}

/// Un poco más abajo que la última, si hay otra. Si no, donde quedó la vez pasada; y la primera vez,
/// alta y en el medio.
fn ubicar(ventana: &NSWindow, hilo: MainThreadMarker) {
    let otra = app::todas()
        .into_iter()
        .rev()
        .find_map(|i| app::partes(i, |p| p.visible.get().then(|| p.ventana.clone())).flatten());
    if let Some(otra) = otra {
        let r = otra.frame();
        ventana.setFrame_display(r, false);
        let esquina = NSPoint::new(r.origin.x, r.origin.y + r.size.height);
        // La primera vez no mueve nada: dice dónde iría la próxima.
        let esquina = otra.cascadeTopLeftFromPoint(esquina);
        ventana.cascadeTopLeftFromPoint(esquina);
        return;
    }
    if ventana.setFrameUsingName(&NSString::from_str(LUGAR)) {
        return;
    }
    let Some(pantalla) = NSScreen::mainScreen(hilo) else { return };
    let libre = pantalla.visibleFrame();
    let ancho = (libre.size.width * 0.9).min(1180.0).round();
    let alto = (libre.size.height * 0.94).round();
    let x = libre.origin.x + ((libre.size.width - ancho) / 2.0).round();
    let y = libre.origin.y + libre.size.height - alto;
    let lugar = NSRect::new(NSPoint::new(x, y), NSSize::new(ancho, alto));
    ventana.setFrame_display(lugar, false);
}

/// Va adentro de la aplicación. Por su ruta completa: nunca se busca en otro lado.
fn pdfium() -> PathBuf {
    let programa = std::env::current_exe().unwrap_or_default();
    let programa = programa.canonicalize().unwrap_or(programa);
    let contenido = programa.parent().and_then(|p| p.parent()).map(PathBuf::from);
    contenido.unwrap_or_default().join("Frameworks/libpdfium.dylib")
}
