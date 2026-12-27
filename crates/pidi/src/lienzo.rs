//! Un dibujo hecho aparte, que llega a la ventana de una sola vez: así nunca se ve a medio hacer.

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

pub struct Lienzo {
    dc: HDC,
    mapa: HBITMAP,
    antes: HGDIOBJ,
    lugar: RECT,
}

impl Lienzo {
    /// Del tamaño de `r`, y con sus mismas coordenadas.
    pub fn nuevo(como: HDC, r: RECT, dibujar: impl FnOnce(HDC)) -> Self {
        unsafe {
            let dc = CreateCompatibleDC(Some(como));
            let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
            let mapa = CreateCompatibleBitmap(como, w, h);
            let antes = SelectObject(dc, mapa.into());
            _ = SetViewportOrgEx(dc, -r.left, -r.top, None);
            dibujar(dc);
            _ = SelectClipRgn(dc, None);
            Self { dc, mapa, antes, lugar: r }
        }
    }

    pub fn lugar(&self) -> RECT {
        self.lugar
    }

    pub fn entregar(&self, dc: HDC) {
        let r = self.lugar;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe { _ = BitBlt(dc, r.left, r.top, w, h, Some(self.dc), r.left, r.top, SRCCOPY) };
    }
}

impl Lienzo {
    /// Solo ese pedazo, llevado a la esquina de `dc`.
    pub fn entregar_parte(&self, dc: HDC, r: RECT) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe { _ = BitBlt(dc, 0, 0, w, h, Some(self.dc), r.left, r.top, SRCCOPY) };
    }
}

impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.antes);
            _ = DeleteObject(self.mapa.into());
            _ = DeleteDC(self.dc);
        }
    }
}

/// Unos píxeles en BGRA, con la primera fila arriba.
pub fn informar(ancho: usize, alto: usize) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ancho as i32,
            biHeight: -(alto as i32), // negativo: la primera fila es la de arriba
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}
