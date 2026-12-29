//! Lo que hay dentro de la ventana y dónde va: el índice, la franja y la página. Recibe el teclado.

use crate::app::{self, Id, con, ver};
use crate::{tema, textos};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::lector::{Marco, Paso};
use pidi_nucleo::texto::Destino;
use pidi_nucleo::vista::Area;
use std::ptr::{NonNull, null_mut};

const INICIO: u16 = 115;
const RE_PAG: u16 = 116;
const FIN: u16 = 119;
const AV_PAG: u16 = 121;
const IZQUIERDA: u16 = 123;
const DERECHA: u16 = 124;
const ABAJO: u16 = 125;
const ARRIBA: u16 = 126;

/// La franja de la firma, en puntos.
const FRANJA: f64 = 34.0;

pub struct Partes {
    id: Id,
    franja: Retained<NSTextField>,
    /// A dónde lleva el enlace que está bajo el ratón.
    destino: Retained<NSTextField>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Partes]
    pub struct Contenido;

    impl Contenido {
        #[unsafe(method(setFrameSize:))]
        fn cambio_de_tamano(&self, nuevo: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: nuevo] };
            self.medir();
        }

        /// Pasó a una pantalla con otra densidad.
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn cambio_de_densidad(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidChangeBackingProperties] };
            self.medir();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn cambio_de_colores(&self) {
            let _: () = unsafe { msg_send![super(self), viewDidChangeEffectiveAppearance] };
            self.colorear();
        }

        #[unsafe(method(keyDown:))]
        fn tecla(&self, e: &NSEvent) {
            if !self.atender(e) {
                let _: () = unsafe { msg_send![super(self), keyDown: e] };
            }
        }

        // --- Lo que piden los menús ---

        #[unsafe(method(copy:))]
        fn copiar(&self, _: Option<&AnyObject>) {
            if con(self.ivars().id, |l| l.copiar()) == Some(false) {
                app::decir(self.ivars().id, textos::no_copiable());
            }
        }

        #[unsafe(method(selectAll:))]
        fn elegir_todo(&self, _: Option<&AnyObject>) {
            con(self.ivars().id, |l| l.seleccionar_todo());
        }

        #[unsafe(method(validateMenuItem:))]
        fn se_puede(&self, r: &NSMenuItem) -> bool {
            let copiar = r.action() == Some(objc2::sel!(copy:));
            ver(self.ivars().id, |l| if copiar { l.hay_seleccion() } else { l.hay_documento() }) == Some(true)
        }

        // --- Soltar un documento encima ---

        #[unsafe(method(draggingEntered:))]
        fn traen_algo(&self, que: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            if archivo(que).is_some() { NSDragOperation::Copy } else { NSDragOperation::None }
        }

        #[unsafe(method(performDragOperation:))]
        fn soltaron(&self, que: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let url = archivo(que);
            if let Some(u) = &url {
                #[allow(deprecated)] // La que la reemplaza existe recién desde macOS 14.
                NSApplication::sharedApplication(self.mtm()).activateIgnoringOtherApps(true);
                app::abrir(self.mtm(), u);
            }
            url.is_some()
        }
    }
);

/// El primero de los archivos que están arrastrando.
fn archivo(que: &ProtocolObject<dyn NSDraggingInfo>) -> Option<Retained<NSURL>> {
    let texto = que.draggingPasteboard().stringForType(unsafe { NSPasteboardTypeFileURL })?;
    // Viene como un número de archivo: hay que pedir la ruta.
    NSURL::URLWithString(&texto)?.filePathURL()
}

impl Contenido {
    pub fn nuevo(id: Id, hilo: MainThreadMarker) -> Retained<Self> {
        let rotulo = || {
            let r = NSTextField::labelWithString(&NSString::new(), hilo);
            r.setDrawsBackground(true);
            r.setHidden(true);
            r
        };
        let este = Self::alloc(hilo).set_ivars(Partes { id, franja: rotulo(), destino: rotulo() });
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        let v = este.ivars();
        let gris = NSColor::windowBackgroundColor();
        v.destino.setBackgroundColor(Some(&gris));
        v.destino.setTextColor(Some(&NSColor::secondaryLabelColor()));
        v.destino.setFont(Some(&NSFont::systemFontOfSize(NSFont::smallSystemFontSize())));
        v.destino.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
        este
    }

    /// En ese orden, de atrás hacia adelante.
    pub fn llenar(&self, partes: &[&NSView]) {
        for p in partes {
            self.addSubview(p);
        }
        self.addSubview(&self.ivars().franja);
        self.addSubview(&self.ivars().destino);
    }

    pub fn marco(&self) -> Marco {
        let k = self.window().map_or(1.0, |v| v.backingScaleFactor());
        marco(self.frame().size, k)
    }

    fn medir(&self) {
        if self.window().is_some() {
            con(self.ivars().id, |l| l.medir(self.marco()));
        }
    }

    /// Pone cada cosa en su lugar.
    pub fn acomodar(&self) {
        let NSSize { width: ancho, height: alto } = self.frame().size;
        let k = self.window().map_or(1.0, |v| v.backingScaleFactor());
        let Some((bordes, estado)) = ver(self.ivars().id, |l| (l.bordes(), l.estado())) else {
            return;
        };
        let (indice, franja) = (bordes.0 as f64 / k, bordes.1 as f64 / k);
        let rect = |x, y, w, h| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        let v = self.ivars();
        v.franja.setHidden(!estado.firmado);
        // El rótulo no centra a lo alto: el aire va adentro del texto.
        v.franja.setFrame(rect(0.0, alto - franja, ancho, franja));
        app::partes(self.ivars().id, |p| {
            let pagina = rect(indice, 0.0, (ancho - indice).max(1.0), (alto - franja).max(1.0));
            let cambia = p.hoja.frame() != pagina;
            p.hoja.setFrame(pagina);
            p.cartel.colocar(pagina);
            p.arbol.colocar(rect(0.0, 0.0, indice, (alto - franja).max(1.0)));
            if cambia {
                p.hoja.sincronizar();
            }
        });
    }

    pub fn colorear(&self) {
        let oscuro = tema::es_oscuro(self);
        let [fondo, texto, detalle] = tema::franja(oscuro).map(tema::color);
        let v = self.ivars();
        v.franja.setBackgroundColor(Some(&fondo));
        let (letra, chica) = (NSFont::boldSystemFontOfSize(13.0), NSFont::systemFontOfSize(12.0));
        let parrafo = NSMutableParagraphStyle::new();
        parrafo.setFirstLineHeadIndent(16.0);
        parrafo.setMinimumLineHeight(26.0);
        let t = NSMutableAttributedString::new();
        for (que, color, letra) in [
            (textos::firmado().to_string(), &texto, &letra),
            (format!("   {}", textos::sin_comprobar()), &detalle, &chica),
        ] {
            let nombres = unsafe {
                [NSForegroundColorAttributeName, NSFontAttributeName, NSParagraphStyleAttributeName]
            };
            let como = NSDictionary::<NSString, AnyObject>::from_slices(
                &nombres,
                &[color.as_ref(), letra.as_ref(), parrafo.as_ref()],
            );
            let parte = unsafe {
                NSAttributedString::new_with_attributes(&NSString::from_str(&que), &como)
            };
            t.appendAttributedString(&parte);
        }
        v.franja.setAttributedStringValue(&t);
        app::partes(self.ivars().id, |p| {
            p.hoja.colorear(oscuro);
            p.cartel.colorear(oscuro);
        });
    }

    /// Como en los navegadores: en la esquina de abajo, mientras el ratón está encima.
    pub fn decir_destino(&self, d: Option<&Destino>) {
        let rotulo = &self.ivars().destino;
        rotulo.setHidden(d.is_none());
        let Some(d) = d else { return };
        let texto = match d {
            Destino::Web(w) => format!(" {w} "),
            Destino::Pagina { numero, .. } => format!(" {} ", textos::ir_a_pagina(numero + 1)),
        };
        rotulo.setStringValue(&NSString::from_str(&texto));
        rotulo.sizeToFit();
        let x = app::partes(self.ivars().id, |p| p.hoja.frame().origin.x).unwrap_or_default();
        let mut r = rotulo.frame();
        r.origin = NSPoint::new(x, 0.0);
        r.size.width = r.size.width.min((self.frame().size.width - x) * 0.7);
        rotulo.setFrame(r);
    }
}

pub fn marco(puntos: NSSize, k: f64) -> Marco {
    let px = |v: f64| (v * k).round().max(0.0) as u32;
    let area = Area { ancho: px(puntos.width), alto: px(puntos.height), ppp: px(96.0) };
    Marco { area, franja: px(FRANJA) }
}

/// Las teclas de moverse, sin ⌘, van a la hoja sin pasar por los menús. macOS busca ahí si alguna es un atajo, y la
/// primera vez carga el menú Servicios: Pidi se quedaba quieto hasta unos segundos.
pub fn atajar_teclas(hilo: MainThreadMarker) {
    let atajar = RcBlock::new(move |e: NonNull<NSEvent>| {
        let evento = unsafe { e.as_ref() };
        let de_moverse = matches!(
            evento.keyCode(),
            INICIO | RE_PAG | FIN | AV_PAG | IZQUIERDA | DERECHA | ABAJO | ARRIBA
        );
        let hoja = || evento.window(hilo)?.firstResponder()?.downcast::<Contenido>().ok();
        let hecho = de_moverse && hoja().is_some_and(|h| h.atender(evento));
        if hecho { null_mut() } else { e.as_ptr() }
    });
    let vigia = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &atajar)
    };
    // Dura lo mismo que la app.
    std::mem::forget(vigia);
}

impl Contenido {
    /// Devuelve si esa tecla hace algo. Las que van con ⌘ son de los menús.
    fn atender(&self, e: &NSEvent) -> bool {
        const RETORNO: u16 = 36;
        const ESPACIO: u16 = 49;
        const ESC: u16 = 53;
        const RETORNO_DE_NUMEROS: u16 = 76;
        const F3: u16 = 99;
        let m = e.modifierFlags();
        if m.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control) {
            return false;
        }
        let mayus = m.contains(NSEventModifierFlags::Shift);
        let paso = match e.keyCode() {
            RETORNO | RETORNO_DE_NUMEROS
                if ver(self.ivars().id, |l| l.en_bienvenida()) == Some(true) =>
            {
                app::elegir(self.mtm());
                return true;
            }
            ESC => return con(self.ivars().id, |l| l.soltar_seleccion()) == Some(true),
            F3 => return con(self.ivars().id, |l| l.otro_hallazgo(!mayus)).is_some(),
            ESPACIO if mayus => Paso::PantallaArriba,
            ESPACIO | AV_PAG => Paso::PantallaAbajo,
            RE_PAG => Paso::PantallaArriba,
            INICIO => Paso::Primera,
            FIN => Paso::Ultima,
            IZQUIERDA => Paso::Izquierda,
            DERECHA => Paso::Derecha,
            ABAJO => Paso::Bajar,
            ARRIBA => Paso::Subir,
            _ => {
                // Por letra y no por lugar, para que valga en cualquier distribución de teclado.
                let texto = e.charactersIgnoringModifiers().map(|t| t.to_string().to_uppercase());
                let Some(&[letra]) = texto.as_ref().map(|t| t.as_bytes()) else { return false };
                let letras = textos::letras();
                match letra {
                    b'+' | b'=' => Paso::Acercar,
                    b'-' => Paso::Alejar,
                    b'0' => Paso::Pagina,
                    b'1' => Paso::TamanoReal,
                    b'2' => Paso::Ancho,
                    b'P' => {
                        crate::imprimir::imprimir(self.ivars().id);
                        return true;
                    }
                    l if l == letras.buscar => {
                        app::partes(self.ivars().id, |p| p.barra.empezar_a_buscar());
                        return true;
                    }
                    l if l == letras.marcadores => {
                        app::alternar_indice(self.ivars().id);
                        return true;
                    }
                    _ => return false,
                }
            }
        };
        con(self.ivars().id, |l| l.hacer(paso)).is_some()
    }
}
