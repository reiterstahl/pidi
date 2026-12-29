//! El índice del documento, con la lista en árbol de macOS.

use crate::app::{Id, con};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::indice::{Indice, Marcador};
use std::cell::{Cell, RefCell};

#[derive(Default)]
struct Datos {
    indice: Indice,
    /// La lista reconoce a cada uno por su objeto: tienen que ser siempre los mismos.
    objetos: Vec<Retained<NSNumber>>,
    raices: Vec<usize>,
    adentro: Vec<Vec<usize>>,
}

impl Datos {
    fn nuevos(marcadores: Vec<Marcador>) -> Self {
        let objetos = (0..marcadores.len()).map(NSNumber::new_usize).collect();
        let (mut raices, mut adentro) = (vec![], vec![vec![]; marcadores.len()]);
        let mut camino: Vec<usize> = vec![];
        for (i, m) in marcadores.iter().enumerate() {
            while camino.last().is_some_and(|&p| marcadores[p].nivel >= m.nivel) {
                camino.pop();
            }
            camino.last().map_or(&mut raices, |&p| &mut adentro[p]).push(i);
            camino.push(i);
        }
        Self { indice: Indice::nuevo(marcadores), objetos, raices, adentro }
    }

    fn hijos(&self, de: Option<usize>) -> &[usize] {
        de.map_or(&self.raices, |i| &self.adentro[i])
    }
}

pub struct Partes {
    id: Id,
    fondo: Retained<NSVisualEffectView>,
    marco: Retained<NSScrollView>,
    lista: Retained<NSOutlineView>,
    datos: RefCell<Datos>,
    /// Lo está cambiando Pidi, y no la persona.
    solo: Cell<bool>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Partes]
    pub struct Arbol;

    unsafe impl NSObjectProtocol for Arbol {}
    unsafe impl NSControlTextEditingDelegate for Arbol {}

    unsafe impl NSOutlineViewDataSource for Arbol {
        #[unsafe(method(outlineView:numberOfChildrenOfItem:))]
        fn cuantos(&self, _: &NSOutlineView, de: Option<&AnyObject>) -> isize {
            self.ivars().datos.borrow().hijos(de.and_then(cual)).len() as isize
        }

        #[unsafe(method_id(outlineView:child:ofItem:))]
        fn hijo(&self, _: &NSOutlineView, n: isize, de: Option<&AnyObject>) -> Retained<AnyObject> {
            let d = self.ivars().datos.borrow();
            let i = d.hijos(de.and_then(cual))[n as usize];
            Retained::into_super(Retained::into_super(Retained::into_super(d.objetos[i].clone())))
        }

        #[unsafe(method(outlineView:isItemExpandable:))]
        fn se_abre(&self, _: &NSOutlineView, que: &AnyObject) -> bool {
            cual(que).is_some_and(|i| !self.ivars().datos.borrow().adentro[i].is_empty())
        }
    }

    unsafe impl NSOutlineViewDelegate for Arbol {
        #[unsafe(method_id(outlineView:viewForTableColumn:item:))]
        fn renglon(
            &self,
            _: &NSOutlineView,
            _: Option<&NSTableColumn>,
            que: &AnyObject,
        ) -> Option<Retained<NSView>> {
            cual(que).and_then(|i| self.crear_renglon(i))
        }

        /// Los que llevarían afuera del documento no hacen nada.
        #[unsafe(method(outlineView:shouldSelectItem:))]
        fn se_elige(&self, _: &NSOutlineView, que: &AnyObject) -> bool {
            let d = self.ivars().datos.borrow();
            cual(que).and_then(|i| d.indice.marcador(i)).is_some_and(|m| m.meta.is_some())
        }

        #[unsafe(method(outlineViewSelectionDidChange:))]
        fn eligio(&self, _: &NSNotification) {
            self.ir(self.ivars().lista.selectedRow());
        }

        #[unsafe(method(outlineViewItemDidExpand:))]
        fn abrio(&self, n: &NSNotification) {
            self.anotar(n, true);
        }

        #[unsafe(method(outlineViewItemDidCollapse:))]
        fn cerro(&self, n: &NSNotification) {
            self.anotar(n, false);
        }
    }

    impl Arbol {
        /// Un clic en el que ya estaba elegido también lleva.
        #[unsafe(method(clic:))]
        fn clic(&self, _: Option<&AnyObject>) {
            let lista = &self.ivars().lista;
            if lista.clickedRow() == lista.selectedRow() {
                self.ir(lista.clickedRow());
            }
        }
    }
);

fn cual(que: &AnyObject) -> Option<usize> {
    que.downcast_ref::<NSNumber>().map(|n| n.as_usize())
}

impl Arbol {
    pub fn nuevo(id: Id, hilo: MainThreadMarker) -> Retained<Self> {
        let lista = NSOutlineView::new(hilo);
        let columna =
            NSTableColumn::initWithIdentifier(NSTableColumn::alloc(hilo), ns_string!("titulo"));
        columna.setResizingMask(NSTableColumnResizingOptions::AutoresizingMask);
        lista.addTableColumn(&columna);
        unsafe { lista.setOutlineTableColumn(Some(&columna)) };
        lista.setHeaderView(None);
        lista.setStyle(NSTableViewStyle::SourceList);
        lista.setRowHeight(26.0);
        // Las letras son atajos de Pidi.
        lista.setAllowsTypeSelect(false);
        let marco = NSScrollView::new(hilo);
        marco.setDocumentView(Some(&lista));
        marco.setHasVerticalScroller(true);
        marco.setDrawsBackground(false);
        let fondo = NSVisualEffectView::new(hilo);
        fondo.setMaterial(NSVisualEffectMaterial::Sidebar);
        fondo.addSubview(&marco);
        fondo.setHidden(true);
        let este = Self::alloc(hilo).set_ivars(Partes {
            id,
            fondo,
            marco,
            lista,
            datos: RefCell::default(),
            solo: Cell::new(false),
        });
        let este: Retained<Self> = unsafe { msg_send![super(este), init] };
        let v = este.ivars();
        unsafe {
            v.lista.setDataSource(Some(ProtocolObject::from_ref(&*este)));
            v.lista.setDelegate(Some(ProtocolObject::from_ref(&*este)));
            v.lista.setTarget(Some(&este));
            v.lista.setAction(Some(sel!(clic:)));
        }
        este
    }

    pub fn vista(&self) -> &NSView {
        &self.ivars().fondo
    }

    pub fn colocar(&self, r: NSRect) {
        let v = self.ivars();
        let hay = r.size.width >= 1.0;
        if !hay && !v.fondo.isHidden() {
            // Con el teclado en la lista escondida no se movería la página.
            crate::app::partes(self.ivars().id, |p| {
                let en_lista = p.ventana.firstResponder().is_some_and(|f| {
                    std::ptr::addr_eq(Retained::as_ptr(&f), Retained::as_ptr(&v.lista))
                });
                if en_lista {
                    p.ventana.makeFirstResponder(Some(&p.hoja));
                }
            });
        }
        v.fondo.setHidden(!hay);
        if hay && v.fondo.frame() != r {
            v.fondo.setFrame(r);
            v.marco.setFrame(NSRect::new(NSPoint::ZERO, r.size));
            v.lista.sizeLastColumnToFit();
        }
    }

    /// Los del documento que se abrió.
    pub fn poner(&self, marcadores: Vec<Marcador>) {
        let v = self.ivars();
        let datos = Datos::nuevos(marcadores);
        v.solo.set(true);
        v.datos.replace(datos);
        v.lista.reloadData();
        let abiertos: Vec<_> = {
            let d = v.datos.borrow();
            let abierto = |i: &usize| d.indice.marcador(*i).is_some_and(|m| m.abierto);
            (0..d.objetos.len()).filter(abierto).map(|i| d.objetos[i].clone()).collect()
        };
        for o in abiertos {
            unsafe { v.lista.expandItem(Some(&o)) };
        }
        v.solo.set(false);
    }

    fn anotar(&self, n: &NSNotification, si: bool) {
        let que = n.userInfo().and_then(|d| d.objectForKey(ns_string!("NSObject")));
        if let Some(i) = que.as_deref().and_then(cual) {
            self.ivars().datos.borrow_mut().indice.abrir(i, si);
        }
    }

    fn en_renglon(&self, n: isize) -> Option<usize> {
        self.ivars().lista.itemAtRow(n).as_deref().and_then(cual)
    }

    fn ir(&self, renglon: isize) {
        let v = self.ivars();
        if v.solo.get() || renglon < 0 {
            return;
        }
        let i = self.en_renglon(renglon);
        let meta = i.and_then(|i| v.datos.borrow().indice.marcador(i)?.meta);
        if let Some(m) = meta {
            con(self.ivars().id, |l| l.ir_al_marcador(m));
        }
    }

    /// Señala la parte que se está leyendo. No abre ni cierra nada.
    pub fn seguir(&self, pagina: usize, y: f32) {
        let v = self.ivars();
        let objeto = {
            let d = v.datos.borrow();
            d.indice.en(pagina, y).map(|i| d.objetos[d.indice.el_que_se_ve(i)].clone())
        };
        v.solo.set(true);
        let fila = objeto.map_or(-1, |o| unsafe { v.lista.rowForItem(Some(&o)) });
        if fila < 0 {
            unsafe { v.lista.deselectAll(None) };
        } else if fila != v.lista.selectedRow() {
            let cuales = NSIndexSet::indexSetWithIndex(fila as usize);
            v.lista.selectRowIndexes_byExtendingSelection(&cuales, false);
            v.lista.scrollRowToVisible(fila);
        }
        v.solo.set(false);
    }

    fn crear_renglon(&self, i: usize) -> Option<Retained<NSView>> {
        let hilo = self.mtm();
        let d = self.ivars().datos.borrow();
        let m = d.indice.marcador(i)?;
        let titulo = if m.titulo.is_empty() { crate::textos::sin_titulo() } else { &m.titulo };
        let titulo = NSString::from_str(titulo);
        let celda = NSTableCellView::new(hilo);
        let r = NSTextField::labelWithString(&titulo, hilo);
        r.setLineBreakMode(NSLineBreakMode::ByTruncatingTail);
        r.setTranslatesAutoresizingMaskIntoConstraints(false);
        if m.meta.is_none() {
            r.setTextColor(Some(&NSColor::tertiaryLabelColor()));
        }
        celda.addSubview(&r);
        // Si no entra, entero al pasar el ratón.
        celda.setToolTip(Some(&titulo));
        for c in [
            r.leadingAnchor().constraintEqualToAnchor(&celda.leadingAnchor()),
            r.trailingAnchor().constraintEqualToAnchor(&celda.trailingAnchor()),
            r.centerYAnchor().constraintEqualToAnchor(&celda.centerYAnchor()),
        ] {
            c.setActive(true);
        }
        unsafe { celda.setTextField(Some(&r)) };
        Some(Retained::into_super(celda))
    }
}
