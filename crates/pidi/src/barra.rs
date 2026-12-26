//! La barra de arriba. Son controles comunes de Windows, así que los lectores de pantalla y el
//! teclado los conocen; Pidi solo les pone los colores.

use crate::firmas::Firmante;
use crate::tema::{self, ACENTO, Tono};
use crate::textos;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Alto en píxeles a 96 ppp.
const ALTO: i32 = 44;
const ALTO_FRANJA: i32 = 36;
pub const ANCHO_MINIMO: i32 = 620;

pub const ABRIR: u16 = 1;
pub const ANTERIOR: u16 = 2;
pub const CAMPO: u16 = 3;
pub const TOTAL: u16 = 4;
pub const SIGUIENTE: u16 = 5;
pub const ALEJAR: u16 = 6;
pub const ZOOM: u16 = 7;
pub const ACERCAR: u16 = 8;
pub const ANCHO: u16 = 9;
pub const PAGINA: u16 = 10;
pub const AVISO_TITULO: u16 = 11;
pub const AVISO_DETALLE: u16 = 12;
pub const FRANJA: u16 = 13;

// Estilos de STATIC: el paquete `windows` los tiene en un módulo enorme que no hace falta.
const SS_CENTER: i32 = 0x1;
const SS_NOPREFIX: i32 = 0x80;
const SS_CENTERIMAGE: i32 = 0x200;

/// Número, lo que leen los lectores de pantalla y lo que se ve.
const BOTONES: [(u16, &str, &str); 7] = [
    (ABRIR, "Abrir PDF", "Abrir"),
    (ANTERIOR, "Página anterior", "‹"),
    (SIGUIENTE, "Página siguiente", "›"),
    (ALEJAR, "Alejar", "−"),
    (ACERCAR, "Acercar", "+"),
    (ANCHO, "Ajustar al ancho", "Ancho"),
    (PAGINA, "Ver la página entera", "Página"),
];

thread_local! {
    static ORIGINAL: Cell<WNDPROC> = const { Cell::new(None) };
    static ENCIMA: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static ELEGIDO: Cell<u16> = const { Cell::new(0) };
    static FIRMA: RefCell<Option<Firma>> = const { RefCell::new(None) };
    static LETRAS: Cell<Letras> = const { Cell::new(Letras::NINGUNA) };
}

#[derive(Clone, Copy)]
struct Letras {
    ppp: u32,
    normal: HFONT,
    fuerte: HFONT,
    signo: HFONT,
    titulo: HFONT,
    firma: HFONT,
    detalle: HFONT,
}

impl Letras {
    const NINGUNA: Self = {
        let n = HFONT(std::ptr::null_mut());
        Self { ppp: 0, normal: n, fuerte: n, signo: n, titulo: n, firma: n, detalle: n }
    };
}

/// Lo que muestra la barra.
#[derive(Clone, PartialEq, Default)]
pub struct Estado {
    /// Desde uno; cero si no hay documento.
    pub pagina: usize,
    pub paginas: usize,
    pub zoom: Option<u32>,
    pub elegido: u16,
}

pub struct Barra {
    padre: HWND,
    estado: Estado,
}

pub fn alto(ppp: u32) -> i32 {
    ALTO * ppp as i32 / 96
}

/// La franja de la firma, que va debajo de la barra cuando el documento trae una.
pub fn alto_franja(ppp: u32) -> i32 {
    ALTO_FRANJA * ppp as i32 / 96
}

/// Lo que dice la franja: lo principal y un detalle.
#[derive(Clone)]
pub struct Firma {
    pub tono: Tono,
    pub texto: String,
    pub detalle: String,
    pub firmantes: Rc<[Firmante]>,
}

/// Escribe la franja, o la quita. Es un botón de Windows con su texto, aunque Pidi lo dibuje: los
/// lectores de pantalla lo leen. Apretarlo muestra el certificado.
pub fn mostrar_franja(padre: HWND, firma: Option<Firma>) {
    let c = control(padre, FRANJA);
    let texto = firma.as_ref().map(|f| match f.detalle.as_str() {
        "" => f.texto.clone(),
        d => format!("{}. {d}", f.texto),
    });
    let hay_certificado = firma.as_ref().is_some_and(|f| !f.firmantes.is_empty());
    FIRMA.set(firma);
    if !hay_certificado && !c.is_invalid() && unsafe { GetFocus() } == c {
        unsafe { _ = SetFocus(Some(padre)) };
    }
    match texto {
        None if c.is_invalid() => {}
        None => unsafe { _ = DestroyWindow(c) },
        Some(t) if c.is_invalid() => crear_boton(padre, &t, FRANJA),
        Some(t) => unsafe {
            _ = SetWindowTextW(c, &HSTRING::from(t));
            _ = InvalidateRect(Some(c), None, false);
        },
    }
    let c = control(padre, FRANJA);
    if !c.is_invalid() {
        unsafe { _ = EnableWindow(c, hay_certificado) };
    }
}

/// Si firmaron varios, pregunta de quién se quiere ver el certificado.
pub fn elegir_firmante(padre: HWND, nombres: &[&str]) -> Option<usize> {
    if nombres.len() < 2 {
        return (nombres.len() == 1).then_some(0);
    }
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, n) in nombres.iter().enumerate() {
            // Un solo `&` subrayaría la letra que sigue.
            let texto = HSTRING::from(textos::certificado_de(n).replace('&', "&&"));
            _ = AppendMenuW(menu, MF_STRING, i + 1, &texto);
        }
        let (mut r, mut p) = (RECT::default(), POINT::default());
        _ = GetWindowRect(control(padre, FRANJA), &mut r);
        _ = GetCursorPos(&mut p);
        // Con el teclado, el ratón puede estar en cualquier lado.
        let x = if PtInRect(&r, p).as_bool() { p.x } else { (r.left + r.right) / 2 };
        let elegido = TrackPopupMenu(menu, TPM_RETURNCMD, x, r.bottom, None, padre, None);
        _ = DestroyMenu(menu);
        (elegido.0 as usize).checked_sub(1)
    }
}

pub fn colocar_franja(padre: HWND, ancho: i32, ppp: u32) {
    let c = control(padre, FRANJA);
    if !c.is_invalid() {
        letras(ppp);
        unsafe { _ = MoveWindow(c, 0, alto(ppp), ancho.max(1), alto_franja(ppp), true) };
    }
}

fn color_de_franja() -> tema::Franja {
    FIRMA.with_borrow(|f| f.as_ref().map_or(Tono::Neutro, |f| f.tono)).colores()
}

/// Un icono, el texto en negrita y el detalle más suave, centrados. Si no caben, se corta el detalle.
fn pintar_franja(d: &DRAWITEMSTRUCT) {
    let Some(f) = FIRMA.with_borrow(Clone::clone) else { return };
    let (t, l) = (f.tono.colores(), LETRAS.get());
    let k = |v: i32| v * l.ppp as i32 / 96;
    let (dc, r) = (d.hDC, d.rcItem);
    let (icono, aire, margen) = (k(17), k(9), k(18));
    let mut partes = [(&f.texto, l.firma, t.texto), (&f.detalle, l.detalle, t.detalle)]
        .map(|(t, l, c)| (t.encode_utf16().collect::<Vec<u16>>(), l, c));
    unsafe {
        SetDCBrushColor(dc, t.fondo);
        FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
        let antes = SelectObject(dc, l.firma.into());
        let anchos = [0, 1].map(|i| {
            let mut m = SIZE::default();
            SelectObject(dc, partes[i].1.into());
            _ = GetTextExtentPoint32W(dc, &partes[i].0, &mut m);
            if m.cx > 0 { m.cx + aire } else { 0 }
        });
        let total = icono + anchos[0] + anchos[1];
        let mut x = r.left + ((r.right - r.left - total) / 2).max(margen);
        pintar_icono(dc, x, (r.top + r.bottom - icono) / 2, icono, f.tono, &t);
        x += icono;
        SetBkMode(dc, TRANSPARENT);
        for ((texto, letra, color), ancho) in partes.iter_mut().zip(anchos) {
            let fin = (x + ancho).min(r.right - margen);
            let mut caja = RECT { left: x + aire, right: fin, ..r };
            if caja.right - caja.left > aire {
                SelectObject(dc, (*letra).into());
                SetTextColor(dc, *color);
                let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
                DrawTextW(dc, texto, &mut caja, modo);
            }
            x += ancho;
        }
        SelectObject(dc, antes);
        // Con el ratón o el teclado encima, se nota que se puede apretar.
        let foco = d.itemState.0 & ODS_FOCUS.0 != 0 && d.itemState.0 & ODS_NOFOCUSRECT.0 == 0;
        if ENCIMA.get() == d.hwndItem || foco {
            SetDCBrushColor(dc, t.icono);
            let alto = k(2).max(1);
            FillRect(dc, &RECT { top: r.bottom - alto, ..r }, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
    }
}

/// GDI no suaviza las líneas: se dibuja cuatro veces más grande y se reduce.
fn pintar_icono(dc: HDC, x: i32, y: i32, lado: i32, tono: Tono, t: &tema::Franja) {
    let n = lado * 4;
    // Las medidas están en décimas, sobre un cuadro de 18.
    let p = |x: i32, y: i32| POINT { x: x * n / 180, y: y * n / 180 };
    unsafe {
        let m = CreateCompatibleDC(Some(dc));
        let mapa = CreateCompatibleBitmap(dc, n, n);
        let pluma = CreatePen(PS_SOLID, 17 * n / 180, t.icono);
        let antes = (SelectObject(m, mapa.into()), SelectObject(m, pluma.into()));
        SelectObject(m, GetStockObject(NULL_BRUSH));
        SetDCBrushColor(m, t.fondo);
        let todo = RECT { left: 0, top: 0, right: n, bottom: n };
        FillRect(m, &todo, HBRUSH(GetStockObject(DC_BRUSH).0));
        let (a, b) = (p(18, 18), p(162, 162));
        match tono {
            Tono::Verde => {
                _ = Ellipse(m, a.x, a.y, b.x, b.y);
                _ = Polyline(m, &[p(59, 93), p(80, 114), p(121, 69)]);
            }
            Tono::Rojo => {
                _ = Ellipse(m, a.x, a.y, b.x, b.y);
                _ = Polyline(m, &[p(64, 64), p(116, 116)]);
                _ = Polyline(m, &[p(116, 64), p(64, 116)]);
            }
            Tono::Ambar => {
                _ = Polyline(m, &[p(90, 23), p(160, 150), p(20, 150), p(90, 23)]);
                _ = Polyline(m, &[p(90, 70), p(90, 103)]);
                _ = Polyline(m, &[p(90, 126), p(90, 128)]);
            }
            Tono::Neutro => {
                let (desde, hasta) = (p(18, 90), p(90, 18));
                _ = Arc(m, a.x, a.y, b.x, b.y, desde.x, desde.y, hasta.x, hasta.y);
            }
        }
        SetStretchBltMode(dc, HALFTONE);
        _ = SetBrushOrgEx(dc, 0, 0, None);
        _ = StretchBlt(dc, x, y, lado, lado, Some(m), 0, 0, n, n, SRCCOPY);
        SelectObject(m, antes.0);
        SelectObject(m, antes.1);
        _ = DeleteObject(pluma.into());
        _ = DeleteObject(mapa.into());
        _ = DeleteDC(m);
    }
}

fn control(padre: HWND, id: u16) -> HWND {
    unsafe { GetDlgItem(Some(padre), id as i32).unwrap_or_default() }
}

fn letra(ppp: u32, puntos: i32, peso: i32) -> HFONT {
    letra_de(puntos * ppp as i32 / 72, peso)
}

fn letra_de(pixeles: i32, peso: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -pixeles,
            0,
            0,
            0,
            peso,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

fn letras(ppp: u32) -> Letras {
    let antes = LETRAS.get();
    if antes.ppp == ppp {
        return antes;
    }
    let l = Letras {
        ppp,
        normal: letra(ppp, 10, 400),
        fuerte: letra(ppp, 10, 600),
        signo: letra(ppp, 15, 400),
        titulo: letra(ppp, 18, 600),
        firma: letra_de(14 * ppp as i32 / 96, 600),
        detalle: letra_de(14 * ppp as i32 / 96, 400),
    };
    LETRAS.set(l);
    l
}

fn soltar(l: Letras) {
    for f in [l.normal, l.fuerte, l.signo, l.titulo, l.firma, l.detalle] {
        unsafe { _ = DeleteObject(f.into()) };
    }
}

fn crear(padre: HWND, clase: PCWSTR, texto: &str, estilo: i32, id: u16) -> HWND {
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            clase,
            &HSTRING::from(texto),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(estilo as u32),
            0,
            0,
            0,
            0,
            Some(padre),
            Some(HMENU(id as usize as _)),
            GetModuleHandleW(None).ok().map(Into::into),
            None,
        )
        .unwrap_or_default()
    }
}

fn crear_boton(padre: HWND, nombre: &str, id: u16) {
    let b = crear(padre, w!("BUTTON"), nombre, BS_OWNERDRAW, id);
    unsafe {
        let p = SetWindowLongPtrW(b, GWLP_WNDPROC, procedimiento_boton as *const () as isize);
        // SAFETY: es el procedimiento que la clase BUTTON tenía puesto.
        ORIGINAL.set(std::mem::transmute::<isize, WNDPROC>(p));
    }
}

impl Barra {
    pub fn nueva(padre: HWND) -> Self {
        let centro = SS_CENTER | SS_CENTERIMAGE;
        for (id, nombre, _) in BOTONES {
            crear_boton(padre, nombre, id);
        }
        let campo = crear(padre, w!("EDIT"), "", ES_CENTER | ES_NUMBER, CAMPO);
        unsafe { SendMessageW(campo, EM_SETLIMITTEXT, Some(WPARAM(7)), None) };
        crear(padre, w!("STATIC"), "", centro, TOTAL);
        crear(padre, w!("STATIC"), "", centro, ZOOM);
        let b = Self { padre, estado: Estado::default() };
        b.escribir();
        b
    }

    /// Reparte los controles a lo ancho de la ventana.
    pub fn colocar(&self, ancho: i32, ppp: u32) {
        let viejas = LETRAS.get();
        let l = letras(ppp);
        let k = |v: i32| v * ppp as i32 / 96;
        let (h, y) = (k(30), (k(ALTO) - k(30)) / 2);
        let poner = |id: u16, x: i32, w: i32| unsafe {
            let c = control(self.padre, id);
            _ = MoveWindow(c, k(x), y, k(w), h, true);
        };
        let total = ancho * 96 / ppp as i32;
        poner(ABRIR, 8, 62);
        let derecha = total - 8;
        poner(PAGINA, derecha - 62, 62);
        poner(ANCHO, derecha - 126, 62);
        poner(ACERCAR, derecha - 164, 32);
        poner(ZOOM, derecha - 220, 54);
        poner(ALEJAR, derecha - 254, 32);
        // La navegación va al centro, pero sin tocar los grupos de los lados.
        let medio = (total / 2 - 106).clamp(80, (derecha - 254 - 222).max(80));
        poner(ANTERIOR, medio, 32);
        poner(TOTAL, medio + 90, 84);
        poner(SIGUIENTE, medio + 180, 32);
        unsafe {
            for id in ABRIR..=PAGINA {
                let c = control(self.padre, id);
                let f = Some(WPARAM(l.normal.0 as usize));
                SendMessageW(c, WM_SETFONT, f, Some(LPARAM(1)));
            }
            // El campo de una línea escribe pegado arriba: se le da justo el alto de la letra.
            let alto_letra = k(18);
            let c = control(self.padre, CAMPO);
            let arriba = (k(ALTO) - alto_letra) / 2;
            _ = MoveWindow(c, k(medio + 40), arriba, k(44), alto_letra, true);
        }
        if viejas.ppp != ppp {
            soltar(viejas);
        }
    }

    pub fn mostrar(&mut self, e: Estado) {
        if e != self.estado {
            self.estado = e;
            self.escribir();
        }
    }

    /// Vuelve a poner el número de la página que se ve.
    pub fn escribir(&self) {
        let e = &self.estado;
        let hay = e.paginas > 0;
        let poner = |id: u16, texto: String| unsafe {
            _ = SetWindowTextW(control(self.padre, id), &HSTRING::from(texto));
        };
        poner(CAMPO, if hay { e.pagina.to_string() } else { String::new() });
        poner(TOTAL, if hay { format!("de {}", e.paginas) } else { String::new() });
        poner(ZOOM, e.zoom.map_or(String::new(), |z| format!("{z} %")));
        let activos = [
            (ANTERIOR, e.pagina > 1),
            (CAMPO, hay),
            (SIGUIENTE, hay && e.pagina < e.paginas),
            (ALEJAR, hay),
            (ACERCAR, hay),
            (ANCHO, hay),
            (PAGINA, hay),
        ];
        unsafe {
            for (id, activo) in activos {
                let c = control(self.padre, id);
                // Un control apagado con el foco se tragaría el teclado.
                if !activo && GetFocus() == c {
                    _ = SetFocus(Some(self.padre));
                }
                _ = EnableWindow(c, activo);
            }
            if ELEGIDO.replace(e.elegido) != e.elegido {
                for id in [ANCHO, PAGINA] {
                    _ = InvalidateRect(Some(control(self.padre, id)), None, false);
                }
            }
        }
    }
}

pub fn campo(padre: HWND) -> HWND {
    control(padre, CAMPO)
}

/// El número escrito en el campo.
pub fn numero(padre: HWND) -> Option<usize> {
    let mut b = [0u16; 16];
    let n = unsafe { GetWindowTextW(campo(padre), &mut b) } as usize;
    String::from_utf16_lossy(&b[..n]).trim().parse().ok()
}

/// Pasa el foco al control siguiente, o de vuelta a la página.
pub fn tabular(padre: HWND, atras: bool) {
    const ORDEN: [u16; 9] =
        [ABRIR, ANTERIOR, CAMPO, SIGUIENTE, ALEJAR, ACERCAR, ANCHO, PAGINA, FRANJA];
    unsafe {
        let foco = GetFocus();
        let paradas: Vec<HWND> = std::iter::once(padre)
            .chain(ORDEN.map(|id| control(padre, id)))
            .filter(|&c| !c.is_invalid() && IsWindowEnabled(c).as_bool())
            .collect();
        let i = paradas.iter().position(|&c| c == foco).unwrap_or(0);
        let n = paradas.len();
        let destino = paradas[(i + if atras { n - 1 } else { 1 }) % n];
        _ = SetFocus(Some(destino));
        if destino == campo(padre) {
            SendMessageW(destino, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
        } else if destino != padre {
            // Desde acá se usa el teclado: que se vea dónde está el foco.
            let mostrar = UIS_CLEAR as usize | (UISF_HIDEFOCUS as usize) << 16;
            SendMessageW(destino, WM_UPDATEUISTATE, Some(WPARAM(mostrar)), None);
        }
    }
}

/// Lo que la barra tiene de fondo: su color y el marco del campo.
pub fn pintar_fondo(dc: HDC, padre: HWND, ancho: i32, ppp: u32, con_franja: bool) {
    let t = tema::actual();
    let k = |v: i32| v * ppp as i32 / 96;
    unsafe {
        let r = RECT { left: 0, top: 0, right: ancho, bottom: alto(ppp) };
        FillRect(dc, &r, t.pincel_barra);
        if con_franja {
            let r = RECT { top: r.bottom, bottom: r.bottom + alto_franja(ppp), ..r };
            SetDCBrushColor(dc, color_de_franja().fondo);
            FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
        }
        let c = campo(padre);
        let mut r = RECT::default();
        if !c.is_invalid() && GetWindowRect(c, &mut r).is_ok() {
            let mut p = [POINT { x: r.left, y: r.top }, POINT { x: r.right, y: r.bottom }];
            MapWindowPoints(None, Some(padre), &mut p);
            let (x, w) = (k(4), k(5));
            redondo(
                dc,
                RECT { left: p[0].x - x, top: p[0].y - w, right: p[1].x + x, bottom: p[1].y + w },
                k(6),
                t.barra,
                t.borde,
            );
        }
    }
}

fn redondo(dc: HDC, r: RECT, radio: i32, relleno: COLORREF, borde: COLORREF) {
    unsafe {
        let (pincel, pluma) = (CreateSolidBrush(relleno), CreatePen(PS_SOLID, 1, borde));
        let antes = (SelectObject(dc, pincel.into()), SelectObject(dc, pluma.into()));
        _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radio, radio);
        SelectObject(dc, antes.0);
        SelectObject(dc, antes.1);
        _ = DeleteObject(pincel.into());
        _ = DeleteObject(pluma.into());
    }
}

/// Dibuja un botón o la franja: lo que Windows deja en manos de Pidi.
pub fn pintar_control(d: &DRAWITEMSTRUCT) {
    let id = d.CtlID as u16;
    if id == FRANJA {
        return pintar_franja(d);
    }
    let Some((_, _, texto)) = BOTONES.iter().find(|b| b.0 == id) else { return };
    let t = tema::actual();
    let l = LETRAS.get();
    let tiene = |e: ODS_FLAGS| d.itemState.0 & e.0 != 0;
    let apagado = tiene(ODS_DISABLED);
    let elegido = ELEGIDO.get() == id;
    let relleno = if tiene(ODS_SELECTED) || elegido {
        t.elegido
    } else if ENCIMA.get() == d.hwndItem && !apagado {
        t.encima
    } else {
        t.barra
    };
    let con_foco = tiene(ODS_FOCUS) && !tiene(ODS_NOFOCUSRECT);
    let borde = if con_foco { ACENTO } else { relleno };
    let signo = texto.chars().count() == 1;
    let fuente = match (signo, elegido) {
        (true, _) => l.signo,
        (false, true) => l.fuerte,
        (false, false) => l.normal,
    };
    let mut r = d.rcItem;
    let mut texto: Vec<u16> = texto.encode_utf16().collect();
    unsafe {
        FillRect(d.hDC, &r, t.pincel_barra);
        redondo(d.hDC, r, 8 * l.ppp as i32 / 96, relleno, borde);
        let antes = SelectObject(d.hDC, fuente.into());
        SetBkMode(d.hDC, TRANSPARENT);
        SetTextColor(d.hDC, if apagado { t.borde } else { t.texto });
        if signo {
            r.bottom -= 4 * l.ppp as i32 / 96; // los signos cuelgan un poco
        }
        DrawTextW(d.hDC, &mut texto, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(d.hDC, antes);
    }
}

/// Agrega a los botones el cambio de color bajo el ratón.
extern "system" fn procedimiento_boton(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pintar = |h: HWND| unsafe { _ = InvalidateRect(Some(h), None, false) };
    match msg {
        WM_MOUSEMOVE if ENCIMA.get() != h => {
            pintar(ENCIMA.replace(h));
            pintar(h);
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe { _ = TrackMouseEvent(&mut t) };
        }
        WM_MOUSELEAVE => {
            ENCIMA.set(HWND::default());
            pintar(h);
        }
        WM_SETCURSOR if unsafe { GetDlgCtrlID(h) } == FRANJA as i32 => unsafe {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        },
        _ => {}
    }
    let r = unsafe { CallWindowProcW(ORIGINAL.get(), h, msg, wp, lp) };
    if msg == WM_LBUTTONUP {
        // Después de un clic, el teclado vuelve a la página.
        unsafe { _ = SetFocus(GetParent(h).ok()) };
    }
    r
}

/// Mensaje en el centro: la bienvenida o un problema. Sin nada, lo quita.
pub fn avisar(padre: HWND, aviso: Option<(&str, &str)>) {
    for (id, texto) in [(AVISO_TITULO, aviso.map(|a| a.0)), (AVISO_DETALLE, aviso.map(|a| a.1))] {
        let c = control(padre, id);
        match texto {
            None if c.is_invalid() => {}
            None => unsafe { _ = DestroyWindow(c) },
            Some(t) if c.is_invalid() => {
                crear(padre, w!("STATIC"), t, SS_CENTER | SS_NOPREFIX, id);
            }
            Some(t) => unsafe { _ = SetWindowTextW(c, &HSTRING::from(t)) },
        }
    }
}

pub fn colocar_aviso(padre: HWND, ancho: i32, alto: i32, ppp: u32) {
    let l = letras(ppp);
    let k = |v: i32| v * ppp as i32 / 96;
    let (w, x) = (ancho - k(48), k(24));
    let y = (alto - k(ALTO)) * 2 / 5 + k(ALTO) - k(40);
    unsafe {
        for (id, fuente, arriba, h) in
            [(AVISO_TITULO, l.titulo, y, k(36)), (AVISO_DETALLE, l.normal, y + k(44), k(110))]
        {
            let c = control(padre, id);
            if !c.is_invalid() {
                _ = MoveWindow(c, x, arriba, w.max(1), h, true);
                let f = Some(WPARAM(fuente.0 as usize));
                SendMessageW(c, WM_SETFONT, f, Some(LPARAM(1)));
            }
        }
    }
}

/// Colores de los textos y del campo.
pub fn colorear(dc: HDC, control: HWND) -> LRESULT {
    let t = tema::actual();
    let id = unsafe { GetDlgCtrlID(control) } as u16;
    let (texto, fondo, pincel) = match id {
        AVISO_TITULO => (t.texto, t.fondo, t.pincel_fondo),
        AVISO_DETALLE => (t.apagado, t.fondo, t.pincel_fondo),
        CAMPO => (t.texto, t.barra, t.pincel_barra),
        _ => (t.apagado, t.barra, t.pincel_barra),
    };
    unsafe {
        SetTextColor(dc, texto);
        SetBkColor(dc, fondo);
    }
    LRESULT(pincel.0 as isize)
}
