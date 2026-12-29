//! Lo que ocupa el lugar de la página cuando no hay ninguna: la bienvenida, el pedido de contraseña o
//! la explicación de lo que falló.

use crate::app::{self, Id, con, ver};
use crate::{imagen, tema, textos};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::lector::Aviso;
use pidi_nucleo::marca::{self, Pose};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;
use std::sync::Arc;
use std::time::Instant;

pub struct Partes {
    id: Id,
    logo: Retained<NSImageView>,
    titulo: Retained<NSTextField>,
    detalle: Retained<NSTextField>,
    clave: Retained<NSSecureTextField>,
    entrar: Retained<NSButton>,
    que: RefCell<Option<Aviso>>,
    /// Desde cuándo se mueve el logo.
    desde: Cell<Option<Instant>>,
    oscuro: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Partes]
    pub struct Cartel;

    impl Cartel {
        /// Un clic en la bienvenida sirve aunque la ventana todavía no esté activa.
        #[unsafe(method(acceptsFirstMouse:))]
        fn vale_el_primer_clic(&self, _: Option<&NSEvent>) -> bool {
            self.en_bienvenida()
        }

        #[unsafe(method(mouseDown:))]
        fn apretar(&self, _: &NSEvent) {}

        #[unsafe(method(mouseUp:))]
        fn soltar(&self, _: &NSEvent) {
            if self.en_bienvenida() {
                app::elegir(self.mtm());
            }
        }

        #[unsafe(method(entrar:))]
        fn entrar(&self, _: Option<&AnyObject>) {
            let campo = &self.ivars().clave;
            let clave = campo.stringValue().to_string();
            campo.setStringValue(&NSString::new());
            if !clave.is_empty() {
                con(self.ivars().id, |l| l.entrar(clave));
            }
        }
    }
);

impl Cartel {
    pub fn nuevo(id: Id, hilo: MainThreadMarker) -> Retained<Self> {
        let rotulo = |letra: &NSFont| {
            let r = NSTextField::wrappingLabelWithString(&NSString::new(), hilo);
            r.setFont(Some(letra));
            r.setAlignment(NSTextAlignment::Center);
            // Si se pudiera elegir, se quedaría con los clics.
            r.setSelectable(false);
            r
        };
        let este = Self::alloc(hilo).set_ivars(Partes {
            id,
            logo: NSImageView::new(hilo),
            titulo: rotulo(&NSFont::boldSystemFontOfSize(17.0)),
            detalle: rotulo(&NSFont::systemFontOfSize(14.0)),
            clave: NSSecureTextField::new(hilo),
            entrar: unsafe {
                NSButton::buttonWithTitle_target_action(
                    &NSString::from_str(textos::entrar()),
                    None,
                    Some(sel!(entrar:)),
                    hilo,
                )
            },
            que: RefCell::default(),
            desde: Cell::default(),
            oscuro: Cell::default(),
        });
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        let v = este.ivars();
        unsafe {
            v.clave.setTarget(Some(&este));
            v.clave.setAction(Some(sel!(entrar:)));
            v.entrar.setTarget(Some(&este));
        }
        // Si no, se queda con el documento que se suelta sobre el logo.
        v.logo.unregisterDraggedTypes();
        v.detalle.setTextColor(Some(&NSColor::secondaryLabelColor()));
        let partes: [&NSView; 5] = [&v.logo, &v.titulo, &v.detalle, &v.clave, &v.entrar];
        partes.iter().for_each(|p| este.addSubview(p));
        este.setHidden(true);
        este
    }

    fn en_bienvenida(&self) -> bool {
        ver(self.ivars().id, |l| l.en_bienvenida()) == Some(true)
    }

    pub fn mostrar(&self, que: Option<Aviso>) {
        let v = self.ivars();
        let (titulo, detalle) = match &que {
            None => (String::new(), String::new()),
            Some(Aviso::Bienvenida) => (String::new(), textos::bienvenida().into()),
            Some(Aviso::Clave { mala }) => {
                let (t, d) = textos::pedir_clave(*mala);
                (t.into(), d.into())
            }
            Some(Aviso::Fallo { titulo, detalle }) => (titulo.clone(), detalle.clone()),
        };
        v.titulo.setStringValue(&NSString::from_str(&titulo));
        v.detalle.setStringValue(&NSString::from_str(&detalle));
        let pide = matches!(que, Some(Aviso::Clave { .. }));
        let bienvenida = que == Some(Aviso::Bienvenida);
        v.clave.setHidden(!pide);
        v.entrar.setHidden(!pide);
        v.titulo.setHidden(titulo.is_empty());
        v.logo.setHidden(!bienvenida);
        self.setHidden(que.is_none());
        let antes = v.que.replace(que);
        self.acomodar();
        if bienvenida && antes != Some(Aviso::Bienvenida) {
            self.mover_el_logo();
        }
        // Lo que se escribe va al campo; al irse, el teclado vuelve a la página.
        let pedia = matches!(antes, Some(Aviso::Clave { .. }));
        if pide || pedia {
            app::partes(self.ivars().id, |p| {
                let a: &NSResponder = if pide { &v.clave } else { &p.hoja };
                p.ventana.makeFirstResponder(Some(a));
            });
        }
    }

    pub fn colocar(&self, r: NSRect) {
        if self.frame() != r {
            self.setFrame(r);
            self.acomodar();
        }
    }

    pub fn colorear(&self, oscuro: bool) {
        self.ivars().oscuro.set(oscuro);
        self.dibujar_logo();
    }

    fn acomodar(&self) {
        let v = self.ivars();
        let NSSize { width: ancho, height: alto } = self.frame().size;
        if v.que.borrow().is_none() || ancho < 1.0 {
            return;
        }
        let hueco = (ancho - 48.0).clamp(1.0, 520.0);
        let x = ((ancho - hueco) / 2.0).round();
        // De arriba hacia abajo.
        let mut y = (alto * 0.56).round();
        if *v.que.borrow() == Some(Aviso::Bienvenida) {
            y = self.dibujar_logo() - 34.0;
        }
        let poner = |vista: &NSView, y: f64, w: f64, h: f64| {
            let x = ((ancho - w) / 2.0).round();
            vista.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
        };
        for r in [&v.titulo, &v.detalle] {
            if r.isHidden() || r.stringValue().is_empty() {
                continue;
            }
            r.setPreferredMaxLayoutWidth(hueco);
            let h = r.sizeThatFits(NSSize::new(hueco, 1000.0)).height.ceil();
            y -= h;
            r.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(hueco, h)));
            y -= 8.0;
        }
        if !v.clave.isHidden() {
            poner(&v.clave, y - 34.0, 240.0, 24.0);
            poner(&v.entrar, y - 76.0, 100.0, 30.0);
        }
    }

    /// Dibuja el logo como esté en este momento. Devuelve la altura de su borde de abajo.
    fn dibujar_logo(&self) -> f64 {
        let v = self.ivars();
        let NSSize { width: ancho, height: alto } = self.frame().size;
        let k = self.window().map_or(1.0, |v| v.backingScaleFactor());
        let [cx, cy, cw, ch] = marca::CAJA;
        // Las medidas de Zas, en puntos.
        let escala = (380.0f64.min(ancho * 0.6) / cw).min(alto * 0.6 / ch).max(0.05);
        let pose = v.desde.get().and_then(|d| marca::pose(d.elapsed().as_secs_f64()));
        if pose.is_none() {
            v.desde.set(None);
        }
        let x = ((ancho / 2.0 - marca::LETRAS.0 / 2.0 * escala + cx * escala) * k).round() / k;
        let arriba = ((alto * 0.44 - marca::LETRAS.1 / 2.0 * escala + cy * escala) * k).round() / k;
        let (w, h) = marca::medidas(escala * k);
        let medida = NSSize::new(w as f64 / k, h as f64 / k);
        let abajo = alto - arriba - medida.height;
        if v.logo.isHidden() {
            return abajo;
        }
        let oscuro = v.oscuro.get();
        let pose = pose.unwrap_or(Pose::QUIETA);
        let pixeles = marca::dibujar(&pose, escala * k, oscuro, tema::fondo(oscuro));
        if let Some(i) = imagen::crear(Arc::new(pixeles), (w, h), |p| p) {
            let i = NSImage::initWithCGImage_size(NSImage::alloc(), &i, medida);
            v.logo.setImage(Some(&i));
        }
        v.logo.setFrame(NSRect::new(NSPoint::new(x, abajo), medida));
        abajo
    }

    fn mover_el_logo(&self) {
        let v = self.ivars();
        if NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion() {
            return;
        }
        v.desde.set(Some(Instant::now()));
        let id = v.id;
        let paso = RcBlock::new(move |r: NonNull<NSTimer>| {
            let sigue = app::partes(id, |p| {
                p.cartel.dibujar_logo();
                !p.cartel.ivars().logo.isHidden() && p.cartel.ivars().desde.get().is_some()
            });
            if sigue != Some(true) {
                unsafe { r.as_ref() }.invalidate();
            }
        });
        unsafe {
            let r = NSTimer::timerWithTimeInterval_repeats_block(1.0 / 60.0, true, &paso);
            NSRunLoop::mainRunLoop().addTimer_forMode(&r, NSRunLoopCommonModes);
        }
    }
}
