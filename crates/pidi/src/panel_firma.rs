//! La franja para firmar. Va debajo de la barra, a todo lo ancho, y le hace lugar la página: dice qué
//! está pasando y tiene con qué firmar, con qué diseño, y los dos botones para terminar.

use crate::barra::{
    self, CON_TARJETA, CON_TELEFONO, DESISTIR, DICE, DISENO, Letra, OPCIONES, PANEL_FIRMA, SEGUIR,
    Toque, control, escribir, medir,
};
use crate::lienzo::Lienzo;
use crate::tema::{self, ACENTO, ACENTO_ENCIMA, TINTA};
use crate::{disenos, textos};
use pidi_nucleo::complemento::Medio;
use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

/// Medidas a 96 ppp.
const ALTO: i32 = 52;
const MARGEN: i32 = 14;
const ALTO_BOTON: i32 = 34;
/// Lo que rodea a los dos medios.
const HUECO: i32 = 3;
const SEPARACION: i32 = 8;
/// Del diseño elegido, en su botón.
const MUESTRA: (i32, i32) = (72, 26);
const NOMBRE: i32 = 78;
/// Lo menos que se le deja a un problema, que se explica en varios renglones.
const PROBLEMA_MINIMO: i32 = 260;
/// De izquierda a derecha.
const TODOS: [u16; 6] = [CON_TELEFONO, CON_TARJETA, DISENO, OPCIONES, DESISTIR, SEGUIR];

/// Qué se puede hacer desde la franja.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Botones {
    /// Todavía no se sabe quién firma.
    #[default]
    Buscando,
    Colocando,
    /// Se aprueba en el teléfono.
    Telefono,
    /// Manda la ventana del PIN.
    Ninguno,
    Reintentar,
    Cerrar,
}

#[derive(Clone, Default)]
struct Panel {
    titulo: String,
    detalle: String,
    botones: Botones,
    medio: Medio,
}

/// Cuánto hubo que achicar para que entrara todo.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum Ajuste {
    Entero,
    SinNombre,
    SinIconos,
    Minimo,
}

/// Dónde va cada cosa, contando desde la esquina de la franja.
struct Arreglo {
    alto: i32,
    dice: RECT,
    botones: Vec<(u16, RECT)>,
    ajuste: Ajuste,
    con_detalle: bool,
}

thread_local! {
    static PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
    /// Cómo quedó la última vez que se colocó.
    static QUEDO: Cell<(Ajuste, bool)> = const { Cell::new((Ajuste::Entero, true)) };
}

impl Panel {
    fn hay(&self, id: u16) -> bool {
        match self.botones {
            // Los mismos que después, para que al aparecer el aviso no se corra nada.
            Botones::Buscando | Botones::Colocando => id != OPCIONES,
            Botones::Telefono => matches!(id, OPCIONES | DESISTIR),
            Botones::Ninguno => false,
            Botones::Reintentar => !matches!(id, OPCIONES | DISENO),
            Botones::Cerrar => matches!(id, CON_TELEFONO | CON_TARJETA | DESISTIR),
        }
    }

    fn activo(&self, id: u16) -> bool {
        self.botones != Botones::Buscando || !matches!(id, SEGUIR | DISENO)
    }

    fn rotulo(&self, id: u16) -> &'static str {
        match (id, self.botones) {
            (CON_TELEFONO, _) => textos::medio(Medio::Telefono),
            (CON_TARJETA, _) => textos::medio(Medio::Tarjeta),
            (OPCIONES, _) => textos::mas_opciones(),
            (SEGUIR, Botones::Reintentar) => textos::reintentar(),
            (SEGUIR, _) => textos::firmar_aqui(),
            (_, Botones::Cerrar) => textos::cerrar(),
            _ => textos::cancelar(),
        }
    }

    /// Lo que leen los lectores de pantalla.
    fn nombre(&self, id: u16) -> String {
        match id {
            DISENO => textos::diseno(&disenos::nombre()),
            _ if elegido(self, id) => format!("{}, {}", self.rotulo(id), textos::elegido()),
            _ => self.rotulo(id).into(),
        }
    }

    fn es_problema(&self) -> bool {
        matches!(self.botones, Botones::Reintentar | Botones::Cerrar)
    }

    fn arreglar(&self, dc: HDC, ancho: i32, ppp: u32) -> Arreglo {
        let k = |v: i32| v * ppp as i32 / 96;
        let van: Vec<u16> = TODOS.into_iter().filter(|&id| self.hay(id)).collect();
        let mide = |id: u16, a: Ajuste| match id {
            CON_TELEFONO | CON_TARJETA => {
                let icono = if a < Ajuste::SinIconos { k(24) } else { 0 };
                medir(dc, self.rotulo(id), Letra::Fuerte) + k(22) + icono
            }
            DISENO => k(MUESTRA.0 + 34) + if a < Ajuste::SinNombre { k(NOMBRE + 8) } else { 0 },
            DESISTIR if a == Ajuste::Minimo && !self.es_problema() => k(ALTO_BOTON),
            SEGUIR if self.botones != Botones::Reintentar && a < Ajuste::SinIconos => {
                medir(dc, self.rotulo(id), Letra::Fuerte) + k(56)
            }
            SEGUIR => medir(dc, self.rotulo(id), Letra::Fuerte) + k(32),
            _ => medir(dc, self.rotulo(id), Letra::Normal) + k(28),
        };
        // Entre los dos medios no hay más que el hueco que los rodea.
        let aire = |id: u16| match id {
            CON_TELEFONO => k(HUECO),
            CON_TARJETA => k(HUECO + SEPARACION),
            _ => k(SEPARACION),
        };
        let total = |a: Ajuste| van.iter().map(|&id| mide(id, a) + aire(id)).sum::<i32>();
        let libre = |a: Ajuste| {
            let botones = if van.is_empty() { 0 } else { total(a) + k(SEPARACION) };
            ancho - k(2 * MARGEN) - botones
        };
        let titulo = medir(dc, &self.titulo, Letra::Grande);
        let minimo = if self.es_problema() { k(PROBLEMA_MINIMO) } else { titulo };
        let ajuste = [Ajuste::Entero, Ajuste::SinNombre, Ajuste::SinIconos]
            .into_iter()
            .find(|&a| libre(a) >= minimo)
            .unwrap_or(Ajuste::Minimo);
        let w = libre(ajuste).max(k(60));
        // Una ayuda que no entra en un renglón no vale otro.
        let con_detalle = self.botones != Botones::Colocando
            || medir(dc, &self.detalle, Letra::Chica) + k(4) <= w;
        let h = self.escribir(dc, RECT { right: w, ..RECT::default() }, con_detalle, true);
        let alto = (h + k(14)).max(k(ALTO));
        let y = (alto - h) / 2;
        let dice = RECT { left: k(MARGEN), top: y, right: k(MARGEN) + w, bottom: y + h };
        let mut x = ancho - k(MARGEN) + k(SEPARACION) - total(ajuste);
        let mut botones = Vec::with_capacity(van.len());
        for id in van {
            let w = mide(id, ajuste);
            let bh = k(ALTO_BOTON) - if es_medio(id) { k(2 * HUECO) } else { 0 };
            let top = (alto - bh) / 2;
            botones.push((id, RECT { left: x, top, right: x + w, bottom: top + bh }));
            x += w + aire(id);
        }
        Arreglo { alto, dice, botones, ajuste, con_detalle }
    }

    /// Escribe lo que dice, o solo lo mide. Devuelve el alto.
    fn escribir(&self, dc: HDC, r: RECT, con_detalle: bool, medir: bool) -> i32 {
        let c = tema::firmando();
        let modo = DT_WORDBREAK | DT_NOPREFIX | if medir { DT_CALCRECT } else { DT_NOCLIP };
        let letra = if self.es_problema() { Letra::Normal } else { Letra::Grande };
        let mut y = r.top;
        for (texto, letra, color) in
            [(&self.titulo, letra, c.texto), (&self.detalle, Letra::Chica, c.detalle)]
        {
            if texto.is_empty() || !con_detalle && y > r.top {
                continue;
            }
            let mut suyo = RECT { top: y, ..r };
            escribir(dc, texto, letra, color, &mut suyo, modo | DT_CALCRECT);
            let abajo = suyo.bottom;
            if !medir {
                let mut suyo = RECT { top: y, bottom: abajo, ..r };
                escribir(dc, texto, letra, color, &mut suyo, modo);
            }
            y = abajo;
        }
        y - r.top
    }
}

fn es_medio(id: u16) -> bool {
    matches!(id, CON_TELEFONO | CON_TARJETA)
}

fn elegido(p: &Panel, id: u16) -> bool {
    match id {
        CON_TELEFONO => p.medio == Medio::Telefono,
        CON_TARJETA => p.medio == Medio::Tarjeta,
        _ => false,
    }
}

fn con_panel<R>(padre: HWND, ppp: u32, f: impl FnOnce(&Panel, HDC) -> R) -> Option<R> {
    let p = PANEL.with_borrow(Clone::clone)?;
    barra::letras(padre, ppp);
    unsafe {
        let dc = GetDC(Some(padre));
        let r = f(&p, dc);
        ReleaseDC(Some(padre), dc);
        Some(r)
    }
}

/// Cuánto le saca a la página, según lo que diga.
pub fn alto(padre: HWND, ancho: i32, ppp: u32) -> i32 {
    con_panel(padre, ppp, |p, dc| p.arreglar(dc, ancho, ppp).alto).unwrap_or(0)
}

/// La muestra o cambia lo que dice. Falta colocarla.
pub fn decir(padre: HWND, (titulo, detalle): (&str, &str), botones: Botones, medio: Medio) {
    let p = Panel { titulo: titulo.into(), detalle: detalle.into(), botones, medio };
    if control(padre, PANEL_FIRMA).is_invalid() {
        unsafe {
            let modulo = GetModuleHandleW(None).unwrap_or_default();
            let clase = WNDCLASSW {
                lpfnWndProc: Some(procedimiento),
                hInstance: modulo.into(),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: w!("PidiPanelFirma"),
                ..Default::default()
            };
            RegisterClassW(&clase); // si ya existe, no hace nada
        }
        let recortar = (WS_CLIPCHILDREN | WS_CLIPSIBLINGS).0 as i32;
        let panel = barra::crear(padre, w!("PidiPanelFirma"), "", recortar, PANEL_FIRMA);
        if panel.is_invalid() {
            return;
        }
        barra::crear(panel, w!("STATIC"), "", barra::SS_OWNERDRAW, DICE);
        for id in TODOS {
            barra::crear_boton(panel, "", id);
        }
        unsafe { _ = ShowWindow(control(padre, DICE), SW_SHOWNA) };
    }
    unsafe {
        let texto = if detalle.is_empty() { titulo } else { &format!("{titulo}. {detalle}") };
        _ = SetWindowTextW(control(padre, DICE), &HSTRING::from(texto));
        for id in TODOS {
            let c = control(padre, id);
            _ = SetWindowTextW(c, &HSTRING::from(p.nombre(id)));
            let va = p.hay(id);
            if !va || !p.activo(id) {
                barra::devolver_foco(padre, c);
            }
            _ = ShowWindow(c, if va { SW_SHOWNA } else { SW_HIDE });
            // El tabulador salta los apagados.
            _ = EnableWindow(c, va && p.activo(id));
        }
    }
    PANEL.set(Some(p));
}

/// Cambió el diseño, y con eso su botón.
pub fn actualizar(padre: HWND) {
    let Some(p) = PANEL.with_borrow(Clone::clone) else { return };
    let c = control(padre, DISENO);
    unsafe {
        _ = SetWindowTextW(c, &HSTRING::from(p.nombre(DISENO)));
        _ = InvalidateRect(Some(c), None, false);
    }
}

pub fn cerrar(padre: HWND) {
    PANEL.set(None);
    let panel = control(padre, PANEL_FIRMA);
    if !panel.is_invalid() {
        unsafe {
            // Con el foco adentro, el teclado se perdería.
            _ = SetFocus(Some(padre));
            _ = DestroyWindow(panel);
        }
    }
}

/// Va debajo de la barra.
pub fn colocar(padre: HWND, ancho: i32, ppp: u32) {
    let panel = control(padre, PANEL_FIRMA);
    let arreglo = con_panel(padre, ppp, |p, dc| p.arreglar(dc, ancho, ppp));
    let Some(a) = arreglo.filter(|_| !panel.is_invalid()) else { return };
    QUEDO.set((a.ajuste, a.con_detalle));
    barra::colocar_en(control(padre, DICE), &a.dice);
    for (id, r) in &a.botones {
        barra::colocar_en(control(padre, *id), r);
    }
    let top = barra::alto(ppp);
    barra::colocar_en(panel, &RECT { left: 0, top, right: ancho.max(1), bottom: top + a.alto });
    unsafe {
        if !IsWindowVisible(panel).as_bool() {
            barra::mostrar_encima(panel);
        }
        // Lo que tenía adentro cambió de lugar.
        _ = RedrawWindow(Some(panel), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

/// La dibuja con la ventana, estén o no sus controles: así al cambiar de tamaño ya está.
pub fn pintar(dc: HDC, padre: HWND, ancho: i32, ppp: u32) {
    con_panel(padre, ppp, |p, _| {
        let (a, y) = (p.arreglar(dc, ancho, ppp), barra::alto(ppp));
        let bajar = |r: &RECT| RECT { top: r.top + y, bottom: r.bottom + y, ..*r };
        let todo = RECT { left: 0, top: y, right: ancho, bottom: y + a.alto };
        Lienzo::nuevo(dc, todo, |dc| {
            pintar_fondo(dc, &todo, &a, y, ppp);
            p.escribir(dc, bajar(&a.dice), a.con_detalle, false);
            for (id, r) in &a.botones {
                pintar_boton(dc, bajar(r), *id, p, a.ajuste, Toque::suelto(control(padre, *id)));
            }
        })
        .entregar(dc);
    });
}

fn pintar_fondo(dc: HDC, r: &RECT, a: &Arreglo, y: i32, ppp: u32) {
    let (c, k) = (tema::firmando(), |v: i32| v * ppp as i32 / 96);
    let lugar = |id: u16| a.botones.iter().find(|b| b.0 == id).map(|b| b.1);
    unsafe {
        SetDCBrushColor(dc, c.fondo);
        FillRect(dc, r, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
    if let (Some(a), Some(b)) = (lugar(CON_TELEFONO), lugar(CON_TARJETA)) {
        let h = k(HUECO);
        let r = RECT {
            left: a.left - h,
            top: a.top - h + y,
            right: b.right + h,
            bottom: b.bottom + h + y,
        };
        barra::redondo(dc, r, k(10), c.hueco, c.hueco);
    }
}

fn pintar_boton(dc: HDC, r: RECT, id: u16, p: &Panel, a: Ajuste, toque: Toque) {
    let c = tema::firmando();
    let k = barra::a_medida;
    let (activo, encima) = (p.activo(id), toque.encima || toque.apretado);
    let (atras, relleno, tinta) = match id {
        _ if es_medio(id) && elegido(p, id) => (c.hueco, c.claro, c.texto),
        _ if es_medio(id) => (c.hueco, if encima { c.fondo } else { c.hueco }, c.texto),
        SEGUIR if !activo => (c.fondo, c.hueco, c.detalle),
        SEGUIR => (c.fondo, if encima { ACENTO_ENCIMA } else { ACENTO }, TINTA),
        DISENO => (c.fondo, if encima && activo { c.hueco } else { c.claro }, c.texto),
        // Mientras se espera es lo único que se puede hacer: que se note.
        DESISTIR if p.botones == Botones::Telefono => {
            (c.fondo, if encima { c.hueco } else { c.claro }, c.texto)
        }
        _ => (c.fondo, if encima { c.hueco } else { c.fondo }, c.texto),
    };
    unsafe {
        SetDCBrushColor(dc, atras);
        FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
    }
    barra::redondo(dc, r, k(8), relleno, if toque.foco { c.texto } else { relleno });
    let dice = p.rotulo(id);
    let letra = if id == SEGUIR || elegido(p, id) { Letra::Fuerte } else { Letra::Normal };
    let mut en_medio = r;
    let centrado = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
    match id {
        CON_TELEFONO | CON_TARJETA if a < Ajuste::SinIconos => {
            barra::pintar_con_icono(dc, r, dice, letra, tinta, |x, y, lado| {
                pintar_medio(dc, (x, y, lado), id, tinta, relleno)
            });
        }
        SEGUIR if a < Ajuste::SinIconos && p.botones != Botones::Reintentar => {
            barra::pintar_con_icono(dc, r, dice, letra, tinta, |x, y, lado| {
                barra::pintar_firma(dc, x, y, lado, tinta, relleno)
            });
        }
        DISENO => pintar_diseno(dc, r, a, activo, relleno),
        DESISTIR if r.right - r.left <= k(ALTO_BOTON) => {
            escribir(dc, "×", Letra::Grande, tinta, &mut en_medio, centrado)
        }
        _ => escribir(dc, dice, letra, tinta, &mut en_medio, centrado),
    }
}

/// Un teléfono o una tarjeta.
fn pintar_medio(dc: HDC, lugar: (i32, i32, i32), id: u16, color: COLORREF, fondo: COLORREF) {
    barra::trazar(dc, lugar, 14, color, fondo, |m, p| unsafe {
        let caja = |a: POINT, b: POINT, radio: i32| {
            _ = RoundRect(m, a.x, a.y, b.x, b.y, radio, radio);
        };
        let radio = p(36, 0).x;
        if id == CON_TELEFONO {
            caja(p(49, 18), p(131, 162), radio);
            _ = Polyline(m, &[p(80, 137), p(100, 137)]);
        } else {
            caja(p(18, 41), p(162, 140), radio);
            caja(p(42, 72), p(76, 100), radio / 4);
        }
    });
}

/// El diseño elegido, cómo se llama y que hay más.
fn pintar_diseno(dc: HDC, r: RECT, a: Ajuste, activo: bool, fondo: COLORREF) {
    let (c, k) = (tema::firmando(), barra::a_medida);
    let tinta = if activo { c.texto } else { c.detalle };
    let (w, h) = (k(MUESTRA.0), k(MUESTRA.1));
    let (left, top) = (r.left + k(6), (r.top + r.bottom - h) / 2);
    disenos::pintar_muestra(
        dc,
        RECT { left, top, right: left + w, bottom: top + h },
        disenos::elegido(),
        c.borde,
    );
    if a < Ajuste::SinNombre {
        let x = left + w + k(8);
        let mut caja = RECT { left: x, right: x + k(NOMBRE), ..r };
        let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS;
        escribir(dc, &disenos::nombre(), Letra::Normal, tinta, &mut caja, modo);
    }
    let lado = k(14);
    let lugar = (r.right - k(8) - lado, (r.top + r.bottom - lado) / 2, lado);
    barra::trazar(dc, lugar, 19, tinta, fondo, |m, p| unsafe {
        _ = Polyline(m, &[p(34, 62), p(90, 118), p(146, 62)]);
    });
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut s = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut s);
            let mut r = RECT::default();
            _ = GetClientRect(h, &mut r);
            let ppp = barra::ppp();
            if let Some(p) = PANEL.with_borrow(Clone::clone) {
                let a = p.arreglar(dc, r.right, ppp);
                Lienzo::nuevo(dc, r, |dc| pintar_fondo(dc, &r, &a, 0, ppp)).entregar(dc);
            }
            _ = EndPaint(h, &s);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => {
            let d = unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) };
            let Some(p) = PANEL.with_borrow(Clone::clone) else { return LRESULT(0) };
            let (r, (ajuste, con_detalle)) = (d.rcItem, QUEDO.get());
            let l = Lienzo::nuevo(d.hDC, r, |dc| match d.CtlID as u16 {
                DICE => unsafe {
                    SetDCBrushColor(dc, tema::firmando().fondo);
                    FillRect(dc, &r, HBRUSH(GetStockObject(DC_BRUSH).0));
                    p.escribir(dc, r, con_detalle, false);
                },
                id => pintar_boton(dc, r, id, &p, ajuste, Toque::de(d)),
            });
            l.entregar(d.hDC);
        }
        // Lo que se aprieta lo atiende la ventana.
        WM_COMMAND => unsafe {
            if let Ok(padre) = GetParent(h) {
                return SendMessageW(padre, msg, Some(wp), Some(lp));
            }
        },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
