//! Imprimir: lo hace PDFKit, que es parte de macOS y solo se carga cuando se pide.

use crate::app::{self, Id, ver};
use crate::textos;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2_app_kit::*;
use objc2_foundation::*;
use pidi_nucleo::complemento::Edicion;
use pidi_nucleo::lector::ParaImprimir;

pub fn imprimir(id: Id) {
    let que = match ver(id, |l| l.para_imprimir()).flatten() {
        None => return,
        Some(Err(())) => return app::decir(id, textos::no_imprimible()),
        Some(Ok(que)) => que,
    };
    // Se imprime lo que se leyó.
    let ahora = std::fs::metadata(&que.documento.ruta).map(|m| Edicion::de(&m));
    if ahora.ok() != Some(que.edicion) {
        return app::decir(id, textos::cambio_al_imprimir());
    }
    let Some(trabajo) = preparar(&que) else { return app::decir(id, textos::no_se_imprimio()) };
    trabajo.setJobTitle(Some(&NSString::from_str(&que.nombre)));
    let Some(ventana) = app::partes(id, |p| p.ventana.clone()) else { return };
    unsafe {
        trabajo.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
            &ventana,
            None,
            None,
            std::ptr::null_mut(),
        );
    }
}

fn preparar(que: &ParaImprimir) -> Option<Retained<NSPrintOperation>> {
    /// A su tamaño, y si no entra completa, más chica.
    const ACHICAR_SI_NO_ENTRA: isize = 2;
    let ruta = ns_string!("/System/Library/Frameworks/PDFKit.framework");
    if !unsafe { NSBundle::bundleWithPath(ruta)?.load() } {
        return None;
    }
    let clase = AnyClass::get(c"PDFDocument")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(que.documento.ruta.to_str()?));
    unsafe {
        let doc: Allocated<AnyObject> = msg_send![clase, alloc];
        let doc: Option<Retained<AnyObject>> = msg_send![doc, initWithURL: &*url];
        let doc = doc?;
        if let Some(clave) = &que.documento.clave {
            let _: bool = msg_send![&*doc, unlockWithPassword: &*NSString::from_str(clave)];
        }
        let como = NSPrintInfo::sharedPrintInfo();
        msg_send![
            &*doc,
            printOperationForPrintInfo: &*como,
            scalingMode: ACHICAR_SI_NO_ENTRA,
            autoRotate: true,
        ]
    }
}
