//! La ventana de Windows: la crea, traduce mensajes en acciones y decide cuándo aparece.

use crate::app::{Accion, App, Sigue, Unidad, area_de, primer_pedido};
use crate::firmas::Firmante;
use crate::imprimir::EnWindows;
use crate::lienzo::Lienzo;
use crate::preferencias::Preferencias;
use crate::{
    apertura, barra, buscador, dinamico, disenos, firmador, firmas, imprimir, indice, informe,
    menu, portapapeles, predeterminado, preferencias, tema, textos,
};
use pidi_nucleo::complemento::{Medio, Noticia};
use pidi_nucleo::copia::NoSeGuardo;
use pidi_nucleo::firmas::Dictamen;
use pidi_nucleo::formato::Copiado;
use pidi_nucleo::texto::Destino;
use pidi_nucleo::tiempos::{self, marcar};
use pidi_nucleo::tienda;
use pidi_nucleo::{Respuesta, Salida, Trabajador};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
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
/// Mientras se elige texto con el ratón fuera de la página.
const T_PERSEGUIR: usize = 2;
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
    /// Del complemento que firma, con el número de esa vez. `None` si terminó.
    Firmador(u64, Option<Noticia>),
    /// Terminó de guardarse una copia, o falló.
    Guardada(Resultado),
}

type Resultado = std::result::Result<(), NoSeGuardo>;

#[derive(Default)]
struct Opciones {
    documento: Option<PathBuf>,
    tiempos: Option<PathBuf>,
    salir: bool,
    de_fabrica: bool,
    efecto: bool,
    idioma: Option<String>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RECIBIDOS: RefCell<Option<mpsc::Receiver<Aviso>>> = const { RefCell::new(None) };
    /// Para los hilos que se crean después.
    static ENVIAR: RefCell<Option<mpsc::Sender<Aviso>>> = const { RefCell::new(None) };
    /// Avisa cuando el compositor ya recogió lo primero que se pintó.
    static RECOGIDO: RefCell<Option<mpsc::Receiver<()>>> = const { RefCell::new(None) };
    static OPCIONES: RefCell<Opciones> = RefCell::default();
    /// De qué punto de la pantalla sale la página, si se quiere el efecto.
    static EFECTO: Cell<Option<POINT>> = const { Cell::new(None) };
    /// Las copias que se están guardando.
    static GUARDANDO: RefCell<Vec<JoinHandle<()>>> = const { RefCell::new(vec![]) };
    /// Cómo salieron las que ya terminaron.
    static GUARDADAS: RefCell<Vec<Resultado>> = const { RefCell::new(vec![]) };
    /// Lo que llegó para copiar.
    static COPIADO: RefCell<Option<Option<Copiado>>> = const { RefCell::new(None) };
    /// Cómo salió la última impresión, si no salió bien.
    static FALLO_IMPRESION: Cell<Option<Salida>> = const { Cell::new(None) };
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    /// Ya está en la pantalla, pero el compositor la tiene tapada.
    static LISTA: Cell<bool> = const { Cell::new(false) };
    /// Cómo se va a ver la ventana con el tamaño que está por tomar.
    static ADELANTADO: RefCell<Option<Lienzo>> = const { RefCell::new(None) };
    /// Se está arrastrando un borde de la ventana.
    static ESTIRANDO: Cell<bool> = const { Cell::new(false) };
    /// Última posición del ratón mientras arrastra la página.
    static ARRASTRE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// Si la movió, o fue solo un clic.
    static ARRASTRO: Cell<bool> = const { Cell::new(false) };
    /// Se está arrastrando el aviso de la firma.
    static LLEVANDO: Cell<bool> = const { Cell::new(false) };
    /// Cuántas veces se empezó a firmar.
    static FIRMAS: Cell<u64> = const { Cell::new(0) };
    /// La copia recién firmada, que falta mostrar.
    static FIRMADO: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Se está eligiendo texto.
    static ELIGIENDO: Cell<bool> = const { Cell::new(false) };
    /// Dónde se apretó un enlace. Recién se lo sigue al soltarlo ahí mismo.
    static ENLACE: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
    /// Se apretó el botón en la bienvenida: al soltarlo se elige qué abrir.
    static INVITADO: Cell<bool> = const { Cell::new(false) };
    /// El último clic y cuántos van seguidos en el mismo lugar.
    static CLICS: Cell<(u32, i32, i32, u32)> = const { Cell::new((0, 0, 0, 0)) };
    /// Se pidió cerrar, pero falta que llegue lo que se mandó a copiar.
    static CERRAR_AL_COPIAR: Cell<bool> = const { Cell::new(false) };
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
            Some("--idioma") => o.idioma = args.next().and_then(|i| i.into_string().ok()),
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
    textos::elegir_idioma(opciones.idioma.as_deref());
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
    ENVIAR.set(Some(tx.clone()));
    let pdfium = std::env::current_exe().unwrap_or_default().with_file_name("pdfium.dll");
    let trabajador = Trabajador::nuevo(pdfium, move |r| {
        let Respuesta::Firmas { turno, firmas, archivo, contrasena } = r else {
            return mandar(&tx, Aviso::Motor(r));
        };
        // Leer el archivo entero puede tardar: que no frene ni a PDFium ni a la ventana.
        let tx = tx.clone();
        std::thread::spawn(move || {
            firmas::revisar(&firmas, archivo, &contrasena, |d, falta, quienes| {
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
    let abierto = opciones
        .documento
        .clone()
        .map(|ruta| (ruta.clone(), trabajador.abrir(ruta, primer_pedido(area, &gustos))));

    let hwnd = match crear(&marco) {
        Ok(h) => h,
        Err(e) => {
            let texto = HSTRING::from(format!("{}\n\n{e}", textos::sin_ventana()));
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
        con_app(App::empezar_logo);
    }
    recibir(hwnd);

    atender_mensajes(hwnd);
    // Cerrar también es instantáneo: no espera a que PDFium termine una página ni a que libere
    // memoria. Lo único que se termina es lo que se mandó a imprimir y las copias que se guardan.
    con_app(|a| a.esperar_impresiones());
    esperar_copias();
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
    // Con menos que el mínimo, Windows la agrandaría y habría que pedir la página otra vez.
    let minimo = barra::ancho_minimo() * unsafe { GetDpiForSystem() } as i32 / 96;
    let w = (h * 95 / 100).min(ancho * 96 / 100).max(minimo);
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

/// El compositor tarda un cuadro en recibir por primera vez lo que pinta una ventana, y si se
/// destapa antes se ve lo que hay detrás. Se pinta algo cuanto antes, y otro hilo espera ese cuadro
/// mientras PDFium trabaja.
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
        let (avisar, recogido) = mpsc::channel();
        std::thread::spawn(move || {
            unsafe { _ = DwmFlush() };
            _ = avisar.send(());
        });
        RECOGIDO.set(Some(recogido));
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
        ponerse_al_dia();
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
        if let Some(recogido) = RECOGIDO.take() {
            // Con un límite, por si el compositor no responde.
            _ = recogido.recv_timeout(Duration::from_millis(50));
        }
        if ponerse_al_dia() && vuelo.is_none() {
            _ = UpdateWindow(hwnd);
            _ = GdiFlush();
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

fn otro_aviso() -> Option<Aviso> {
    RECIBIDOS.with_borrow(|r| r.as_ref()?.try_recv().ok())
}

/// Lo que ya llegó, sin esperar nada: el índice viene justo después de la página, y así sale en el
/// mismo cuadro que ella. Devuelve si había algo.
fn ponerse_al_dia() -> bool {
    let mut hubo = false;
    while let Some(a) = otro_aviso() {
        atender(a);
        hubo = true;
    }
    hubo
}

/// Atiende las respuestas del hilo de PDFium.
fn recibir(hwnd: HWND) {
    // De a uno: `aparecer` también los mira, y tienen que atenderse en orden.
    while let Some(a) = otro_aviso() {
        if atender(a) {
            aparecer(hwnd);
            anotar(hwnd);
        }
    }
    if let Some(copiado) = COPIADO.take() {
        match copiado {
            Some(c) if portapapeles::poner(hwnd, &c).is_ok() => {}
            Some(_) => decir(hwnd, textos::no_se_copio()),
            None => decir(hwnd, textos::demasiado_para_copiar()),
        }
        if CERRAR_AL_COPIAR.get() {
            unsafe { _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
    }
    if let Some(ruta) = FIRMADO.take() {
        con_app(|a| a.abrir_copia(ruta));
    }
    for r in GUARDADAS.take() {
        decir_de_la_copia(hwnd, r);
    }
    match FALLO_IMPRESION.take() {
        Some(Salida::Cambio) => decir(hwnd, textos::cambio_al_imprimir()),
        Some(_) => decir(hwnd, textos::no_se_imprimio()),
        None => {}
    }
}

/// Devuelve si ya hay algo que mostrar.
fn atender(a: Aviso) -> bool {
    match a {
        Aviso::Guardada(r) => {
            GUARDADAS.with_borrow_mut(|g| g.push(r));
            false
        }
        Aviso::Firma(turno, d, falta, quienes) => {
            con_app(|a| a.firma_comprobada(turno, &d, falta, quienes));
            false
        }
        Aviso::Firmador(numero, n) => {
            if n.is_none() {
                // Mientras pide el PIN la deja apagada: si se cayó, que no quede así.
                let hwnd = HWND(VENTANA.load(Ordering::SeqCst) as _);
                unsafe { _ = EnableWindow(hwnd, true) };
            }
            if let Some(Sigue::Abrir(ruta)) = con_app(|a| a.noticia(numero, n)) {
                FIRMADO.set(Some(ruta));
            }
            false
        }
        Aviso::Motor(Respuesta::Impresa { como }) => {
            if como != Salida::Bien {
                FALLO_IMPRESION.set(Some(como));
            }
            false
        }
        Aviso::Motor(Respuesta::Copia { turno, copiado }) => {
            if con_app(|a| a.llego_copia(turno)) == Some(true) {
                COPIADO.set(Some(copiado));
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
    // AltGr llega como Ctrl+Alt: con eso se escriben la @ y otros signos.
    if apretada(VK_MENU) {
        return false;
    }
    let en = |id| m.hwnd == barra::control(hwnd, id);
    if tecla == VK_TAB && !ctrl {
        barra::tabular(hwnd, mayus);
        return true;
    }
    let en_campo = en(barra::CAMPO) || en(barra::CLAVE) || en(barra::BUSCADO);
    if en_campo && ctrl {
        match tecla {
            // Son del campo, y Windows los atiende.
            VK_C | VK_V | VK_X | VK_Z => return false,
            VK_A => {
                barra::escribir_en(m.hwnd);
                return true;
            }
            VK_BACK => return true, // escribiría un cuadradito
            _ => {}
        }
    }
    if en_campo && !ctrl {
        let accion = match tecla {
            VK_F3 => None,
            VK_ESCAPE if en(barra::CLAVE) => None,
            VK_PRIOR | VK_NEXT => {
                if !en(barra::BUSCADO) {
                    unsafe { _ = SetFocus(Some(hwnd)) };
                }
                None
            }
            VK_RETURN if en(barra::CLAVE) => Some(Accion::Entrar),
            VK_RETURN if en(barra::BUSCADO) && mayus => Some(Accion::HallazgoAnterior),
            VK_RETURN if en(barra::BUSCADO) => Some(Accion::HallazgoSiguiente),
            VK_ESCAPE if en(barra::BUSCADO) => Some(Accion::DejarDeBuscar),
            VK_RETURN | VK_ESCAPE if en(barra::CAMPO) => {
                let n = barra::numero(hwnd).filter(|_| tecla == VK_RETURN);
                con_app(|a| a.saltar(n));
                unsafe { _ = SetFocus(Some(hwnd)) };
                return true;
            }
            _ => return false,
        };
        if let Some(a) = accion {
            hacer(hwnd, a);
            return true;
        }
    }
    if en(barra::LISTA_INDICE) && !ctrl {
        match tecla {
            VK_RETURN | VK_SPACE => hacer(hwnd, Accion::IrAlMarcador),
            VK_ESCAPE => hacer(hwnd, Accion::Marcadores),
            VK_LEFT | VK_RIGHT => _ = indice::con_flecha(hwnd, tecla),
            // Las demás de moverse las atiende la lista.
            VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT => return false,
            _ => return otro_atajo(hwnd, tecla, ctrl, mayus, false),
        }
        return true;
    }
    if let Some(n) = disenos::con_flecha(hwnd, tecla) {
        // Con las flechas se mira: para cargar la firma hay que apretar.
        if disenos::se_puede(n) {
            hacer(hwnd, Accion::Diseno(n));
        }
        return true;
    }
    if m.hwnd != hwnd && !en_campo && matches!(tecla, VK_SPACE | VK_RETURN) {
        // Sobre un botón, lo aprietan. La barra espaciadora ya lo hace sola.
        if tecla == VK_RETURN {
            unsafe { SendMessageW(m.hwnd, BM_CLICK, None, None) };
        }
        return tecla == VK_RETURN;
    }
    if m.hwnd == hwnd && con_app(|a| a.colocando()) == Some(true) {
        let hacia = match tecla {
            VK_LEFT => Some((-1, 0)),
            VK_RIGHT => Some((1, 0)),
            VK_UP => Some((0, -1)),
            VK_DOWN => Some((0, 1)),
            _ => None,
        };
        if let Some((x, y)) = hacia {
            hacer(hwnd, Accion::EmpujarAviso(x, y, mayus));
            return true;
        }
        if tecla == VK_RETURN {
            hacer(hwnd, Accion::SeguirFirma);
            return true;
        }
    }
    otro_atajo(hwnd, tecla, ctrl, mayus, en_campo)
}

/// Las que valen igual en toda la ventana.
fn otro_atajo(hwnd: HWND, tecla: VIRTUAL_KEY, ctrl: bool, mayus: bool, en_campo: bool) -> bool {
    // Los de Ctrl son los que usan todos los programas. Las letras solas siguen al idioma.
    let letras = textos::letras();
    let es = |letra: u8| tecla.0 == letra as u16;
    let accion = match (ctrl, tecla) {
        (true, VK_O) => Accion::Abrir,
        (false, VK_RETURN) if con_app(|a| a.en_bienvenida()) == Some(true) => Accion::Abrir,
        (true, VK_W | VK_Q) => Accion::Cerrar,
        (true, VK_G) => Accion::IrAPagina,
        (true, VK_F) => Accion::Buscar,
        (_, VK_F3) if mayus => Accion::HallazgoAnterior,
        (_, VK_F3) => Accion::HallazgoSiguiente,
        (true, VK_C | VK_INSERT) => Accion::Copiar,
        (true, VK_A) => Accion::SeleccionarTodo,
        (false, VK_ESCAPE) => Accion::Soltar,
        (_, VK_P) => Accion::Imprimir,
        // También con Mayús.
        (true, VK_S) => Accion::GuardarComo,
        // Ctrl+B es buscar en los programas en español, y los marcadores en los navegadores.
        (_, _) if es(letras.buscar) => Accion::Buscar,
        (_, _) if es(letras.marcadores) => Accion::Marcadores,
        (false, _) if es(letras.firmar) => Accion::Firmar,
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
            if let Some(f) = con_app(|a| a.firma_dicha()).flatten() {
                match barra::elegir_en_la_franja(hwnd, &f) {
                    Some(barra::DeLaFranja::Firmante(i)) => firmas::mostrar(hwnd, &f.firmantes[i]),
                    // Pidi no instala nada: en quién confiar lo decide cada persona.
                    Some(barra::DeLaFranja::InstalarCertificados) => {
                        let pagina = textos::pagina_certificados();
                        if dinamico::abrir_direccion(hwnd, pagina).is_err() {
                            decir(hwnd, textos::sin_navegador());
                        }
                    }
                    None => {}
                }
            }
            unsafe { _ = SetFocus(Some(hwnd)) };
        }
        Accion::Imprimir => mandar_a_imprimir(hwnd),
        Accion::GuardarComo => guardar_como(hwnd),
        Accion::Copiar => {
            if con_app(App::copiar) == Some(false) {
                decir(hwnd, textos::no_copiable());
            }
        }
        Accion::Buscar => abrir_buscador(hwnd),
        Accion::Marcadores => alternar_indice(hwnd),
        Accion::IrAlMarcador => _ = con_app(App::ir_al_marcador),
        // F3 sin haber buscado nada empieza a buscar.
        Accion::HallazgoSiguiente | Accion::HallazgoAnterior if !buscador::abierto(hwnd) => {
            abrir_buscador(hwnd)
        }
        Accion::DejarDeBuscar => {
            buscador::cerrar(hwnd);
            con_app(|a| {
                a.dejar_de_buscar();
                a.colocar_paneles();
            });
        }
        Accion::Firmar => firmar(hwnd),
        Accion::SeguirFirma => {
            if con_app(App::seguir_firma) == Some(false) {
                firmar_de_nuevo(hwnd);
            }
        }
        Accion::ConMedio(m) => {
            if con_app(|a| a.cambiar_medio(m)) == Some(false) {
                firmar_de_nuevo(hwnd);
            }
        }
        Accion::CargarFirma => _ = con_app(App::cargar_firma),
        Accion::Disenos => _ = con_app(App::alternar_disenos),
        Accion::Diseno(n) => _ = con_app(|a| a.elegir_diseno(n)),
        Accion::OpcionesDeFirma => _ = con_app(App::opciones_de_firma),
        Accion::DejarDeFirmar => {
            disenos::cerrar(hwnd);
            con_app(App::desistir_de_firmar);
        }
        Accion::Soltar if con_app(App::desistir_de_firmar) == Some(true) => {}
        Accion::Soltar => {
            if con_app(App::soltar_seleccion) == Some(false) && buscador::abierto(hwnd) {
                hacer(hwnd, Accion::DejarDeBuscar);
            }
        }
        Accion::Entrar => {
            let clave = barra::escrito(barra::control(hwnd, barra::CLAVE));
            con_app(|a| a.entrar(clave));
        }
        Accion::Predeterminado => predeterminado::elegir(hwnd),
        // Se conecta el navegador, y solo si se pide.
        Accion::VerSiHayNueva => {
            // Lo que vino de la Store, lo actualiza la Store.
            let (pagina, si_falla) = match tienda::familia() {
                Some(_) => ("ms-windows-store://downloadsandupdates", textos::sin_tienda()),
                None => (textos::pagina_version(), textos::sin_navegador()),
            };
            if dinamico::abrir_direccion(hwnd, pagina).is_err() {
                decir(hwnd, si_falla);
            }
        }
        Accion::Cerrar => unsafe { _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) },
        Accion::IrAPagina => {
            let campo = barra::campo(hwnd);
            if unsafe { IsWindowEnabled(campo).as_bool() } {
                barra::escribir_en(campo);
            }
        }
        Accion::AlternarFirmaDigital => {
            con_app(|app| app.hacer(a));
            caber(hwnd);
        }
        _ => {
            con_app(|app| app.hacer(a));
        }
    }
}

/// Con otro botón en la barra, la ventana puede haber quedado más angosta que su mínimo. Al ponerle su
/// mismo tamaño, Windows vuelve a preguntarlo.
fn caber(hwnd: HWND) {
    let mut r = RECT::default();
    unsafe {
        if IsZoomed(hwnd).as_bool() || GetWindowRect(hwnd, &mut r).is_err() {
            return;
        }
        let modo = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
        _ = SetWindowPos(hwnd, None, 0, 0, r.right - r.left, r.bottom - r.top, modo);
    }
}

fn alternar_indice(hwnd: HWND) {
    disenos::cerrar(hwnd);
    let con_raton = barra::con_raton();
    con_app(App::alternar_indice);
    // Quien lo abre con el teclado, sigue con el teclado.
    let lista = barra::control(hwnd, barra::LISTA_INDICE);
    if !con_raton && !lista.is_invalid() {
        unsafe { _ = SetFocus(Some(lista)) };
    }
}

fn abrir_buscador(hwnd: HWND) {
    let Some(Some(frase)) = con_app(|a| a.para_imprimir().is_some().then(|| a.para_buscar()))
    else {
        return; // sin documento no hay dónde
    };
    disenos::cerrar(hwnd);
    buscador::abrir(hwnd, &frase);
    con_app(|a| {
        a.colocar_paneles();
        a.soltar_seleccion(); // taparía al resultado
        a.buscar(buscador::escrito(hwnd));
    });
}

/// Empieza a firmar lo que se está viendo, si el complemento está instalado.
fn firmar(hwnd: HWND) {
    if con_app(|a| a.firmando()) == Some(false) {
        firmar_de_nuevo(hwnd);
    }
}

fn firmar_de_nuevo(hwnd: HWND) {
    let Some(programa) = firmador::ofrecido() else { return };
    let Some((documento, edicion)) = con_app(|a| a.para_firmar()).flatten() else { return };
    let Some(tx) = ENVIAR.with_borrow(Clone::clone) else { return };
    if buscador::abierto(hwnd) {
        hacer(hwnd, Accion::DejarDeBuscar);
    }
    // Desde la lista del índice, Enter iría a un marcador en vez de firmar.
    barra::devolver_foco(hwnd, barra::control(hwnd, barra::LISTA_INDICE));
    let numero = FIRMAS.get() + 1;
    FIRMAS.set(numero);
    let contar = move |n| mandar(&tx, Aviso::Firmador(numero, n));
    match firmador::Firmador::lanzar(&programa, &documento, edicion, hwnd, contar) {
        Ok(f) => _ = con_app(|a| a.empezar_firma(f, numero)),
        Err(_) => decir(hwnd, textos::sin_firmador()),
    }
}

/// Una copia exacta, donde se elija. Lo que se está leyendo sigue siendo el original.
fn guardar_como(hwnd: HWND) {
    let Some(origen) = con_app(|a| a.para_guardar()).flatten() else { return };
    let mut nombre = origen.ruta.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let destino = loop {
        let Some(d) = dinamico::elegir_destino(hwnd, &nombre) else { return };
        if !d.exists() {
            break d;
        }
        // Con la ruta completa, el diálogo vuelve a esa carpeta.
        nombre = d.to_string_lossy().into_owned();
        decir(hwnd, textos::ya_existe());
    };
    let Some(tx) = ENVIAR.with_borrow(Clone::clone) else { return };
    // Aparte: un archivo enorme o un disco lento no frenan la lectura.
    let hilo = std::thread::spawn(move || {
        mandar(&tx, Aviso::Guardada(origen.guardar(&destino)));
    });
    GUARDANDO.with_borrow_mut(|g| {
        g.retain(|h| !h.is_finished());
        g.push(hilo);
    });
}

/// Las que salieron bien no interrumpen.
fn decir_de_la_copia(hwnd: HWND, r: Resultado) {
    let texto = match r {
        Ok(()) => return,
        Err(NoSeGuardo::Cambio) => textos::cambio_al_guardar(),
        Err(NoSeGuardo::YaExiste) => textos::ya_existe(),
        Err(NoSeGuardo::Disco) => textos::no_se_guardo(),
    };
    decir(hwnd, texto);
}

/// Con la ventana ya cerrada. Si alguna falla, igual se dice.
fn esperar_copias() {
    for hilo in GUARDANDO.take() {
        _ = hilo.join();
    }
    while let Some(a) = otro_aviso() {
        if let Aviso::Guardada(r) = a {
            decir_de_la_copia(HWND::default(), r);
        }
    }
}

fn mandar_a_imprimir(hwnd: HWND) {
    let (nombre, paginas, actual) = match con_app(|a| a.para_imprimir()).flatten() {
        Some(Ok(que)) => que,
        Some(Err(())) => return decir(hwnd, textos::no_imprimible()),
        None => return,
    };
    let Some((cuales, dc)) = imprimir::elegir(hwnd, paginas, actual) else { return };
    match EnWindows::empezar(dc, &nombre, None) {
        Ok(impresora) => _ = con_app(|a| a.imprimir(cuales, Box::new(impresora))),
        // Quien cancela al elegir dónde guardar ya sabe que no se imprimió.
        Err(ERROR_CANCELLED | ERROR_PRINT_CANCELLED) => {}
        Err(_) => decir(hwnd, textos::no_se_imprimio()),
    }
}

/// Qué cursor corresponde en ese punto de la ventana. `None` si es la flecha.
fn cursor(hwnd: HWND, (x, y): (i32, i32)) -> Option<HCURSOR> {
    let agarrada = ARRASTRE.get().is_some();
    if !agarrada
        && !ELIGIENDO.get()
        && let Some(c) = con_app(|a| a.cursor_del_aviso(x, y)).flatten()
    {
        return unsafe { LoadCursorW(None, c).ok() };
    }
    if !agarrada && !ELIGIENDO.get() && con_app(|a| a.enlace_en(x, y).is_some()) == Some(true) {
        return unsafe { LoadCursorW(None, IDC_HAND).ok() };
    }
    let (en_texto, se_mueve) =
        con_app(|a| (a.sobre_texto(x, y), a.en_la_pagina(y) && a.se_mueve()))?;
    unsafe {
        if !agarrada && (en_texto || ELIGIENDO.get()) {
            return LoadCursorW(None, IDC_IBEAM).ok();
        }
        if !agarrada && !se_mueve {
            return None;
        }
        let lado = GetSystemMetricsForDpi(SM_CXCURSOR, GetDpiForWindow(hwnd));
        let modulo = GetModuleHandleW(None).ok()?;
        let nombre = PCWSTR(if agarrada { 3 } else { 2 } as _);
        LoadImageW(Some(modulo.into()), nombre, IMAGE_CURSOR, lado, lado, LR_SHARED)
            .ok()
            .map(|h| HCURSOR(h.0))
    }
}

/// Un clic en la página: sobre el texto lo elige, y en lo demás agarra la hoja si hay algo para mover.
fn apretar(h: HWND, x: i32, y: i32, mover: bool) {
    if !mover && con_app(|a| a.agarrar_aviso(x, y)) == Some(true) {
        LLEVANDO.set(true);
        unsafe { SetCapture(h) };
        return;
    }
    let enlace = con_app(|a| a.enlace_en(x, y).is_some()) == Some(true);
    ENLACE.set((!mover && enlace && !apretada(VK_SHIFT)).then_some((x, y)));
    let Some((en_texto, se_mueve)) = con_app(|a| {
        a.frenar();
        (a.sobre_texto(x, y), a.en_la_pagina(y) && a.se_mueve())
    }) else {
        return;
    };
    if mover || (se_mueve && !en_texto) {
        if se_mueve {
            ARRASTRE.set(Some((x, y)));
            ARRASTRO.set(mover);
        }
    } else if con_app(|a| a.en_la_pagina(y)) == Some(true) {
        let unidad = match clics_seguidos(x, y) {
            1 => Unidad::Letra,
            2 => Unidad::Palabra,
            _ => Unidad::Renglon,
        };
        let extender = apretada(VK_SHIFT);
        ELIGIENDO.set(
            con_app(|a| {
                // Doble clic en un margen vacío no elige nada.
                let unidad = if en_texto { unidad } else { Unidad::Letra };
                a.empezar_seleccion(x, y, unidad, extender)
            }) == Some(true),
        );
    }
    if ARRASTRE.get().is_some() || ELIGIENDO.get() {
        unsafe {
            SetCapture(h);
            SetCursor(cursor(h, (x, y)));
        }
    }
}

/// Dice a dónde lleva lo que está bajo el ratón.
fn contar_destino(h: HWND, punto: Option<(i32, i32)>) {
    let destino =
        punto.filter(|_| ARRASTRE.get().is_none() && !ELIGIENDO.get()).and_then(|(x, y)| {
            con_app(|a| {
                Some(match a.enlace_en(x, y)? {
                    Destino::Web(d) => d.strip_prefix("mailto:").unwrap_or(d).to_string(),
                    Destino::Pagina { numero, .. } => textos::ir_a_pagina(numero + 1),
                    Destino::Firma => textos::ver_la_firma().to_string(),
                })
            })
            .flatten()
        });
    let mut r = RECT::default();
    let ppp = unsafe {
        _ = GetClientRect(h, &mut r);
        GetDpiForWindow(h)
    };
    barra::decir_destino(h, destino.as_deref(), (r.right, r.bottom), ppp);
}

/// Se soltó el botón sobre el mismo enlace en que se apretó. Lo que lleva afuera lo abre Windows.
fn seguir_enlace(h: HWND, x: i32, y: i32) {
    let Some((x0, y0)) = ENLACE.take() else { return };
    let cerca = |a: i32, b: i32, eje| (a - b).abs() <= unsafe { GetSystemMetrics(eje) };
    if !cerca(x, x0, SM_CXDRAG) || !cerca(y, y0, SM_CYDRAG) {
        return; // estaba eligiendo el texto, o moviendo la hoja
    }
    let Some(destino) = con_app(|a| {
        a.soltar_seleccion();
        a.enlace_en(x0, y0).cloned()
    })
    .flatten() else {
        return;
    };
    contar_destino(h, None);
    match destino {
        Destino::Pagina { numero, hoja, arriba } => {
            _ = con_app(|a| a.seguir_enlace(numero, hoja, arriba));
        }
        Destino::Firma => ver_la_firma(h),
        Destino::Web(d) => {
            if dinamico::abrir_direccion(h, &d).is_err() {
                decir(h, textos::no_se_abrio());
            }
        }
    }
}

/// Lo mismo que la franja: el certificado de quien firmó. Si no hay uno para mostrar, dice por qué.
fn ver_la_firma(h: HWND) {
    match con_app(|a| a.firma_dicha()).flatten() {
        None => decir(h, textos::sena_sin_firma()),
        Some(f) if f.firmantes.is_empty() => decir(h, format!("{}\n{}", f.texto, f.detalle).trim()),
        Some(_) => hacer(h, Accion::Certificado),
    }
}

/// Con el tiempo y la distancia que se hayan elegido en Windows para el doble clic.
fn clics_seguidos(x: i32, y: i32) -> u32 {
    let (cuando, x0, y0, n) = CLICS.get();
    let ahora = unsafe { GetMessageTime() } as u32;
    let cerca = |a: i32, b: i32, eje| (a - b).abs() <= unsafe { GetSystemMetrics(eje) };
    let sigue = ahora.wrapping_sub(cuando) <= unsafe { GetDoubleClickTime() }
        && cerca(x, x0, SM_CXDOUBLECLK)
        && cerca(y, y0, SM_CYDOUBLECLK);
    let n = if sigue { n % 3 + 1 } else { 1 };
    CLICS.set((ahora, x, y, n));
    n
}

/// Dónde está el ratón. Lo ancho se cuenta desde donde empieza la página.
fn raton(hwnd: HWND) -> POINT {
    let mut p = POINT::default();
    unsafe {
        _ = GetCursorPos(&mut p);
        _ = ScreenToClient(hwnd, &mut p);
    }
    p.x -= izquierda();
    p
}

fn izquierda() -> i32 {
    con_app(|a| a.izquierda()).unwrap_or(0)
}

/// Como `punto`, contado desde donde empieza la página.
fn en_la_hoja(lp: LPARAM) -> (i32, i32) {
    let (x, y) = punto(lp);
    (x - izquierda(), y)
}

fn punto(lp: LPARAM) -> (i32, i32) {
    (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32)
}

const MK_CONTROL: usize = 0x8;

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_RESPUESTA => {
            recibir(h);
            // Bajo el ratón puede haber quedado otra cosa.
            if !barra::control(h, barra::LLEVA_A).is_invalid() {
                let p = raton(h);
                contar_destino(h, Some((p.x, p.y)));
            }
        }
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
            // SAFETY: con este mensaje, `lp` es un NCCALCSIZE_PARAMS.
            let r = &mut (*(lp.0 as *mut NCCALCSIZE_PARAMS)).rgrc;
            let antes = r[2]; // dónde estaba el contenido
            DefWindowProcW(h, msg, wp, lp);
            if !IsIconic(h).as_bool() {
                // Windows ya dejó en el primer rectángulo el lugar para el contenido.
                anticipar(h, &r[0]);
            }
            // Lo que había no se copia: iría a parar a otro lado. Pero Windows igual resta las esquinas
            // de estos dos para mover los controles, y si no se completan los deja corridos: hasta que
            // llega WM_SIZE, alguno alcanza a pintarse ahí.
            let vacio = |r: RECT| RECT { right: r.left, bottom: r.top, ..r };
            (r[1], r[2]) = (vacio(r[0]), vacio(antes));
            return LRESULT((WVR_REDRAW | WVR_VALIDRECTS) as isize);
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
            m.ptMinTrackSize = POINT { x: barra::ancho_minimo() * k / 96, y: 320 * k / 96 };
        },
        WM_TIMER if wp.0 == T_ESPERA => {
            unsafe { _ = KillTimer(Some(h), T_ESPERA) };
            con_app(App::espera_cumplida);
            aparecer(h);
        }
        WM_COMMAND => {
            if wp.0 == (EN_CHANGE as usize) << 16 | barra::BUSCADO as usize {
                con_app(|a| a.buscar(buscador::escrito(h)));
                return LRESULT(0);
            }
            let accion = match wp.0 as u16 {
                _ if (wp.0 >> 16) as u32 != BN_CLICKED || lp.0 == 0 => return LRESULT(0),
                barra::ABRIR => Accion::Abrir,
                barra::GUARDAR => Accion::GuardarComo,
                barra::ANTERIOR => Accion::Anterior,
                barra::SIGUIENTE => Accion::Siguiente,
                barra::ALEJAR => Accion::Alejar,
                barra::ACERCAR => Accion::Acercar,
                barra::ANCHO => Accion::Ancho,
                barra::PAGINA => Accion::Pagina,
                barra::FRANJA => Accion::Certificado,
                barra::BUSCAR => Accion::Buscar,
                barra::MARCADORES | barra::CERRAR_INDICE => Accion::Marcadores,
                barra::LISTA_INDICE => Accion::IrAlMarcador,
                barra::PREVIO => Accion::HallazgoAnterior,
                barra::PROXIMO => Accion::HallazgoSiguiente,
                barra::DEJAR => Accion::DejarDeBuscar,
                barra::ENTRAR => Accion::Entrar,
                barra::FIRMAR => Accion::Firmar,
                barra::SEGUIR => Accion::SeguirFirma,
                barra::CON_TELEFONO => Accion::ConMedio(Medio::Telefono),
                barra::CON_TARJETA => Accion::ConMedio(Medio::Tarjeta),
                barra::DISENO => Accion::Disenos,
                barra::CARGAR_FIRMA => Accion::CargarFirma,
                barra::OPCIONES => Accion::OpcionesDeFirma,
                barra::DESISTIR => Accion::DejarDeFirmar,
                id @ barra::PRIMER_DISENO..=barra::ULTIMO_DISENO => {
                    Accion::Diseno((id - barra::PRIMER_DISENO) as usize)
                }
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
                indice::vestir(h);
                let todo = RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME;
                unsafe { _ = RedrawWindow(Some(h), None, None, todo) };
            }
        }
        WM_MOUSEWHEEL => {
            let (x, y) = punto(lp);
            let mut p = POINT { x, y };
            unsafe { _ = ScreenToClient(h, &mut p) };
            let delta = (wp.0 >> 16) as i16 as i32;
            contar_destino(h, None);
            con_app(|a| a.rueda(delta, wp.0 & MK_CONTROL != 0, p.x - a.izquierda(), p.y));
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
            unsafe { _ = SetFocus(Some(h)) };
            let (x, y) = en_la_hoja(lp);
            disenos::cerrar(h);
            // El clic tiene que empezar acá: si Pidi se abrió con doble clic, el botón todavía puede estar apretado.
            INVITADO.set(msg == WM_LBUTTONDOWN && con_app(|a| a.en_bienvenida()) == Some(true));
            apretar(h, x, y, msg == WM_MBUTTONDOWN);
        }
        // Quien espera una contraseña es el campo, y no la página vacía.
        WM_SETFOCUS => {
            let clave = barra::control(h, barra::CLAVE);
            if !clave.is_invalid() {
                unsafe { _ = SetFocus(Some(clave)) };
            }
        }
        WM_SETCURSOR if wp.0 == h.0 as usize && lp.0 as u16 as u32 == HTCLIENT => {
            let p = raton(h);
            match cursor(h, (p.x, p.y)) {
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
            let situacion = con_app(|a| menu::Situacion {
                hay_documento: a.para_imprimir().is_some(),
                hay_seleccion: a.hay_seleccion(),
                hay_indice: a.con_indice(),
                gustos: a.gustos(),
            });
            let Some(situacion) = situacion else { return LRESULT(0) };
            if let Some(a) = menu::elegir(h, POINT { x, y }, &situacion) {
                hacer(h, a);
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = en_la_hoja(lp);
            if LLEVANDO.get() {
                con_app(|a| a.arrastrar_aviso(x, y));
            } else if let Some((x0, y0)) = ARRASTRE.get() {
                ARRASTRE.set(Some((x, y)));
                if (x, y) != (x0, y0) {
                    ARRASTRO.set(true);
                    con_app(|a| a.mover(x - x0, y - y0));
                }
            } else if ELIGIENDO.get() {
                if con_app(|a| a.perseguir(x, y)) == Some(true) {
                    unsafe { SetTimer(Some(h), T_PERSEGUIR, 15, None) };
                }
            } else {
                contar_destino(h, Some((x, y)));
                let mut e = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: h,
                    dwHoverTime: 0,
                };
                unsafe { _ = TrackMouseEvent(&mut e) };
            }
        }
        WM_MOUSELEAVE => contar_destino(h, None),
        WM_TIMER if wp.0 == T_PERSEGUIR => {
            let p = raton(h);
            if !ELIGIENDO.get() || con_app(|a| a.perseguir(p.x, p.y)) != Some(true) {
                unsafe { _ = KillTimer(Some(h), T_PERSEGUIR) };
            }
        }
        WM_LBUTTONUP | WM_MBUTTONUP => {
            // Un clic donde no hay texto suelta lo elegido.
            if ARRASTRE.get().is_some() && !ARRASTRO.get() {
                con_app(App::soltar_seleccion);
            }
            unsafe { _ = ReleaseCapture() };
            if msg == WM_LBUTTONUP {
                let (x, y) = en_la_hoja(lp);
                seguir_enlace(h, x, y);
                if INVITADO.take() {
                    hacer(h, Accion::Abrir);
                }
            }
        }
        WM_CAPTURECHANGED => {
            if LLEVANDO.replace(false) {
                con_app(App::soltar_aviso);
            }
            if ARRASTRE.take().is_some() | ELIGIENDO.replace(false) {
                let p = raton(h);
                unsafe {
                    SetCursor(cursor(h, (p.x, p.y)).or(LoadCursorW(None, IDC_ARROW).ok()));
                }
            }
        }
        WM_DROPFILES => {
            if let Some(ruta) = dinamico::archivo_soltado(wp.0 as _) {
                con_app(|a| a.abrir(ruta));
                unsafe { _ = SetForegroundWindow(h) };
            }
        }
        WM_CLOSE => {
            if con_app(|a| a.copiando()) == Some(true) && !CERRAR_AL_COPIAR.replace(true) {
                return LRESULT(0);
            }
            // Cerrar es instantáneo.
            atributo(h, DWMWA_TRANSITIONS_FORCEDISABLED, true);
            return unsafe { DefWindowProcW(h, msg, wp, lp) };
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
