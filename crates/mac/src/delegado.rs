//! El arranque y lo que macOS le avisa a la aplicación, más allá de cada ventana.

use crate::{app, contenido, menu, preferencias, textos};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;

pub fn ejecutar() {
    let hilo = MainThreadMarker::new().expect("main corre en el hilo principal");
    let pedido = preferencias::idioma().or_else(|| {
        let primero = NSLocale::preferredLanguages().firstObject();
        primero.map(|i| i.to_string())
    });
    textos::elegir_idioma(!pedido.is_some_and(|i| i.starts_with("es")));
    preferencias::sin_extras();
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
    pub struct Delegado;

    unsafe impl NSObjectProtocol for Delegado {}

    unsafe impl NSApplicationDelegate for Delegado {
        #[unsafe(method(applicationWillFinishLaunching:))]
        fn por_arrancar(&self, _: &NSNotification) {
            let app = NSApplication::sharedApplication(self.mtm());
            app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        }

        /// La primera vez llega antes de que termine el arranque: es el documento del doble clic.
        #[unsafe(method(application:openURLs:))]
        fn abrir_documentos(&self, _: &NSApplication, urls: &NSArray<NSURL>) {
            urls.iter().for_each(|u| app::abrir(self.mtm(), &u));
        }

        #[unsafe(method(applicationDidFinishLaunching:))]
        fn arranco(&self, _: &NSNotification) {
            menu::poner_barra(self);
            contenido::atajar_teclas(self.mtm());
            app::bienvenida(self.mtm());
        }

        /// Un clic en el Dock sin ninguna ventana abierta.
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn volver_a_abrir(&self, _: &NSApplication, hay: bool) -> bool {
            if !hay {
                app::bienvenida(self.mtm());
            }
            true
        }

        #[unsafe(method(applicationSupportsSecureRestorableState:))]
        fn restauracion_segura(&self, _: &NSApplication) -> bool {
            true
        }
    }

    unsafe impl NSMenuDelegate for Delegado {
        /// «Abrir recientes» se arma al mostrarlo.
        #[unsafe(method(menuNeedsUpdate:))]
        fn llenar_recientes(&self, m: &NSMenu) {
            menu::llenar_recientes(m);
        }
    }

    impl Delegado {
        #[unsafe(method(pidiAbrir:))]
        fn abrir(&self, _: Option<&AnyObject>) {
            app::elegir(self.mtm());
        }

        #[unsafe(method(pidiReciente:))]
        fn reciente(&self, r: &NSMenuItem) {
            let que = r.representedObject();
            if let Some(u) = que.as_deref().and_then(|o| o.downcast_ref::<NSURL>()) {
                app::abrir(self.mtm(), u);
            }
        }

        /// Pidi no se conecta: la página la abre el navegador, y ahí se comparan las versiones.
        #[unsafe(method(pidiVersion:))]
        fn version(&self, _: Option<&AnyObject>) {
            navegar(textos::pagina_version());
        }

        #[unsafe(method(pidiWeb:))]
        fn web(&self, _: Option<&AnyObject>) {
            navegar(textos::pagina_web());
        }
    }
);

fn navegar(a: &str) {
    if let Some(u) = NSURL::URLWithString(&NSString::from_str(a)) {
        NSWorkspace::sharedWorkspace().openURL(&u);
    }
}
