//! La ventana de Windows: la crea, traduce mensajes en acciones y decide cuándo aparece.

use crate::app::{Accion, App, area_de, primer_pedido};
use crate::firmas::Firmante;
use crate::{barra, dinamico, firmas, informe, tema, textos};
use pidi_nucleo::firmas::Dictamen;
use pidi_nucleo::tiempos::{self, marcar};
use pidi_nucleo::{Respuesta, Trabajador};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

pub const T_ESPERA: usize = 1;
const WM_RESPUESTA: u32 = WM_APP;
const WM_BARRA: u32 = WM_APP + 1;
/// `WS_CLIPCHILDREN`: lo que pinte la ventana no pisa los controles.
const ESTILO: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0 | WS_CLIPCHILDREN.0);

static VENTANA: AtomicIsize = AtomicIsize::new(0);

/// Lo que llega de otros hilos.
enum Aviso {
    Motor(Respuesta),
    /// Con el turno en que se abrió el documento, si todavía falta consultar en línea y quiénes
    /// firmaron.
    Firma(u64, Dictamen, bool, Vec<Firmante>),
}

#[derive(Default)]
struct Opciones {
    documento: Option<PathBuf>,
    tiempos: Option<PathBuf>,
    salir: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RECIBIDOS: RefCell<Option<mpsc::Receiver<Aviso>>> = const { RefCell::new(None) };
    static OPCIONES: RefCell<Opciones> = RefCell::default();
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// Ya está en la pantalla, pero el compositor la tiene tapada.
    static LISTA: Cell<bool> = const { Cell::new(false) };
    /// Última posición del ratón mientras arrastra la página.
    static ARRASTRE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}

/// Windows llama a `procedimiento` dentro de algunas funciones que `App` usa. En ese caso `App`
/// ya está tomada y el mensaje recibe el trato por defecto.
fn con_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Muchos programas se cargan dentro de cada proceso que abre una ventana y la demoran. En Zas se
/// midieron más de 100 ms por uno solo. Windows permite rechazarlos antes de la primera ventana.
fn rechazar_intrusos() {
    let politica = 1u32; // DisableExtensionPoints
    unsafe {
        _ = SetProcessMitigationPolicy(
            ProcessExtensionPointDisablePolicy,
            (&raw const politica).cast(),
            size_of_val(&politica),
        );
    }
}

fn leer_opciones() -> Opciones {
    let mut o = Opciones::default();
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--tiempos") => o.tiempos = args.next().map(PathBuf::from),
            Some("--salir") => o.salir = true,
            _ => o.documento = std::path::absolute(&a).ok().or(Some(a.into())),
        }
    }
    o
}

pub fn ejecutar() {
    let opciones = leer_opciones();
    if opciones.tiempos.is_some() {
        tiempos::encender();
    }
    marcar("inicio");
    rechazar_intrusos();
    tema::leer();

    let (tx, rx) = mpsc::channel();
    RECIBIDOS.set(Some(rx));
    let pdfium = std::env::current_exe().unwrap_or_default().with_file_name("pdfium.dll");
    let trabajador = Trabajador::nuevo(pdfium, move |r| {
        let Respuesta::Firmas { turno, firmas, archivo } = r else {
            return mandar(&tx, Aviso::Motor(r));
        };
        // Leer el archivo entero puede tardar: que no frene ni a PDFium ni a la ventana.
        let tx = tx.clone();
        std::thread::spawn(move || {
            firmas::revisar(&firmas, archivo, |d, falta, quienes| {
                mandar(&tx, Aviso::Firma(turno, d, falta, quienes))
            });
        });
    });

    // El documento se empieza a abrir antes de crear la ventana, con las medidas que va a tener.
    let marco = lugar_inicial();
    let ppp = unsafe { GetDpiForSystem() };
    let mut borde = RECT::default();
    unsafe { _ = AdjustWindowRectExForDpi(&mut borde, ESTILO, false, WS_EX_APPWINDOW, ppp) };
    let mut area = area_de(
        marco.right - marco.left - (borde.right - borde.left),
        marco.bottom - marco.top - (borde.bottom - borde.top),
        ppp,
    );
    let abierto = opciones
        .documento
        .clone()
        .map(|ruta| (ruta.clone(), trabajador.abrir(ruta, primer_pedido(area))));

    let hwnd = match crear(&marco) {
        Ok(h) => h,
        Err(e) => {
            let texto = HSTRING::from(format!("{}\n\n{e}", textos::SIN_VENTANA));
            unsafe { MessageBoxW(None, &texto, w!("Pidi"), MB_OK | MB_ICONERROR) };
            return;
        }
    };
    marcar("ventana_creada");
    VENTANA.store(hwnd.0 as isize, Ordering::SeqCst);
    OPCIONES.set(opciones);
    let sin_documento = abierto.is_none();
    // Si las medidas reales son otras, `medir` pide la página de nuevo.
    let supuesta = area;
    if let Some(a) = area_real(hwnd) {
        area = a;
    }
    APP.set(Some(App::nueva(hwnd, trabajador, supuesta, abierto)));
    con_app(|a| a.medir(area));
    // Mostrarla cuesta: se hace mientras PDFium trabaja, para que al llegar la página solo falte
    // pintarla.
    preparar(hwnd);
    marcar("ventana_preparada");
    if sin_documento {
        con_app(App::dar_bienvenida);
        aparecer(hwnd);
    }
    recibir(hwnd);

    unsafe {
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if !atajo(hwnd, &m) {
                _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    // Cerrar también es instantáneo: no espera a que PDFium termine una página ni a que libere
    // memoria. Pidi solo lee, así que no hay nada por guardar.
    unsafe { _ = TerminateProcess(GetCurrentProcess(), 0) };
}

fn mandar(tx: &mpsc::Sender<Aviso>, a: Aviso) {
    _ = tx.send(a);
    // Antes de que exista la ventana alcanza con encolarlo: se revisa al empezar.
    let hwnd = VENTANA.load(Ordering::SeqCst);
    if hwnd != 0 {
        unsafe { _ = PostMessageW(Some(HWND(hwnd as _)), WM_RESPUESTA, WPARAM(0), LPARAM(0)) };
    }
}

/// Centrada en la pantalla del cursor, que es donde se hizo doble clic.
fn lugar_inicial() -> RECT {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut p = POINT::default();
    unsafe {
        _ = GetCursorPos(&mut p);
        _ = GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY), &mut info);
    }
    let r = info.rcWork;
    let (ancho, alto) = (r.right - r.left, r.bottom - r.top);
    let h = alto * 96 / 100;
    let w = (h * 95 / 100).min(ancho * 96 / 100);
    let (x, y) = (r.left + (ancho - w) / 2, r.top + (alto - h) / 2);
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

fn crear(r: &RECT) -> Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hIcon: icono(SM_CXICON),
            hIconSm: icono(SM_CXSMICON),
            lpszClassName: w!("Pidi"),
            ..Default::default()
        };
        RegisterClassExW(&clase);
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            w!("Pidi"),
            w!("Pidi"),
            ESTILO,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            None,
            None,
            Some(modulo.into()),
            None,
        )?;
        // La animación de apertura de Windows retrasaría la página.
        atributo(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED, true);
        atributo(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, tema::actual().oscuro);
        Ok(hwnd)
    }
}

fn atributo(hwnd: HWND, cual: DWMWINDOWATTRIBUTE, valor: bool) -> bool {
    let v = BOOL::from(valor);
    let largo = size_of::<BOOL>() as u32;
    unsafe { DwmSetWindowAttribute(hwnd, cual, (&raw const v).cast(), largo).is_ok() }
}

fn icono(lado: SYSTEM_METRICS_INDEX) -> HICON {
    unsafe {
        let modulo = GetModuleHandleW(None).unwrap_or_default();
        let lado = GetSystemMetrics(lado);
        LoadImageW(Some(modulo.into()), PCWSTR(1 as _), IMAGE_ICON, lado, lado, LR_SHARED)
            .map(|h| HICON(h.0))
            .unwrap_or_default()
    }
}

fn area_real(hwnd: HWND) -> Option<pidi_nucleo::vista::Area> {
    let mut r = RECT::default();
    unsafe {
        if IsIconic(hwnd).as_bool() {
            return None;
        }
        GetClientRect(hwnd, &mut r).ok()?;
        Some(area_de(r.right, r.bottom, GetDpiForWindow(hwnd)))
    }
}

/// Pone la ventana en la pantalla, tapada por el compositor: nadie la ve todavía. Si no se puede
/// tapar, espera a tener algo que mostrar.
fn preparar(hwnd: HWND) {
    if !LISTA.get() && atributo(hwnd, DWMWA_CLOAK, true) {
        LISTA.set(true);
        unsafe { _ = ShowWindow(hwnd, SW_SHOWDEFAULT) };
    }
}

/// Pinta la ventana y la destapa, así que el primer cuadro que se ve es el de la página y no una
/// ventana en blanco.
fn aparecer(hwnd: HWND) {
    if VISIBLE.replace(true) {
        return;
    }
    unsafe {
        if !LISTA.replace(true) {
            _ = ShowWindow(hwnd, SW_SHOWDEFAULT);
        }
        _ = InvalidateRect(Some(hwnd), None, false);
        _ = UpdateWindow(hwnd);
        _ = GdiFlush();
        if con_app(|a| a.hay_pagina()) == Some(true) {
            marcar("cuadro_entregado_a_gdi");
        }
        atributo(hwnd, DWMWA_CLOAK, false);
        _ = SetForegroundWindow(hwnd);
        // Lo que falta de la ventana se arma después de este cuadro.
        _ = PostMessageW(Some(hwnd), WM_BARRA, WPARAM(0), LPARAM(0));
    }
}

/// Atiende las respuestas del hilo de PDFium.
fn recibir(hwnd: HWND) {
    let nuevas: Vec<Aviso> =
        RECIBIDOS.with_borrow(|r| r.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default());
    for a in nuevas {
        let r = match a {
            Aviso::Motor(r) => r,
            Aviso::Firma(turno, d, falta, quienes) => {
                con_app(|a| a.firma_comprobada(turno, &d, falta, quienes));
                continue;
            }
        };
        let visible = !matches!(r, Respuesta::Abierto { .. });
        if matches!(r, Respuesta::Pagina { .. }) {
            marcar("respuesta_recibida");
        }
        con_app(|a| a.recibir(r));
        if visible {
            aparecer(hwnd);
            anotar(hwnd);
        }
    }
}

/// Con `--tiempos`, guarda las marcas de la primera página una sola vez.
fn anotar(hwnd: HWND) {
    let Some((medidas, ppp)) = con_app(|a| a.medidas()).flatten() else { return };
    let Some(archivo) = OPCIONES.with_borrow_mut(|o| o.tiempos.take()) else { return };
    unsafe {
        // Si la ventana ya estaba a la vista, el cuadro se entrega recién ahora.
        _ = UpdateWindow(hwnd);
        _ = GdiFlush();
        marcar("cuadro_entregado_a_gdi");
        marcar("ventana_destapada");
        // El compositor ya armó un cuadro con lo entregado. No dice cuándo lo mostró la pantalla.
        _ = DwmFlush();
        marcar("compositor_siguiente_cuadro");
    }
    if informe::anotar(&archivo, medidas, ppp).is_err() {
        eprintln!("No se pudieron guardar los tiempos.");
    }
    if OPCIONES.with_borrow(|o| o.salir) {
        unsafe { PostQuitMessage(0) };
    }
}

fn apretada(tecla: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(tecla.0 as i32) < 0 }
}

/// Teclas que valen en toda la ventana. Devuelve si el mensaje ya quedó atendido.
fn atajo(hwnd: HWND, m: &MSG) -> bool {
    if m.message != WM_KEYDOWN || (m.hwnd != hwnd && unsafe { !IsChild(hwnd, m.hwnd).as_bool() }) {
        return false;
    }
    let tecla = VIRTUAL_KEY(m.wParam.0 as u16);
    let (ctrl, mayus) = (apretada(VK_CONTROL), apretada(VK_SHIFT));
    let en_campo = m.hwnd == barra::campo(hwnd);
    if tecla == VK_TAB && !ctrl {
        barra::tabular(hwnd, mayus);
        return true;
    }
    if en_campo && !ctrl {
        match tecla {
            VK_RETURN => {
                let n = barra::numero(hwnd);
                con_app(|a| a.saltar(n));
            }
            VK_ESCAPE => {
                con_app(|a| a.saltar(None));
            }
            VK_PRIOR | VK_NEXT => {}
            _ => return false,
        }
        unsafe { _ = SetFocus(Some(hwnd)) };
        if matches!(tecla, VK_RETURN | VK_ESCAPE) {
            return true;
        }
    }
    if m.hwnd != hwnd && !en_campo && matches!(tecla, VK_SPACE | VK_RETURN) {
        // Sobre un botón, lo aprietan. La barra espaciadora ya lo hace sola.
        if tecla == VK_RETURN {
            unsafe { SendMessageW(m.hwnd, BM_CLICK, None, None) };
        }
        return tecla == VK_RETURN;
    }
    let accion = match (ctrl, tecla) {
        (true, VK_O) => Accion::Abrir,
        (true, VK_W | VK_Q) => Accion::Cerrar,
        (true, VK_G) => Accion::IrAPagina,
        (_, VK_OEM_PLUS | VK_ADD) => Accion::Acercar,
        (_, VK_OEM_MINUS | VK_SUBTRACT) => Accion::Alejar,
        (_, VK_0 | VK_NUMPAD0) => Accion::Pagina,
        (_, VK_1 | VK_NUMPAD1) => Accion::TamanoReal,
        (_, VK_2 | VK_NUMPAD2) => Accion::Ancho,
        (true, VK_HOME) | (false, VK_HOME) if !en_campo => Accion::Primera,
        (true, VK_END) | (false, VK_END) if !en_campo => Accion::Ultima,
        (false, VK_SPACE) if mayus => Accion::PantallaArriba,
        (false, VK_SPACE | VK_NEXT) => Accion::PantallaAbajo,
        (false, VK_PRIOR) => Accion::PantallaArriba,
        (false, VK_UP) => Accion::Subir,
        (false, VK_DOWN) => Accion::Bajar,
        (false, VK_LEFT) => Accion::Izquierda,
        (false, VK_RIGHT) => Accion::Derecha,
        _ => return false,
    };
    hacer(hwnd, accion);
    true
}

fn hacer(hwnd: HWND, a: Accion) {
    match a {
        // El diálogo atiende mensajes por su cuenta: `App` tiene que quedar libre.
        Accion::Abrir => {
            if let Some(ruta) = dinamico::elegir_archivo(hwnd) {
                con_app(|a| a.abrir(ruta));
            }
        }
        Accion::Certificado => {
            let quienes = con_app(|a| a.firmantes()).flatten().unwrap_or_default();
            let nombres: Vec<&str> = quienes.iter().map(|f| f.quien.as_str()).collect();
            if let Some(i) = barra::elegir_firmante(hwnd, &nombres) {
                firmas::mostrar(hwnd, &quienes[i]);
            }
            unsafe { _ = SetFocus(Some(hwnd)) };
        }
        Accion::Cerrar => unsafe { _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) },
        Accion::IrAPagina => unsafe {
            let campo = barra::campo(hwnd);
            if IsWindowEnabled(campo).as_bool() {
                _ = SetFocus(Some(campo));
                SendMessageW(campo, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            }
        },
        _ => {
            con_app(|app| app.hacer(a));
        }
    }
}

fn punto(lp: LPARAM) -> (i32, i32) {
    (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
}

const EM_SETSEL: u32 = 0x00B1;
const MK_CONTROL: usize = 0x8;

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RESPUESTA => recibir(h),
        WM_BARRA => {
            con_app(App::poner_barra);
            dinamico::aceptar_arrastre(h);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            // Tapada no hace falta: se pinta entera al destaparla.
            if VISIBLE.get() {
                con_app(|a| a.pintar(dc));
            }
            _ = EndPaint(h, &p);
        },
        WM_SIZE => {
            if let Some(area) = area_real(h) {
                con_app(|a| a.medir(area));
            }
        }
        WM_DPICHANGED => unsafe {
            // SAFETY: con este mensaje, Windows manda el rectángulo que conviene.
            let r = *(lp.0 as *const RECT);
            let (w, alto) = (r.right - r.left, r.bottom - r.top);
            _ = SetWindowPos(h, None, r.left, r.top, w, alto, SWP_NOZORDER | SWP_NOACTIVATE);
            if let Some(area) = area_real(h) {
                con_app(|a| a.medir(area));
            }
        },
        WM_GETMINMAXINFO => unsafe {
            let k = GetDpiForWindow(h).max(96) as i32;
            // SAFETY: con este mensaje, `lp` es un MINMAXINFO.
            let m = &mut *(lp.0 as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: barra::ANCHO_MINIMO * k / 96, y: 320 * k / 96 };
        },
        WM_TIMER if wp.0 == T_ESPERA => {
            unsafe { _ = KillTimer(Some(h), T_ESPERA) };
            aparecer(h);
            con_app(App::espera_cumplida);
        }
        WM_COMMAND => {
            let accion = match wp.0 as u16 {
                _ if (wp.0 >> 16) as u32 != BN_CLICKED || lp.0 == 0 => return LRESULT(0),
                barra::ABRIR => Accion::Abrir,
                barra::ANTERIOR => Accion::Anterior,
                barra::SIGUIENTE => Accion::Siguiente,
                barra::ALEJAR => Accion::Alejar,
                barra::ACERCAR => Accion::Acercar,
                barra::ANCHO => Accion::Ancho,
                barra::PAGINA => Accion::Pagina,
                barra::FRANJA => Accion::Certificado,
                _ => return LRESULT(0),
            };
            hacer(h, accion);
        }
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => barra::pintar_control(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) }),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            return barra::colorear(HDC(wp.0 as _), HWND(lp.0 as _));
        }
        WM_SETTINGCHANGE => {
            if tema::leer() {
                atributo(h, DWMWA_USE_IMMERSIVE_DARK_MODE, tema::actual().oscuro);
                let todo = RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME;
                unsafe { _ = RedrawWindow(Some(h), None, None, todo) };
            }
        }
        WM_MOUSEWHEEL => {
            let (x, y) = punto(lp);
            let mut p = POINT { x, y };
            unsafe { _ = ScreenToClient(h, &mut p) };
            let delta = (wp.0 >> 16) as i16 as i32;
            con_app(|a| a.rueda(delta, wp.0 & MK_CONTROL != 0, p.x, p.y));
        }
        WM_LBUTTONDOWN => unsafe {
            _ = SetFocus(Some(h));
            SetCapture(h);
            ARRASTRE.set(Some(punto(lp)));
        },
        WM_MOUSEMOVE => {
            if let Some((x0, y0)) = ARRASTRE.get() {
                let (x, y) = punto(lp);
                ARRASTRE.set(Some((x, y)));
                con_app(|a| a.mover(x - x0, y - y0));
            }
        }
        WM_LBUTTONUP => unsafe { _ = ReleaseCapture() },
        WM_CAPTURECHANGED | WM_MOUSELEAVE => ARRASTRE.set(None),
        WM_DROPFILES => {
            if let Some(ruta) = dinamico::archivo_soltado(wp.0 as _) {
                con_app(|a| a.abrir(ruta));
                unsafe { _ = SetForegroundWindow(h) };
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
