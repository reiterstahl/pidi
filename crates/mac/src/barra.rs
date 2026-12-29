//! La barra de herramientas, con los controles de macOS.

use crate::app::{self, Id, con, ver};
use crate::menu::etiqueta;
use crate::textos;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::lector::{Estado, Paso};
use std::cell::RefCell;

const ABRIR: &str = "abrir";
const MARCADORES: &str = "marcadores";
const ANTERIOR: &str = "anterior";
const PAGINA: &str = "pagina";
const SIGUIENTE: &str = "siguiente";
const ALEJAR: &str = "alejar";
const ZOOM: &str = "zoom";
const ACERCAR: &str = "acercar";
const ANCHO: &str = "ancho";
const ENTERA: &str = "entera";
const BUSCAR: &str = "buscar";
const CUENTA: &str = "cuenta";
const PREVIO: &str = "previo";
const PROXIMO: &str = "proximo";
/// Aparecen al buscar, en ese orden y antes del campo.
const DE_BUSCAR: [&str; 3] = [CUENTA, PREVIO, PROXIMO];

const ALTO: f64 = 24.0;

pub struct Partes {
    id: Id,
    barra: Retained<NSToolbar>,
    numero: Retained<NSTextField>,
    de_cuantas: Retained<NSTextField>,
    zoom: Retained<NSTextField>,
    cuenta: Retained<NSTextField>,
    campo: Retained<NSSearchToolbarItem>,
    /// Lo último que se mostró.
    estado: RefCell<Estado>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Partes]
    pub struct Barra;

    unsafe impl NSObjectProtocol for Barra {}

    unsafe impl NSToolbarDelegate for Barra {
        #[unsafe(method_id(toolbar:itemForItemIdentifier:willBeInsertedIntoToolbar:))]
        fn boton(
            &self,
            _: &NSToolbar,
            cual: &NSToolbarItemIdentifier,
            _: bool,
        ) -> Option<Retained<NSToolbarItem>> {
            self.crear(&cual.to_string())
        }

        #[unsafe(method_id(toolbarDefaultItemIdentifiers:))]
        fn de_fabrica(&self, _: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            self.orden(&[])
        }

        #[unsafe(method_id(toolbarAllowedItemIdentifiers:))]
        fn permitidos(&self, _: &NSToolbar) -> Retained<NSArray<NSToolbarItemIdentifier>> {
            self.orden(&DE_BUSCAR)
        }
    }

    unsafe impl NSControlTextEditingDelegate for Barra {
        /// Lo que se escribe para buscar se busca enseguida.
        #[unsafe(method(controlTextDidChange:))]
        fn cambio(&self, n: &NSNotification) {
            if es(n.object().as_deref(), &self.ivars().campo.searchField()) {
                self.buscar();
            }
        }

        #[unsafe(method(control:textView:doCommandBySelector:))]
        fn tecla(&self, control: &NSControl, _: &NSTextView, que: Sel) -> bool {
            self.orden_de_teclado(control, que)
        }
    }

    unsafe impl NSTextFieldDelegate for Barra {}
    unsafe impl NSSearchFieldDelegate for Barra {}
);

fn es(a: Option<&AnyObject>, b: &AnyObject) -> bool {
    a.is_some_and(|a| std::ptr::eq(a, b))
}

fn rotulo(hilo: MainThreadMarker, alineado: NSTextAlignment) -> Retained<NSTextField> {
    let r = NSTextField::labelWithString(&NSString::new(), hilo);
    // Con las cifras del mismo ancho, lo de al lado no baila.
    let letra = NSFont::monospacedDigitSystemFontOfSize_weight(NSFont::systemFontSize(), unsafe {
        NSFontWeightRegular
    });
    r.setFont(Some(&letra));
    r.setTextColor(Some(&NSColor::secondaryLabelColor()));
    r.setAlignment(alineado);
    r
}

/// Un lugar de ancho fijo para lo que no es un botón.
fn caja(
    hilo: MainThreadMarker,
    ancho: f64,
    dentro: &[(&NSView, f64, f64, f64)],
) -> Retained<NSView> {
    let caja = NSView::new(hilo);
    caja.setTranslatesAutoresizingMaskIntoConstraints(false);
    caja.widthAnchor().constraintEqualToConstant(ancho).setActive(true);
    caja.heightAnchor().constraintEqualToConstant(ALTO).setActive(true);
    for &(v, x, w, h) in dentro {
        let y = ((ALTO - h) / 2.0).round();
        v.setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
        caja.addSubview(v);
    }
    caja
}

impl Barra {
    pub fn nueva(id: Id, hilo: MainThreadMarker) -> Retained<Self> {
        let barra =
            NSToolbar::initWithIdentifier(NSToolbar::alloc(hilo), ns_string!("pidi.principal"));
        barra.setDisplayMode(NSToolbarDisplayMode::IconOnly);
        barra.setAllowsUserCustomization(false);
        let numero = NSTextField::textFieldWithString(&NSString::new(), hilo);
        numero.setAlignment(NSTextAlignment::Right);
        numero.setAccessibilityLabel(Some(&NSString::from_str(textos::pagina_actual())));
        let campo = NSSearchToolbarItem::initWithItemIdentifier(
            NSSearchToolbarItem::alloc(hilo),
            &NSString::from_str(BUSCAR),
        );
        campo.setPreferredWidthForSearchField(190.0);
        let buscar = NSString::from_str(textos::botones().buscar.1);
        campo.setLabel(&buscar);
        campo.searchField().setPlaceholderString(Some(&buscar));
        let este = Self::alloc(hilo).set_ivars(Partes {
            id,
            barra: barra.clone(),
            numero,
            de_cuantas: rotulo(hilo, NSTextAlignment::Left),
            zoom: rotulo(hilo, NSTextAlignment::Center),
            cuenta: rotulo(hilo, NSTextAlignment::Right),
            campo,
            estado: RefCell::default(),
        });
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        let v = este.ivars();
        unsafe {
            v.numero.setDelegate(Some(ProtocolObject::from_ref(&*este)));
            v.campo.searchField().setDelegate(Some(ProtocolObject::from_ref(&*este)));
        }
        barra.setDelegate(Some(ProtocolObject::from_ref(&*este)));
        este
    }

    pub fn poner(&self, ventana: &NSWindow) {
        ventana.setToolbarStyle(NSWindowToolbarStyle::Unified);
        ventana.setToolbar(Some(&self.ivars().barra));
    }

    fn orden(&self, tambien: &[&str]) -> Retained<NSArray<NSToolbarItemIdentifier>> {
        let (hueco, resorte) =
            unsafe { (NSToolbarSpaceItemIdentifier, NSToolbarFlexibleSpaceItemIdentifier) };
        let grupos: [&[&str]; 5] = [
            &[MARCADORES, ABRIR],
            &[ANTERIOR, PAGINA, SIGUIENTE],
            &[ALEJAR, ZOOM, ACERCAR],
            &[ANCHO, ENTERA],
            &[BUSCAR],
        ];
        let mut todos: Vec<Retained<NSString>> = vec![];
        for (i, g) in grupos.iter().enumerate() {
            if i > 0 {
                let entre = if i == grupos.len() - 1 { resorte } else { hueco };
                todos.push(entre.copy());
            }
            todos.extend(g.iter().map(|s| NSString::from_str(s)));
        }
        todos.extend(tambien.iter().map(|s| NSString::from_str(s)));
        NSArray::from_retained_slice(&todos)
    }

    fn crear(&self, cual: &str) -> Option<Retained<NSToolbarItem>> {
        let (hilo, b, v) = (self.mtm(), textos::botones(), self.ivars());
        if cual == BUSCAR {
            return Some(Retained::into_super(v.campo.clone()));
        }
        let item = NSToolbarItem::initWithItemIdentifier(
            NSToolbarItem::alloc(hilo),
            &NSString::from_str(cual),
        );
        if DE_BUSCAR.contains(&cual) {
            // Si la ventana es angosta, que se escondan los demás.
            item.setVisibilityPriority(NSToolbarItemVisibilityPriorityHigh);
        }
        let paso = |p| (sel!(pidiPaso:), etiqueta(p));
        let (simbolo, nombre, (accion, tag)) = match cual {
            ABRIR => ("folder", b.abrir.0, (sel!(pidiAbrir:), 0)),
            MARCADORES => ("sidebar.left", b.marcadores.0, (sel!(pidiMarcadores:), 0)),
            ANTERIOR => ("chevron.left", b.anterior, paso(Paso::Anterior)),
            SIGUIENTE => ("chevron.right", b.siguiente, paso(Paso::Siguiente)),
            ALEJAR => ("minus.magnifyingglass", b.alejar, paso(Paso::Alejar)),
            ACERCAR => ("plus.magnifyingglass", b.acercar, paso(Paso::Acercar)),
            ANCHO => ("arrow.left.and.right", b.ancho.0, paso(Paso::Ancho)),
            ENTERA => ("doc", b.pagina.0, paso(Paso::Pagina)),
            PREVIO => ("chevron.up", b.resultado_anterior, (sel!(pidiHallazgo:), 0)),
            PROXIMO => ("chevron.down", b.resultado_siguiente, (sel!(pidiHallazgo:), 1)),
            PAGINA | ZOOM | CUENTA => {
                let (nombre, vista) = match cual {
                    PAGINA => {
                        let (n, d): (&NSView, &NSView) = (&v.numero, &v.de_cuantas);
                        let dentro = [(n, 0.0, 46.0, 22.0), (d, 50.0, 58.0, 17.0)];
                        (textos::pagina_actual(), caja(hilo, 108.0, &dentro))
                    }
                    ZOOM => ("Zoom", caja(hilo, 50.0, &[(&v.zoom, 0.0, 50.0, 17.0)])),
                    _ => (b.buscar.1, caja(hilo, 104.0, &[(&v.cuenta, 0.0, 104.0, 17.0)])),
                };
                item.setLabel(&NSString::from_str(nombre));
                item.setView(Some(&vista));
                return Some(item);
            }
            _ => return None,
        };
        let nombre = NSString::from_str(nombre);
        item.setImage(
            NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str(simbolo),
                Some(&nombre),
            )
            .as_deref(),
        );
        item.setLabel(&nombre);
        item.setToolTip(Some(&nombre));
        item.setBordered(true);
        item.setTag(tag);
        // Sin destinatario fijo: le llega al de su ventana.
        unsafe { item.setAction(Some(accion)) };
        Some(item)
    }

    pub fn mostrar(&self, e: &Estado) {
        let v = self.ivars();
        let antes = v.estado.replace(*e);
        if antes == *e {
            return;
        }
        let texto = |t: Option<String>| NSString::from_str(&t.unwrap_or_default());
        if v.numero.currentEditor().is_none() {
            self.escribir_numero();
        }
        v.numero.setEnabled(e.paginas > 0);
        v.de_cuantas.setStringValue(&texto((e.paginas > 0).then(|| textos::de_cuantas(e.paginas))));
        v.zoom.setStringValue(&texto(e.zoom.map(|z| format!("{z} %"))));
        v.campo.searchField().setEnabled(e.paginas > 0);
        v.campo.setEnabled(e.paginas > 0);
        v.barra.validateVisibleItems();
    }

    fn escribir_numero(&self) {
        let v = self.ivars();
        let n = v.estado.borrow().pagina;
        let n = if n > 0 { n.to_string() } else { String::new() };
        v.numero.setStringValue(&NSString::from_str(&n));
    }

    /// Enter y Escape en los campos. Las demás las atiende macOS.
    fn orden_de_teclado(&self, control: &NSControl, que: Sel) -> bool {
        let v = self.ivars();
        let (entrar, salir) = (que == sel!(insertNewline:), que == sel!(cancelOperation:));
        if !entrar && !salir {
            return false;
        }
        if es(Some(control), &v.numero) {
            let n: Option<usize> = v.numero.stringValue().to_string().trim().parse().ok();
            if let Some(n) = n.filter(|_| entrar) {
                con(self.ivars().id, |l| l.saltar(n));
            }
            self.escribir_numero();
            app::al_teclado(self.ivars().id);
        } else if entrar {
            let mayus = NSEvent::modifierFlags_class().contains(NSEventModifierFlags::Shift);
            con(self.ivars().id, |l| l.otro_hallazgo(!mayus));
        } else {
            self.dejar_de_buscar();
        }
        true
    }

    // --- Ir y buscar -----------------------------------------------------------------------------

    pub fn escribir_pagina(&self) {
        let v = self.ivars();
        app::partes(v.id, |p| p.hoja.retener_teclado(false));
        if let Some(ventana) = v.numero.window() {
            ventana.makeFirstResponder(Some(&v.numero));
        }
    }

    /// Lleva el teclado al campo, con lo elegido o lo último que se buscó.
    pub fn empezar_a_buscar(&self) {
        let campo = self.ivars().campo.searchField();
        app::partes(self.ivars().id, |p| p.hoja.retener_teclado(false));
        let que = ver(self.ivars().id, |l| l.para_buscar()).unwrap_or_default();
        self.ivars().campo.beginSearchInteraction();
        if !que.is_empty() {
            campo.setStringValue(&NSString::from_str(&que));
            self.buscar();
        }
        unsafe { campo.selectText(None) };
    }

    fn buscar(&self) {
        let que = self.ivars().campo.searchField().stringValue().to_string();
        con(self.ivars().id, |l| if que.is_empty() { l.dejar_de_buscar() } else { l.buscar(que) });
    }

    fn dejar_de_buscar(&self) {
        let campo = self.ivars().campo.clone();
        campo.searchField().setStringValue(&NSString::new());
        campo.endSearchInteraction();
        con(self.ivars().id, |l| l.dejar_de_buscar());
        app::al_teclado(self.ivars().id);
        // En una ventana angosta, macOS 15 termina de abrir el campo recién cuando se lo cierra, y vuelve a poner ahí
        // el cursor (`_postProcessForBeginningSearchInteraction`). No hay cómo cancelarlo.
        app::partes(self.ivars().id, |p| p.hoja.retener_teclado(true));
    }

    pub fn contar(&self, cuenta: &str) {
        let v = self.ivars();
        v.cuenta.setStringValue(&NSString::from_str(cuenta));
        let es = |i: &NSToolbarItem, cual: &[&str]| {
            cual.contains(&i.itemIdentifier().to_string().as_str())
        };
        let items = v.barra.items();
        let estan = items.iter().any(|i| es(&i, &DE_BUSCAR));
        if !cuenta.is_empty() && !estan {
            let campo = items.iter().position(|i| es(&i, &[BUSCAR])).unwrap_or(items.len());
            for (i, cual) in DE_BUSCAR.iter().enumerate() {
                let cual = NSString::from_str(cual);
                v.barra.insertItemWithItemIdentifier_atIndex(&cual, (campo + i) as isize);
            }
        } else if cuenta.is_empty() && estan {
            for (i, item) in items.iter().enumerate().collect::<Vec<_>>().into_iter().rev() {
                if es(&item, &DE_BUSCAR) {
                    v.barra.removeItemAtIndex(i as isize);
                }
            }
        }
    }
}
