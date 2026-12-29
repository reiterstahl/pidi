//! Donde se ven las hojas. Las compone la tarjeta gráfica: moverse es solo cambiarlas de lugar.

use crate::app::{self, Id, con, ver};
use crate::{imagen, menu, tema};
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_quartz_core::*;
use pidi_nucleo::lector::{Paso, Unidad};
use pidi_nucleo::texto::Destino;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Cuánto hay que moverse, en puntos, para que deje de ser un clic.
const TOLERANCIA: f64 = 4.0;
/// Lo que recorre un paso de una rueda común, en puntos.
const PASO_RUEDA: f64 = 32.0;
/// Hasta cuándo macOS 15 puede quitarle el teclado a la página por su cuenta. Se lo vio hacer a las 200 milésimas.
const RETENER: Duration = Duration::from_secs(1);
const TABULADOR: u16 = 48;

#[derive(Clone, PartialEq)]
enum Arrastre {
    /// La página. Último punto, en puntos de pantalla.
    Hoja(NSPoint),
    Texto,
}

/// Una lámina puesta: su número y su capa.
struct Puesta {
    lamina: u64,
    papel: Retained<CALayer>,
    dibujo: Retained<CALayer>,
}

pub struct Partes {
    id: Id,
    raiz: Retained<CALayer>,
    puestas: RefCell<HashMap<usize, Puesta>>,
    marcas: RefCell<Vec<Retained<CALayer>>>,
    arrastre: RefCell<Option<Arrastre>>,
    /// Dónde se apretó, y el enlace que había ahí: se lo sigue al soltar, si no se movió.
    apretado: Cell<NSPoint>,
    enlace: RefCell<Option<Destino>>,
    /// Lo que falta moverse por no llegar a un píxel.
    resto: Cell<(f64, f64)>,
    /// Último punto del ratón, en píxeles, mientras elige texto fuera de la página.
    afuera: Cell<Option<(i32, i32)>>,
    /// Desde cuándo no debería perder el teclado.
    retiene: Cell<Option<Instant>>,
}

/// Si lo último que hizo la persona fue pasar a otro control.
fn a_pedido(hilo: MainThreadMarker) -> bool {
    let ultimo = NSApplication::sharedApplication(hilo).currentEvent();
    ultimo.is_some_and(|e| match e.r#type() {
        NSEventType::LeftMouseDown => true,
        NSEventType::KeyDown => e.keyCode() == TABULADOR,
        _ => false,
    })
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Partes]
    pub struct Hoja;

    impl Hoja {
        #[unsafe(method(acceptsFirstResponder))]
        fn recibe_teclas(&self) -> bool {
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn perder_el_teclado(&self) -> bool {
            let v = self.ivars();
            let hace_poco = v.retiene.get().is_some_and(|t| t.elapsed() < RETENER);
            if hace_poco && !a_pedido(self.mtm()) {
                let id = v.id;
                // Recién cuando macOS termine: ahora está en medio de dárselo a otro.
                DispatchQueue::main().exec_async(move || app::al_teclado(id));
            }
            true
        }

        #[unsafe(method(mouseDown:))]
        fn apretar(&self, e: &NSEvent) {
            if let Some(v) = self.window() {
                v.makeFirstResponder(Some(self));
            }
            let (x, y) = self.punto(e);
            let v = self.ivars();
            v.apretado.set(e.locationInWindow());
            let mayus = e.modifierFlags().contains(NSEventModifierFlags::Shift);
            let clics = e.clickCount();
            let enlace = ver(self.ivars().id, |l| l.enlace_en(x, y).cloned()).flatten();
            v.enlace.replace(enlace.filter(|_| clics == 1 && !mayus));
            let unidad = match clics {
                ..=1 => Unidad::Letra,
                2 => Unidad::Palabra,
                _ => Unidad::Renglon,
            };
            let elige = con(self.ivars().id, |l| {
                l.frenar();
                let texto = l.sobre_texto(x, y) || mayus && l.hay_seleccion();
                if !texto {
                    l.soltar_seleccion();
                }
                texto && l.empezar_seleccion(x, y, unidad, mayus)
            });
            let se_mueve = ver(self.ivars().id, |l| l.se_mueve()) == Some(true);
            v.arrastre.replace(match elige {
                Some(true) => Some(Arrastre::Texto),
                _ if se_mueve => Some(Arrastre::Hoja(e.locationInWindow())),
                _ => None,
            });
            self.apuntar(e);
        }

        #[unsafe(method(mouseDragged:))]
        fn arrastrar(&self, e: &NSEvent) {
            let v = self.ivars();
            let (p, antes) = (e.locationInWindow(), v.apretado.get());
            if (p.x - antes.x).hypot(p.y - antes.y) >= TOLERANCIA {
                v.enlace.take();
            }
            let arrastre = v.arrastre.borrow().clone();
            match arrastre {
                Some(Arrastre::Hoja(antes)) => {
                    v.arrastre.replace(Some(Arrastre::Hoja(p)));
                    self.mover(p.x - antes.x, antes.y - p.y);
                    NSCursor::closedHandCursor().set();
                }
                Some(Arrastre::Texto) => {
                    let (x, y) = self.punto(e);
                    if con(self.ivars().id, |l| l.perseguir(x, y)) == Some(true) {
                        v.afuera.set(Some((x, y)));
                        app::andar(v.id);
                    } else {
                        v.afuera.set(None);
                    }
                }
                None => {}
            }
        }

        #[unsafe(method(mouseUp:))]
        fn soltar(&self, e: &NSEvent) {
            let v = self.ivars();
            v.arrastre.take();
            v.afuera.set(None);
            if let Some(d) = v.enlace.take() {
                con(self.ivars().id, |l| l.soltar_seleccion());
                app::seguir(v.id, &d);
            }
            self.apuntar(e);
        }

        /// El del medio arrastra siempre, también sobre el texto.
        #[unsafe(method(otherMouseDragged:))]
        fn arrastrar_con_el_del_medio(&self, e: &NSEvent) {
            self.mover(e.deltaX(), e.deltaY());
        }

        #[unsafe(method(mouseMoved:))]
        fn pasar(&self, e: &NSEvent) {
            self.apuntar(e);
        }

        #[unsafe(method(mouseExited:))]
        fn irse(&self, _: &NSEvent) {
            app::partes(self.ivars().id, |p| p.contenido.decir_destino(None));
        }

        #[unsafe(method_id(menuForEvent:))]
        fn menu(&self, _: &NSEvent) -> Option<Retained<NSMenu>> {
            Some(menu::del_clic(self.ivars().id, self.mtm()))
        }

        #[unsafe(method(scrollWheel:))]
        fn rodar(&self, e: &NSEvent) {
            let (mut dx, mut dy) = (e.scrollingDeltaX(), e.scrollingDeltaY());
            let preciso = e.hasPreciseScrollingDeltas();
            let zoom = NSEventModifierFlags::Command | NSEventModifierFlags::Control;
            if e.modifierFlags().intersects(zoom) {
                // Hacia adelante es acercar, aunque macOS tenga el desplazamiento invertido.
                let sentido = if e.isDirectionInvertedFromDevice() { -1.0 } else { 1.0 };
                let pasos = if preciso { dy / 40.0 } else { dy.signum() * (dy != 0.0) as u8 as f64 };
                self.acercar(1.2f64.powf(pasos * sentido), e);
                return;
            }
            if !preciso {
                (dx, dy) = (dx * PASO_RUEDA, dy * PASO_RUEDA);
            }
            let inercia = !e.momentumPhase().is_empty();
            let (x, y) = self.enteros(dx, dy);
            if (x, y) != (0, 0) {
                con(self.ivars().id, |l| l.rodar(x, y, inercia));
                self.apuntar(e);
            }
        }

        #[unsafe(method(magnifyWithEvent:))]
        fn pellizcar(&self, e: &NSEvent) {
            // El factor llega en partes: 0,1 es un 10 % más grande.
            self.acercar((1.0 + e.magnification()).max(0.1), e);
        }

        /// Doble toque con dos dedos: a todo el ancho, y de vuelta a la hoja entera.
        #[unsafe(method(smartMagnifyWithEvent:))]
        fn doble_toque(&self, _: &NSEvent) {
            let ancho = ver(self.ivars().id, |l| l.estado().al_ancho) == Some(true);
            con(self.ivars().id, |l| l.hacer(if ancho { Paso::Pagina } else { Paso::Ancho }));
        }

        /// Un gesto de tres dedos.
        #[unsafe(method(swipeWithEvent:))]
        fn pasar_de_hoja(&self, e: &NSEvent) {
            let hacia = if e.deltaX() > 0.0 { Paso::Anterior } else { Paso::Siguiente };
            if e.deltaX() != 0.0 {
                con(self.ivars().id, |l| l.hacer(hacia));
            }
        }
    }
);

impl Hoja {
    /// Por un momento, si macOS le quita el teclado sin que nadie lo pida, lo recupera.
    pub fn retener_teclado(&self, si: bool) {
        self.ivars().retiene.set(si.then(Instant::now));
    }

    pub fn nueva(id: Id, hilo: MainThreadMarker) -> Retained<Self> {
        let raiz = CALayer::layer();
        raiz.setMasksToBounds(true);
        let este = Self::alloc(hilo).set_ivars(Partes {
            id,
            raiz: raiz.clone(),
            puestas: RefCell::default(),
            marcas: RefCell::default(),
            arrastre: RefCell::default(),
            apretado: Cell::new(NSPoint::ZERO),
            enlace: RefCell::default(),
            resto: Cell::default(),
            afuera: Cell::default(),
            retiene: Cell::default(),
        });
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        // En este orden, la capa es nuestra y macOS no la dibuja por su cuenta.
        este.setLayer(Some(&raiz));
        este.setWantsLayer(true);
        let opciones = NSTrackingAreaOptions::MouseMoved
            | NSTrackingAreaOptions::MouseEnteredAndExited
            | NSTrackingAreaOptions::ActiveInKeyWindow
            | NSTrackingAreaOptions::InVisibleRect;
        let zona = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                opciones,
                Some(&este),
                None,
            )
        };
        este.addTrackingArea(&zona);
        este
    }

    fn densidad(&self) -> f64 {
        self.window().map_or(1.0, |v| v.backingScaleFactor())
    }

    pub fn colorear(&self, oscuro: bool) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.ivars().raiz.setBackgroundColor(Some(&tema::color(tema::fondo(oscuro)).CGColor()));
        CATransaction::commit();
    }

    /// Dónde ocurrió, en píxeles desde arriba a la izquierda.
    fn punto(&self, e: &NSEvent) -> (i32, i32) {
        let p = self.convertPoint_fromView(e.locationInWindow(), None);
        let k = self.densidad();
        let y = self.bounds().size.height - p.y;
        ((p.x * k).floor() as i32, (y * k).floor() as i32)
    }

    /// De puntos a píxeles enteros. Lo que sobra queda para la próxima.
    fn enteros(&self, dx: f64, dy: f64) -> (i32, i32) {
        let (k, v) = (self.densidad(), self.ivars());
        let (rx, ry) = v.resto.get();
        let (x, y) = (dx * k + rx, dy * k + ry);
        v.resto.set((x - x.round(), y - y.round()));
        (x.round() as i32, y.round() as i32)
    }

    fn mover(&self, dx: f64, dy: f64) {
        let (x, y) = self.enteros(dx, dy);
        con(self.ivars().id, |l| l.mover(x, y));
    }

    fn acercar(&self, factor: f64, e: &NSEvent) {
        let (x, y) = self.punto(e);
        con(self.ivars().id, |l| l.acercar(factor as f32, (x as f32, y as f32)));
    }

    /// Un paso más de lo que se está eligiendo fuera de la página. Devuelve si hay que seguir.
    pub fn perseguir(&self) -> bool {
        let Some((x, y)) = self.ivars().afuera.get() else { return false };
        con(self.ivars().id, |l| l.perseguir(x, y)) == Some(true)
    }

    /// Pone el cursor que corresponde, y dice a dónde lleva lo que hay debajo.
    fn apuntar(&self, e: &NSEvent) {
        let (x, y) = self.punto(e);
        let hay = ver(self.ivars().id, |l| {
            (l.enlace_en(x, y).cloned(), l.sobre_texto(x, y), l.se_mueve())
        });
        let Some((enlace, texto, se_mueve)) = hay else { return };
        match (&enlace, texto, se_mueve) {
            (Some(_), ..) => NSCursor::pointingHandCursor(),
            (_, true, _) => NSCursor::IBeamCursor(),
            (_, _, true) => NSCursor::openHandCursor(),
            _ => NSCursor::arrowCursor(),
        }
        .set();
        app::partes(self.ivars().id, |p| p.contenido.decir_destino(enlace.as_ref()));
    }

    /// Lleva a las capas lo que dice el lector.
    pub fn sincronizar(&self) {
        let (k, alto) = (self.densidad(), self.bounds().size.height);
        // En macOS el eje vertical va de abajo hacia arriba.
        let lugar = |x: i32, y: i32, w: i32, h: i32| {
            let [x, y, w, h] = [x, y, w, h].map(|v| v as f64 / k);
            NSRect::new(NSPoint::new(x, alto - y - h), NSSize::new(w, h))
        };
        let v = self.ivars();
        let mut puestas = v.puestas.borrow_mut();
        let mut marcas = vec![];
        CATransaction::begin();
        // Sin esto, macOS anima cada cambio de lugar.
        CATransaction::setDisableActions(true);
        ver(self.ivars().id, |l| {
            let hojas = l.por_pintar();
            puestas.retain(|pagina, p| {
                let sigue = hojas.iter().any(|h| h.pagina == *pagina);
                if !sigue {
                    p.papel.removeFromSuperlayer();
                    p.dibujo.removeFromSuperlayer();
                }
                sigue
            });
            for h in &hojas {
                let p = puestas.entry(h.pagina).or_insert_with(|| {
                    let (papel, dibujo) = (CALayer::layer(), CALayer::layer());
                    papel.setBackgroundColor(Some(&NSColor::whiteColor().CGColor()));
                    v.raiz.addSublayer(&papel);
                    v.raiz.addSublayer(&dibujo);
                    Puesta { lamina: 0, papel, dibujo }
                });
                let e = &h.lugar;
                p.papel.setFrame(lugar(e.x, e.y, e.ancho, e.alto));
                p.dibujo.setHidden(h.lamina.is_none());
                if let Some(l) = h.lamina {
                    if p.lamina != l.id {
                        poner(&p.dibujo, &l.mapa);
                        p.lamina = l.id;
                    }
                    let (x, y, w, h) = l.lugar(e);
                    p.dibujo.setFrame(lugar(x, y, w, h));
                }
                // La primera tapa a las demás: va última.
                for r in h.resaltes.iter().rev() {
                    let capa = CALayer::layer();
                    let (w, h) = (r.mapa.ancho as i32, r.mapa.alto as i32);
                    capa.setFrame(lugar(r.x, r.y, w, h));
                    poner(&capa, &r.mapa);
                    marcas.push(capa);
                }
            }
        });
        let antes = v.marcas.replace(marcas);
        antes.iter().for_each(|m| m.removeFromSuperlayer());
        v.marcas.borrow().iter().for_each(|m| v.raiz.addSublayer(m));
        CATransaction::commit();
    }
}

fn poner(capa: &CALayer, mapa: &Arc<pidi_nucleo::Mapa>) {
    let medidas = (mapa.ancho, mapa.alto);
    if let Some(i) = imagen::crear(mapa.clone(), medidas, |m| &m.pixeles) {
        let objeto: &AnyObject = (*i).as_ref();
        unsafe { capa.setContents(Some(objeto)) };
    }
}
