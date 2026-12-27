//! La ventana de Windows: la crea, traduce mensajes en acciones y decide cuándo aparece.

use crate::app::{Accion, App, area_de, primer_pedido};
use crate::firmas::Firmante;
use crate::imprimir::EnWindows;
use crate::lienzo::Lienzo;
use crate::preferencias::Preferencias;
use crate::{
    apertura, barra, dinamico, firmas, imprimir, informe, menu, preferencias, tema, textos,
};
use pidi_nucleo::firmas::Dictamen;
use pidi_nucleo::tiempos::{self, marcar};
use pidi_nucleo::{Respuesta, Trabajador};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::DRAWITEMSTRUCT;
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
    de_fabrica: bool,
    efecto: bool,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RECIBIDOS: RefCell<Option<mpsc::Receiver<Aviso>>> = const { RefCell::new(None) };
    static OPCIONES: RefCell<Opciones> = RefCell::default();
    /// De qué punto de la pantalla sale la página, si se quiere el efecto.
    static EFECTO: Cell<Option<POINT>> = const { Cell::new(None) };
    static FALLO_IMPRESION: Cell<bool> = const { Cell::new(false) };
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// Ya está en la pantalla, pero el compositor la tiene tapada.
    static LISTA: Cell<bool> = const { Cell::new(false) };
    /// Cómo se va a ver la ventana con el tamaño que está por tomar.
    static ADELANTADO: RefCell<Option<Lienzo>> = const { RefCell::new(None) };
    /// Se está arrastrando un borde de la ventana.
    static ESTIRANDO: Cell<bool> = const { Cell::new(false) };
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
            Some("--de-fabrica") => o.de_fabrica = true,
            Some("--efecto") => o.efecto = true,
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
    a_toda_velocidad(true);
    // Windows carga las letras de la barra mientras se hace todo lo demás.
    std::thread::spawn(|| unsafe {
        let dc = GetDC(None);
        barra::ensayar(dc, HWND::default(), 800, GetDpiForSystem());
        ReleaseDC(None, dc);
        marcar("letras_cargadas");
    });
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
    let gustos = if opciones.de_fabrica { Preferencias::default() } else { preferencias::leer() };
    if gustos.efecto || opciones.efecto {
        let mut p = POINT::default();
        unsafe { _ = GetCursorPos(&mut p) };
        EFECTO.set(Some(p));
    }
    let abierto = opciones.documento.clone().map(|ruta| {
        (ruta.clone(), trabajador.abrir(ruta, primer_pedido(area, gustos.presentacion)))
    });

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
    APP.set(Some(App::nueva(hwnd, trabajador, supuesta, gustos, abierto)));
    con_app(|a| a.medir(area));
    // Mostrarla cuesta: se hace mientras PDFium trabaja, para que al llegar la página solo falte
    // pintarla.
    preparar(hwnd);
    marcar("ventana_preparada");
    pintar_fondo(hwnd);
    // La primera vez que se usa una letra, Windows la carga: mejor ahora, que se espera a PDFium.
    unsafe {
        let dc = GetDC(Some(hwnd));
        con_app(|a| a.ensayar_barra(dc));
        ReleaseDC(Some(hwnd), dc);
    }
    pintar_tapada(hwnd);
    marcar("barra_ensayada");
    if sin_documento {
        con_app(App::dar_bienvenida);
        aparecer(hwnd);
    }
    recibir(hwnd);

    atender_mensajes(hwnd);
    // Cerrar también es instantáneo: no espera a que PDFium termine una página ni a que libere
    // memoria. Pidi solo lee, así que no hay nada por guardar; lo único que se termina es lo que se
    // mandó a imprimir.
    con_app(|a| a.esperar_impresiones());
    unsafe { _ = TerminateProcess(GetCurrentProcess(), 0) };
}

/// Hasta que se cierre. Mientras la página se desliza, un paso por cada cuadro de la pantalla.
fn atender_mensajes(hwnd: HWND) {
    let mut m = MSG::default();
    let despachar = |m: &MSG| unsafe {
        if !atajo(hwnd, m) {
            _ = TranslateMessage(m);
            DispatchMessageW(m);
        }
    };
    unsafe {
        loop {
            if con_app(|a| a.en_movimiento()) != Some(true) {
                if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                    return;
                }
                despachar(&m);
                continue;
            }
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return;
                }
                despachar(&m);
            }
            con_app(App::avanzar);
            _ = UpdateWindow(hwnd);
            let antes = Instant::now();
            _ = DwmFlush();
            if antes.elapsed() < Duration::from_millis(1) {
                std::thread::sleep(Duration::from_millis(4)); // sin compositor no hay ritmo
            }
        }
    }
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
        vestir(hwnd);
        Ok(hwnd)
    }
}

/// Windows puede bajarle la velocidad a un programa que todavía no está al frente, y Pidi pasa al
/// frente recién después de mostrar la página. Sin eso, un escaneo se dibuja 5 ms antes. Con `false`
/// vuelve a decidir Windows.
fn a_toda_velocidad(si: bool) {
    let e = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: if si { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 },
        StateMask: 0,
    };
    let (dato, largo) = ((&raw const e).cast(), size_of_val(&e) as u32);
    unsafe {
        _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, dato, largo);
    }
}

/// Los colores de lo que dibuja Windows. Con el suyo, la barra de título ocupa también la línea del
/// borde. Hay programas que hacen invisible ese borde, y ahí quedaba más ancha que el contenido. Con
/// uno propio quedan al ras.
fn vestir(hwnd: HWND) {
    let t = tema::actual();
    atributo(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, t.oscuro);
    let (color, largo) = ((&raw const t.barra).cast(), size_of::<COLORREF>() as u32);
    unsafe { _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, color, largo) };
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
        mostrar(hwnd);
    }
}

/// Activarla es lo más caro de mostrar una ventana: Windows avisa a los demás programas y carga lo
/// necesario para escribir. Por eso se activa recién cuando la página ya está a la vista.
fn mostrar(hwnd: HWND) {
    let mut inicio = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    unsafe {
        GetStartupInfoW(&mut inicio);
        let pedido = SHOW_WINDOW_CMD(inicio.wShowWindow as i32);
        let comun = !inicio.dwFlags.contains(STARTF_USESHOWWINDOW)
            || matches!(pedido, SW_SHOWNORMAL | SW_SHOW | SW_SHOWDEFAULT);
        if comun {
            _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let modo = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            _ = SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, modo);
        } else {
            // Un acceso directo puede pedirla maximizada o minimizada.
            _ = ShowWindow(hwnd, SW_SHOWDEFAULT);
        }
    }
}

/// El compositor tarda hasta un cuadro en recibir por primera vez lo que pinta una ventana, y si se
/// destapa antes se ve lo que hay detrás. Pintar algo cuanto antes le da ese tiempo.
fn pintar_fondo(hwnd: HWND) {
    if LISTA.get() {
        let mut r = RECT::default();
        unsafe {
            _ = GetClientRect(hwnd, &mut r);
            let dc = GetDC(Some(hwnd));
            FillRect(dc, &r, tema::actual().pincel_fondo);
            ReleaseDC(Some(hwnd), dc);
            _ = GdiFlush();
        }
    }
}

/// Al destaparla, a veces el compositor todavía no recibió lo último que se pintó: que al menos
/// tenga la barra y la hoja en blanco.
fn pintar_tapada(hwnd: HWND) {
    if LISTA.get() && !VISIBLE.get() {
        unsafe {
            let dc = GetDC(Some(hwnd));
            con_app(|a| a.pintar(dc, 0));
            ReleaseDC(Some(hwnd), dc);
            _ = GdiFlush();
        }
    }
}

/// Pinta la ventana y la destapa, así que el primer cuadro que se ve es el de la página y no una
/// ventana en blanco.
fn aparecer(hwnd: HWND) {
    if VISIBLE.replace(true) {
        return;
    }
    unsafe {
        let tapada = LISTA.replace(true);
        if !tapada {
            mostrar(hwnd);
        }
        let minimizada = IsIconic(hwnd).as_bool();
        if !minimizada {
            // El título ya sale con el color de la ventana activa.
            DefWindowProcW(hwnd, WM_NCACTIVATE, WPARAM(1), LPARAM(0));
        }
        let normal = tapada && !minimizada && !IsZoomed(hwnd).as_bool();
        let vuelo = EFECTO.take().filter(|_| normal).and_then(|desde| volar(hwnd, desde));
        if vuelo.is_none() {
            _ = InvalidateRect(Some(hwnd), None, false);
            _ = UpdateWindow(hwnd);
            _ = GdiFlush();
        }
        if con_app(|a| a.hay_pagina()) == Some(true) {
            marcar("cuadro_entregado_a_gdi");
        }
        atributo(hwnd, DWMWA_CLOAK, false);
        marcar("ventana_destapada");
        if vuelo.is_some() {
            // El relevo no se nota si la ventana ya está debajo. Lo que se pinta puede llegar un
            // cuadro después que lo demás.
            _ = DwmFlush();
            _ = DwmFlush();
        }
        drop(vuelo);
        // Los controles y la activación van después de este cuadro.
        _ = PostMessageW(Some(hwnd), WM_BARRA, WPARAM(!minimizada as usize), LPARAM(0));
    }
}

/// Hace crecer la página desde ese punto. Al volver, la ventana está pintada pero sigue tapada.
fn volar(hwnd: HWND, desde: POINT) -> Option<apertura::Vuelo> {
    let hoja = con_app(|a| a.hojas_visibles()).flatten()?;
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut r).ok()?;
        let dc = GetDC(Some(hwnd));
        let dibujo = con_app(|a| Lienzo::nuevo(dc, r, |dc| a.pintar(dc, 0)));
        let vuelo = dibujo.and_then(|dibujo| {
            // Mientras la página vuela, su lugar está vacío.
            dibujo.entregar(dc);
            FillRect(dc, &hoja, tema::actual().pincel_fondo);
            _ = ValidateRect(Some(hwnd), None);
            _ = GdiFlush();
            marcar("inicio_efecto");
            let vuelo = apertura::volar(hwnd, desde, &dibujo, hoja, GetDpiForWindow(hwnd)).ok();
            dibujo.entregar(dc);
            _ = GdiFlush();
            vuelo
        });
        ReleaseDC(Some(hwnd), dc);
        vuelo
    }
}

/// Atiende las respuestas del hilo de PDFium.
fn recibir(hwnd: HWND) {
    let nuevas: Vec<Aviso> =
        RECIBIDOS.with_borrow(|r| r.as_ref().map(|r| r.try_iter().collect()).unwrap_or_default());
    for a in nuevas {
        if atender(a) {
            aparecer(hwnd);
            anotar(hwnd);
        }
    }
    if FALLO_IMPRESION.replace(false) {
        decir(hwnd, textos::NO_SE_IMPRIMIO);
    }
}

/// Devuelve si ya hay algo que mostrar.
fn atender(a: Aviso) -> bool {
    match a {
        Aviso::Firma(turno, d, falta, quienes) => {
            con_app(|a| a.firma_comprobada(turno, &d, falta, quienes));
            false
        }
        Aviso::Motor(Respuesta::Impresa { bien }) => {
            if !bien {
                FALLO_IMPRESION.set(true);
            }
            false
        }
        Aviso::Motor(r) => {
            if matches!(r, Respuesta::Pagina { .. }) {
                marcar("respuesta_recibida");
            }
            let ubica = matches!(r, Respuesta::Lugar { .. });
            let listo = con_app(|a| a.recibir(r)).unwrap_or(false);
            if ubica && !listo {
                pintar_tapada(HWND(VENTANA.load(Ordering::SeqCst) as _));
            }
            listo
        }
    }
}

fn decir(hwnd: HWND, texto: &str) {
    unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(texto), w!("Pidi"), MB_OK | MB_ICONWARNING) };
}

/// La ventana va a tener ese tamaño. Se dibuja la página antes de que cambie, así pasa de un cuadro
/// nítido al siguiente sin mostrar los intermedios.
fn anticipar(hwnd: HWND, cliente: &RECT) {
    let ppp = unsafe { GetDpiForWindow(hwnd) };
    let area = area_de(cliente.right - cliente.left, cliente.bottom - cliente.top, ppp);
    let paciencia = con_app(|a| {
        a.medir(area);
        a.paciencia()
    });
    let Some(paciencia) = paciencia else { return };
    // Mientras se arrastra el borde importa más seguir a la mano.
    if let Some(plazo) = paciencia.filter(|_| !ESTIRANDO.get()) {
        while con_app(|a| a.paciencia().is_some()) == Some(true) {
            let queda = plazo.saturating_duration_since(Instant::now());
            let aviso = RECIBIDOS.with_borrow(|r| r.as_ref()?.recv_timeout(queda).ok());
            match aviso {
                Some(a) => _ = atender(a),
                None => break,
            }
        }
    }
    let r = RECT {
        left: 0,
        top: 0,
        right: cliente.right - cliente.left,
        bottom: cliente.bottom - cliente.top,
    };
    unsafe {
        let dc = GetDC(Some(hwnd));
        ADELANTADO.set(con_app(|a| Lienzo::nuevo(dc, r, |dc| a.pintar(dc, 0))));
        ReleaseDC(Some(hwnd), dc);
    }
}

/// Apenas la ventana cambia de tamaño, le pone lo que ya estaba dibujado.
fn entregar(hwnd: HWND) {
    let Some(l) = ADELANTADO.take() else { return };
    let mut r = RECT::default();
    unsafe {
        _ = GetClientRect(hwnd, &mut r);
        if l.lugar() == r {
            // Este contexto no esquiva los controles: también están en el dibujo.
            let dc = GetDCEx(Some(hwnd), None, DCX_CACHE);
            l.entregar(dc);
            ReleaseDC(Some(hwnd), dc);
            _ = GdiFlush();
        }
    }
}

/// La ventana ya tiene otro tamaño: los controles van a su lugar nuevo.
fn cambiar_tamano(hwnd: HWND) {
    let Some(area) = area_real(hwnd) else { return };
    entregar(hwnd);
    con_app(|a| {
        a.medir(area);
        a.reacomodar();
    });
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
        (_, VK_P) => Accion::Imprimir,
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
        Accion::Imprimir => mandar_a_imprimir(hwnd),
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

fn mandar_a_imprimir(hwnd: HWND) {
    let (nombre, paginas, actual) = match con_app(|a| a.para_imprimir()).flatten() {
        Some(Ok(que)) => que,
        Some(Err(())) => return decir(hwnd, textos::NO_IMPRIMIBLE),
        None => return,
    };
    let Some((cuales, dc)) = imprimir::elegir(hwnd, paginas, actual) else { return };
    match EnWindows::empezar(dc, &nombre, None) {
        Ok(impresora) => _ = con_app(|a| a.imprimir(cuales, Box::new(impresora))),
        // Quien cancela al elegir dónde guardar ya sabe que no se imprimió.
        Err(ERROR_CANCELLED | ERROR_PRINT_CANCELLED) => {}
        Err(_) => decir(hwnd, textos::NO_SE_IMPRIMIO),
    }
}

/// Qué mano corresponde en ese punto de la ventana, si hay algo para mover.
fn mano(hwnd: HWND, y: i32) -> Option<HCURSOR> {
    let sirve = con_app(|a| a.en_la_pagina(y) && a.se_mueve()) == Some(true);
    let cual = if ARRASTRE.get().is_some() { 3 } else { 2 };
    sirve.then(|| unsafe {
        let lado = GetSystemMetricsForDpi(SM_CXCURSOR, GetDpiForWindow(hwnd));
        let modulo = GetModuleHandleW(None).ok()?;
        let nombre = PCWSTR(cual as _);
        LoadImageW(Some(modulo.into()), nombre, IMAGE_CURSOR, lado, lado, LR_SHARED)
            .ok()
            .map(|h| HCURSOR(h.0))
    })?
}

fn raton(hwnd: HWND) -> POINT {
    let mut p = POINT::default();
    unsafe {
        _ = GetCursorPos(&mut p);
        _ = ScreenToClient(hwnd, &mut p);
    }
    p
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
            if wp.0 != 0 && unsafe { !SetForegroundWindow(h).as_bool() } {
                // Windows no la dejó pasar al frente: que el título no diga lo contrario.
                unsafe { DefWindowProcW(h, WM_NCACTIVATE, WPARAM(0), LPARAM(0)) };
            }
            a_toda_velocidad(false);
            con_app(App::poner_barra);
            // Al maximizar, la animación de Windows tapa el cuadro en que el tamaño ya cambió y el
            // contenido todavía no.
            atributo(h, DWMWA_TRANSITIONS_FORCEDISABLED, false);
            dinamico::aceptar_arrastre(h);
        }
        WM_NCPAINT => {
            entregar(h);
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        WM_ERASEBKGND => {
            entregar(h);
            return LRESULT(1);
        }
        WM_PAINT => unsafe {
            let mut p = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut p);
            // Tapada no hace falta: se pinta entera al destaparla.
            if VISIBLE.get() {
                con_app(|a| a.pintar(dc, p.rcPaint.top));
            }
            _ = EndPaint(h, &p);
        },
        WM_NCCALCSIZE if wp.0 != 0 && VISIBLE.get() => unsafe {
            DefWindowProcW(h, msg, wp, lp);
            if !IsIconic(h).as_bool() {
                // SAFETY: con este mensaje, `lp` es un NCCALCSIZE_PARAMS, y Windows ya dejó en el
                // primer rectángulo el lugar para el contenido.
                anticipar(h, &(*(lp.0 as *const NCCALCSIZE_PARAMS)).rgrc[0]);
            }
            // Lo que había no se copia: iría a parar a otro lado.
            return LRESULT(WVR_REDRAW as isize);
        },
        WM_SIZE => cambiar_tamano(h),
        WM_ENTERSIZEMOVE => ESTIRANDO.set(true),
        WM_EXITSIZEMOVE => ESTIRANDO.set(false),
        WM_DPICHANGED => unsafe {
            // SAFETY: con este mensaje, Windows manda el rectángulo que conviene.
            let r = *(lp.0 as *const RECT);
            let (w, alto) = (r.right - r.left, r.bottom - r.top);
            _ = SetWindowPos(h, None, r.left, r.top, w, alto, SWP_NOZORDER | SWP_NOACTIVATE);
            cambiar_tamano(h);
        },
        WM_GETMINMAXINFO => unsafe {
            let k = GetDpiForWindow(h).max(96) as i32;
            // SAFETY: con este mensaje, `lp` es un MINMAXINFO.
            let m = &mut *(lp.0 as *mut MINMAXINFO);
            m.ptMinTrackSize = POINT { x: barra::ANCHO_MINIMO * k / 96, y: 320 * k / 96 };
        },
        WM_TIMER if wp.0 == T_ESPERA => {
            unsafe { _ = KillTimer(Some(h), T_ESPERA) };
            con_app(App::espera_cumplida);
            aparecer(h);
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
                vestir(h);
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
            let (x, y) = punto(lp);
            con_app(App::frenar);
            if mano(h, y).is_some() {
                SetCapture(h);
                ARRASTRE.set(Some((x, y)));
                SetCursor(mano(h, y));
            }
        },
        WM_SETCURSOR if wp.0 == h.0 as usize && lp.0 as u16 as u32 == HTCLIENT => {
            match mano(h, raton(h).y) {
                Some(c) => unsafe { _ = SetCursor(Some(c)) },
                None => return unsafe { DefWindowProcW(h, msg, wp, lp) },
            }
            return LRESULT(1);
        }
        WM_CONTEXTMENU => {
            let (mut x, mut y) = punto(lp);
            if (x, y) == (-1, -1) {
                // Con el teclado: arriba a la izquierda de la página.
                let mut p = POINT { x: 24, y: barra::alto(unsafe { GetDpiForWindow(h) }) + 24 };
                unsafe { _ = ClientToScreen(h, &mut p) };
                (x, y) = (p.x, p.y);
            }
            let hay = con_app(|a| (a.para_imprimir().is_some(), a.gustos()));
            let Some((hay, gustos)) = hay else { return LRESULT(0) };
            if let Some(a) = menu::elegir(h, POINT { x, y }, hay, &gustos) {
                hacer(h, a);
            }
        }
        WM_MOUSEMOVE => {
            if let Some((x0, y0)) = ARRASTRE.get() {
                let (x, y) = punto(lp);
                ARRASTRE.set(Some((x, y)));
                con_app(|a| a.mover(x - x0, y - y0));
            }
        }
        WM_LBUTTONUP => unsafe { _ = ReleaseCapture() },
        WM_CAPTURECHANGED => {
            if ARRASTRE.take().is_some() {
                unsafe { SetCursor(mano(h, raton(h).y).or(LoadCursorW(None, IDC_ARROW).ok())) };
            }
        }
        WM_DROPFILES => {
            if let Some(ruta) = dinamico::archivo_soltado(wp.0 as _) {
                con_app(|a| a.abrir(ruta));
                unsafe { _ = SetForegroundWindow(h) };
            }
        }
        WM_CLOSE => {
            // Cerrar es instantáneo.
            atributo(h, DWMWA_TRANSITIONS_FORCEDISABLED, true);
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
