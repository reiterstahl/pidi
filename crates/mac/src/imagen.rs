use objc2_core_foundation::CFRetained;
use objc2_core_graphics::*;
use std::ffi::c_void;
use std::ptr::{NonNull, null};
use std::sync::Arc;

/// Píxeles BGRX para Core Animation, sin copiarlos: `dueno` vive hasta que macOS la suelta.
pub fn crear<T: Send + Sync + 'static>(
    dueno: Arc<T>,
    (ancho, alto): (usize, usize),
    pixeles: fn(&T) -> &[u8],
) -> Option<CFRetained<CGImage>> {
    let (datos, bytes) = {
        let p = pixeles(&dueno);
        (p.as_ptr(), p.len())
    };
    if bytes < ancho * alto * 4 {
        return None;
    }
    let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let info = Arc::into_raw(dueno).cast_mut();
    // SAFETY: los píxeles son de `dueno`, que recupera `soltar`.
    let proveedor =
        unsafe { CGDataProvider::with_data(info.cast(), datos.cast(), bytes, Some(soltar::<T>)) }?;
    let formato =
        CGBitmapInfo(CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    unsafe {
        CGImage::new(
            ancho,
            alto,
            8,
            32,
            ancho * 4,
            Some(&srgb),
            formato,
            Some(&proveedor),
            null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

unsafe extern "C-unwind" fn soltar<T>(info: *mut c_void, _: NonNull<c_void>, _: usize) {
    drop(unsafe { Arc::from_raw(info.cast_const().cast::<T>()) });
}
