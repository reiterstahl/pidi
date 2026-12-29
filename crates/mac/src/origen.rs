//! Una ventanita de la que se arrastra un documento, como si fuera Finder. Es solo para la prueba.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;

/// Lado de la ventana y su distancia a la esquina de arriba a la izquierda, en puntos.
pub const LADO: f64 = 90.0;
pub const LUGAR: (f64, f64) = (30.0, 60.0);

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Retained<NSURL>]
    struct Origen;

    unsafe impl NSObjectProtocol for Origen {}

    unsafe impl NSDraggingSource for Origen {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn permitido(&self, _: &NSDraggingSession, _: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }
    }

    impl Origen {
        #[unsafe(method(acceptsFirstMouse:))]
        fn vale_el_primer_clic(&self, _: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn apretar(&self, _: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn arrastrar(&self, e: &NSEvent) {
            let archivo = ProtocolObject::from_ref(&**self.ivars());
            let cosa = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), archivo);
            cosa.setDraggingFrame(self.bounds());
            self.beginDraggingSessionWithItems_event_source(
                &NSArray::from_retained_slice(&[cosa]),
                e,
                ProtocolObject::from_ref(self),
            );
        }
    }
);

/// Queda abierta hasta que alguien termine el proceso.
pub fn mostrar(archivo: &str) {
    let hilo = MainThreadMarker::new().expect("es el hilo principal");
    let app = NSApplication::sharedApplication(hilo);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let alto = NSScreen::mainScreen(hilo).expect("no hay pantalla").frame().size.height;
    let marco = NSRect::new(NSPoint::new(LUGAR.0, alto - LUGAR.1 - LADO), NSSize::new(LADO, LADO));
    let url = NSURL::fileURLWithPath(&NSString::from_str(archivo));
    let origen = Origen::alloc(hilo).set_ivars(url);
    let origen: Retained<Origen> = unsafe { msg_send![super(origen), init] };
    let ventana = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(hilo),
            marco,
            NSWindowStyleMask::Borderless,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    ventana.setBackgroundColor(Some(&NSColor::yellowColor()));
    ventana.setLevel(1000);
    ventana.setContentView(Some(&origen));
    ventana.orderFrontRegardless();
    app.run();
}
