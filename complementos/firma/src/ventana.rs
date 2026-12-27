//! La ventana que pide el PIN. Es del complemento y no de Pidi: así el PIN nunca pasa por el lector.
//!
//! Lee la tarjeta apenas arranca, sin mostrarse, y espera a que Pidi diga dónde va el aviso.

use crate::tema::{self, ACENTO, Tono};
use esign_motor::firmar::Avance;
use pidi_firma::firma::{self, Documento, Fallo, Intentos, Leida};
use pidi_firma::{dibujo, textos};
use pidi_nucleo::complemento::{Dibujo, Edicion, Noticia, Orden, Sitio};
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io::{BufReader, stdin, stdout};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::Dialogs::*;
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};
use zeroize::Zeroize;

const WM_EVENTO: u32 = WM_APP;
/// Medidas a 96 ppp.
const ANCHO: i32 = 420;
const ALTO: i32 = 306;

const FIRMAR: u16 = 1;
const CANCELAR: u16 = 2;
const CAMBIAR: u16 = 3;
const PIN: u16 = 4;
const QUIEN: u16 = 5;
const CEDULA: u16 = 6;
const ROTULO: u16 = 7;
const DICHO: u16 = 8;
const DESTINO: u16 = 9;

// Estilos de STATIC: el paquete `windows` los tiene en un módulo enorme que no hace falta.
const SS_NOPREFIX: i32 = 0x80;
const SS_ENDELLIPSIS: i32 = 0x4000;
/// Ningún PIN es más largo.
const PIN_MAXIMO: usize = 64;

/// Lo que llega de otros hilos.
enum Evento {
    Pidi(Orden),
    /// Pidi se cerró o ya no quiere firmar.
    Fin,
    Leido(Result<Listo, Fallo>),
    Avance(Avance),
    Firmado(Result<PathBuf, Fallo>, Option<Intentos>),
}

struct Listo {
    documento: Arc<Documento>,
    leida: Leida,
    medidas: (f32, f32),
    aviso: Dibujo,
}

#[derive(Default)]
struct Opciones {
    ruta: PathBuf,
    edicion: Option<Edicion>,
    pidi: isize,
}

struct Estado {
    hwnd: HWND,
    opciones: Opciones,
    tx: mpsc::Sender<Evento>,
    rx: mpsc::Receiver<Evento>,
    leyendo: bool,
    listo: Option<(Arc<Documento>, Leida)>,
    sitio: Option<Sitio>,
    destino: PathBuf,
    firmando: bool,
    /// Pidi se cerró mientras se firmaba: al terminar no queda nadie a quien avisarle.
    solo: bool,
    /// Lo último que se dijo es un problema.
    mal: bool,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
    static LETRAS: Cell<[HFONT; 2]> = const { Cell::new([HFONT(std::ptr::null_mut()); 2]) };
    static MAL: Cell<bool> = const { Cell::new(false) };
}

/// Los diálogos de Windows atienden mensajes por su cuenta: ahí el estado ya puede estar tomado.
fn con<R>(f: impl FnOnce(&mut Estado) -> R) -> Option<R> {
    ESTADO.with(|e| e.try_borrow_mut().ok()?.as_mut().map(f))
}

fn leer_opciones() -> Opciones {
    let mut o = Opciones::default();
    let mut args = std::env::args_os().skip(1);
    let mut ingles = false;
    while let Some(a) = args.next() {
        let mut valor = || args.next().and_then(|v| v.into_string().ok()).unwrap_or_default();
        match a.to_str() {
            Some("--idioma") => ingles = valor() == "en",
            Some("--ventana") => o.pidi = valor().parse().unwrap_or(0),
            Some("--edicion") => o.edicion = valor().parse().ok(),
            _ => o.ruta = a.into(),
        }
    }
    textos::elegir_idioma(ingles);
    o
}

pub fn ejecutar() {
    let opciones = leer_opciones();
    if opciones.ruta.as_os_str().is_empty() {
        let texto = HSTRING::from(textos::suelto());
        unsafe { MessageBoxW(None, &texto, w!("Pidi x eSign"), MB_OK | MB_ICONINFORMATION) };
        return;
    }
    tema::leer();
    let Ok(hwnd) = crear(HWND(opciones.pidi as _)) else { std::process::exit(1) };
    let (tx, rx) = mpsc::channel();
    escuchar(hwnd, tx.clone());
    ESTADO.set(Some(Estado {
        hwnd,
        opciones,
        tx,
        rx,
        leyendo: false,
        listo: None,
        sitio: None,
        destino: PathBuf::new(),
        firmando: false,
        solo: false,
        mal: false,
    }));
    con(Estado::leer);
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            if !atajo(hwnd, &m) {
                _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    // Sin esperar a los hilos: el que escucha a Pidi sigue esperando.
    std::process::exit(0);
}

fn mandar(hwnd: isize, tx: &mpsc::Sender<Evento>, e: Evento) {
    _ = tx.send(e);
    unsafe { _ = PostMessageW(Some(HWND(hwnd as _)), WM_EVENTO, WPARAM(0), LPARAM(0)) };
}

/// Atiende a Pidi en su propio hilo.
fn escuchar(hwnd: HWND, tx: mpsc::Sender<Evento>) {
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let mut r = BufReader::new(stdin());
        while let Ok(Some(o)) = Orden::leer(&mut r) {
            mandar(hwnd, &tx, Evento::Pidi(o));
        }
        mandar(hwnd, &tx, Evento::Fin);
    });
}

fn contar(n: Noticia) {
    // Si Pidi ya no está, `Fin` llega por el otro lado.
    _ = n.escribir(&mut stdout().lock());
}

/// PDFium viene con Pidi, que está una carpeta más arriba.
fn pdfium() -> PathBuf {
    let aqui = std::env::current_exe().unwrap_or_default();
    let carpeta = aqui.parent().unwrap_or(Path::new("."));
    let de_pidi = carpeta.parent().unwrap_or(carpeta).join("pdfium.dll");
    if de_pidi.is_file() { de_pidi } else { carpeta.join("pdfium.dll") }
}

impl Estado {
    /// Lee el documento y la tarjeta, y dibuja el aviso. Todavía no se usa el PIN.
    fn leer(&mut self) {
        if std::mem::replace(&mut self.leyendo, true) {
            return;
        }
        let (hwnd, tx) = (self.hwnd.0 as isize, self.tx.clone());
        let (ruta, edicion) = (self.opciones.ruta.clone(), self.opciones.edicion);
        std::thread::Builder::new()
            .stack_size(8 << 20) // PDFium y los PDF muy anidados
            .spawn(move || {
                let leer = || -> Result<Listo, Fallo> {
                    let documento = Arc::new(Documento::leer(&ruta, edicion)?);
                    let leida = firma::leer_tarjeta()?;
                    let (medidas, aviso) = dibujo::del_aviso(&pdfium(), &documento, &leida)
                        .map_err(|e| Fallo::Otro(e.to_string()))?;
                    Ok(Listo { documento, leida, medidas, aviso })
                };
                mandar(hwnd, &tx, Evento::Leido(leer()));
            })
            .expect("no se pudo crear el hilo");
    }

    fn atender(&mut self, e: Evento) {
        match e {
            Evento::Pidi(Orden::Leer) => self.leer(),
            Evento::Pidi(Orden::Firmar(sitio)) => {
                if self.listo.is_some() && !self.firmando {
                    self.sitio = Some(sitio);
                    self.preguntar();
                }
            }
            Evento::Fin if self.firmando => self.solo = true,
            Evento::Fin => unsafe { PostQuitMessage(0) },
            Evento::Leido(r) => {
                self.leyendo = false;
                match r {
                    Ok(l) => {
                        self.listo = Some((l.documento, l.leida));
                        contar(Noticia::Aviso { medidas: l.medidas, dibujo: l.aviso });
                    }
                    Err(f) => contar(Noticia::Problema {
                        texto: textos::fallo(&f),
                        insistir: f.insistir(),
                    }),
                }
            }
            Evento::Avance(a) => self.decir(textos::avance(Some(a)), false),
            Evento::Firmado(r, intentos) => self.firmado(r, intentos),
        }
    }

    fn control(&self, id: u16) -> HWND {
        control(self.hwnd, id)
    }

    fn decir(&mut self, texto: &str, mal: bool) {
        self.mal = mal;
        MAL.set(mal);
        escribir(self.control(DICHO), texto);
    }

    /// Muestra la ventana, con el teclado en el PIN.
    fn preguntar(&mut self) {
        let Some((documento, leida)) = &self.listo else { return };
        if self.destino.as_os_str().is_empty() || self.destino.exists() {
            self.destino = firma::destino_para(&documento.ruta);
        }
        let (quien, intentos) = (&leida.persona, leida.pin);
        escribir(self.control(QUIEN), &quien.nombre);
        escribir(self.control(CEDULA), &format!("{} {}", quien.tipo, quien.identificacion));
        self.mostrar_destino();
        self.decir(textos::intentos(intentos), intentos == Intentos::Uno);
        colocar(self.hwnd, HWND(self.opciones.pidi as _));
        unsafe {
            // Como cualquier diálogo: mientras está, la ventana de la que cuelga no responde.
            _ = EnableWindow(HWND(self.opciones.pidi as _), false);
            _ = ShowWindow(self.hwnd, SW_SHOW);
            _ = SetForegroundWindow(self.hwnd);
            _ = SetFocus(Some(self.control(PIN)));
        }
    }

    fn mostrar_destino(&self) {
        let nombre = self.destino.file_name().unwrap_or_default().to_string_lossy();
        escribir(self.control(DESTINO), &textos::se_guarda(&nombre));
    }

    /// Mientras se firma no se puede hacer otra cosa.
    fn permitir(&self, si: bool) {
        for id in [PIN, CAMBIAR, CANCELAR, FIRMAR] {
            unsafe { _ = EnableWindow(self.control(id), si) };
        }
    }

    fn firmar(&mut self) {
        if self.firmando {
            return;
        }
        let Some(sitio) = self.sitio else { return };
        let campo = self.control(PIN);
        // El PIN sale de la ventana y se manda una sola vez a la tarjeta.
        let mut pin = tomar_pin(campo);
        if pin.is_empty() {
            return self.decir(textos::falta_pin(), true);
        }
        let Some((documento, leida)) = self.listo.clone() else { return };
        self.firmando = true;
        self.permitir(false);
        self.decir(textos::avance(None), false);
        let (hwnd, tx, destino) = (self.hwnd.0 as isize, self.tx.clone(), self.destino.clone());
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(move || {
                let avance = |a| mandar(hwnd, &tx, Evento::Avance(a));
                let r = firma::firmar(&documento, &leida, &pin, sitio, &destino, &avance);
                pin.zeroize();
                // Leerla de nuevo no usa el PIN, y dice si queda un solo intento.
                let (r, intentos) = match r {
                    Err(Fallo::PinMal) => match firma::leer_tarjeta() {
                        Ok(l) => (Err(Fallo::PinMal), Some(l.pin)),
                        Err(Fallo::PinBloqueado) => (Err(Fallo::PinBloqueado), None),
                        Err(_) => (Err(Fallo::PinMal), None),
                    },
                    r => (r.map(|()| destino), None),
                };
                mandar(hwnd, &tx, Evento::Firmado(r, intentos));
            })
            .expect("no se pudo crear el hilo");
    }

    fn firmado(&mut self, r: Result<PathBuf, Fallo>, intentos: Option<Intentos>) {
        self.firmando = false;
        match r {
            Ok(ruta) => {
                self.esconder();
                contar(Noticia::Firmado(ruta));
                unsafe { PostQuitMessage(0) };
            }
            Err(_) if self.solo => unsafe { PostQuitMessage(0) },
            Err(f) => {
                self.permitir(true);
                let mut texto = textos::fallo(&f);
                if let Some(i) = intentos.filter(|i| *i == Intentos::Uno) {
                    texto = format!("{texto} {}", textos::intentos(i));
                }
                if let (Some(i), Some((_, l))) = (intentos, &mut self.listo) {
                    l.pin = i;
                }
                self.decir(&texto, true);
                let foco = match f {
                    Fallo::PinBloqueado => {
                        unsafe { _ = EnableWindow(self.control(FIRMAR), false) };
                        CANCELAR
                    }
                    Fallo::NoSeGuarda | Fallo::YaExiste => CAMBIAR,
                    _ => PIN,
                };
                unsafe { _ = SetFocus(Some(self.control(foco))) };
            }
        }
    }

    fn esconder(&self) {
        unsafe {
            // Antes de esconderse: así Windows no pone otra ventana al frente.
            _ = EnableWindow(HWND(self.opciones.pidi as _), true);
            _ = ShowWindow(self.hwnd, SW_HIDE);
            _ = SetForegroundWindow(HWND(self.opciones.pidi as _));
        }
    }

    fn desistir(&mut self) {
        if !self.firmando {
            tomar_pin(self.control(PIN)).zeroize();
            self.permitir(true);
            self.esconder();
            contar(Noticia::Desistio);
        }
    }
}

/// Lo que hay escrito, que deja de estar en la ventana.
fn tomar_pin(campo: HWND) -> String {
    let mut b = [0u16; PIN_MAXIMO + 1];
    let n = unsafe { GetWindowTextW(campo, &mut b) } as usize;
    let pin = String::from_utf16_lossy(&b[..n]);
    b.zeroize();
    escribir(campo, "");
    pin
}

fn escribir(c: HWND, texto: &str) {
    unsafe { _ = SetWindowTextW(c, &HSTRING::from(texto)) };
}

fn control(padre: HWND, id: u16) -> HWND {
    unsafe { GetDlgItem(Some(padre), id as i32).unwrap_or_default() }
}

fn crear(pidi: HWND) -> windows::core::Result<HWND> {
    unsafe {
        let modulo = GetModuleHandleW(None)?;
        let clase = WNDCLASSW {
            lpfnWndProc: Some(procedimiento),
            hInstance: modulo.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("PidiFirma"),
            ..Default::default()
        };
        RegisterClassW(&clase);
        let estilo = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let duena = IsWindow(Some(pidi)).as_bool().then_some(pidi);
        let hwnd = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            w!("PidiFirma"),
            &HSTRING::from(textos::titulo()),
            estilo,
            0,
            0,
            ANCHO,
            ALTO,
            // De Pidi: queda siempre encima, y no aparece en la barra de tareas.
            duena,
            None,
            Some(modulo.into()),
            None,
        )?;
        let t = tema::actual();
        let oscuro = windows::core::BOOL::from(t.oscuro);
        _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const oscuro).cast(),
            4,
        );
        _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const t.barra).cast(), 4);
        // El rótulo va justo antes del campo: así los lectores de pantalla saben qué se pide.
        for (id, clase, texto, estilo) in [
            (QUIEN, w!("STATIC"), "", SS_NOPREFIX | SS_ENDELLIPSIS),
            (CEDULA, w!("STATIC"), "", SS_NOPREFIX),
            (ROTULO, w!("STATIC"), textos::pin(), SS_NOPREFIX),
            (PIN, w!("EDIT"), "", ES_PASSWORD | ES_AUTOHSCROLL),
            (DICHO, w!("STATIC"), "", SS_NOPREFIX),
            (DESTINO, w!("STATIC"), "", SS_NOPREFIX | SS_ENDELLIPSIS),
            (CAMBIAR, w!("BUTTON"), textos::cambiar_lugar(), BS_OWNERDRAW),
            (CANCELAR, w!("BUTTON"), textos::cancelar(), BS_OWNERDRAW),
            (FIRMAR, w!("BUTTON"), textos::firmar(), BS_OWNERDRAW),
        ] {
            crear_control(hwnd, clase, texto, estilo, id)?;
        }
        let campo = control(hwnd, PIN);
        SendMessageW(campo, EM_SETPASSWORDCHAR, Some(WPARAM('●' as usize)), None);
        SendMessageW(campo, EM_SETLIMITTEXT, Some(WPARAM(PIN_MAXIMO)), None);
        Ok(hwnd)
    }
}

fn crear_control(
    padre: HWND,
    clase: PCWSTR,
    texto: &str,
    estilo: i32,
    id: u16,
) -> windows::core::Result<HWND> {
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
    }
}

fn lugares(ppp: u32) -> [(u16, RECT); 9] {
    [
        (QUIEN, 20, 18, 380, 24),
        (CEDULA, 20, 43, 380, 20),
        (ROTULO, 20, 78, 380, 20),
        (PIN, 30, 108, 360, 19),
        (DICHO, 20, 144, 380, 58),
        (DESTINO, 20, 211, 290, 20),
        (CAMBIAR, 318, 206, 82, 29),
        (CANCELAR, 184, 254, 104, 34),
        (FIRMAR, 296, 254, 104, 34),
    ]
    .map(|(id, x, y, w, h)| {
        let k = |v: i32| v * ppp as i32 / 96;
        (id, RECT { left: k(x), top: k(y), right: k(x + w), bottom: k(y + h) })
    })
}

/// Le da el tamaño de la pantalla en la que está Pidi, y la centra sobre él.
fn colocar(hwnd: HWND, pidi: HWND) {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(pidi, &mut r).is_err() || IsIconic(pidi).as_bool() {
            _ = GetWindowRect(GetDesktopWindow(), &mut r);
        }
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        // Primero se la lleva a esa pantalla: así Windows dice con qué escala se ve ahí.
        _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        acomodar(hwnd);
        let mut v = RECT::default();
        _ = GetWindowRect(hwnd, &mut v);
        let (w, h) = (v.right - v.left, v.bottom - v.top);
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        _ = GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
        let t = m.rcWork;
        let x = (x - w / 2).clamp(t.left, (t.right - w).max(t.left));
        let y = (y - h / 2).clamp(t.top, (t.bottom - h).max(t.top));
        _ = SetWindowPos(hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn acomodar(hwnd: HWND) {
    unsafe {
        let ppp = GetDpiForWindow(hwnd).max(96);
        let k = |v: i32| v * ppp as i32 / 96;
        let (mut v, mut c) = (RECT::default(), RECT::default());
        _ = GetWindowRect(hwnd, &mut v);
        _ = GetClientRect(hwnd, &mut c);
        let (w, h) = (v.right - v.left - c.right + k(ANCHO), v.bottom - v.top - c.bottom + k(ALTO));
        _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        let letra = |puntos: i32, peso: i32| {
            CreateFontW(
                -(puntos * ppp as i32 / 72),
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
        };
        let antes = LETRAS.replace([letra(10, 400), letra(12, 600)]);
        let [comun, fuerte] = LETRAS.get();
        for (id, r) in lugares(ppp) {
            let c = control(hwnd, id);
            let f = if id == QUIEN { fuerte } else { comun };
            SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            _ = MoveWindow(c, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
        }
        antes.into_iter().for_each(|f| _ = DeleteObject(f.into()));
        _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// Elegir otro lugar o nombre. Lo que ya existe nunca se reemplaza.
fn elegir_destino(hwnd: HWND) {
    let Some(actual) = con(|e| (!e.firmando).then(|| e.destino.clone())).flatten() else { return };
    let filtro: Vec<u16> = textos::filtro().encode_utf16().collect();
    let titulo = HSTRING::from(textos::cambiar_lugar());
    let mut ruta: Vec<u16> = HSTRING::from(actual.as_path()).to_vec();
    ruta.resize(32 * 1024, 0);
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        lpstrTitle: PCWSTR(titulo.as_ptr()),
        lpstrDefExt: w!("pdf"),
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !unsafe { GetSaveFileNameW(&mut o) }.as_bool() {
        return;
    }
    let n = ruta.iter().position(|&c| c == 0).unwrap_or(0);
    let elegida = PathBuf::from(OsString::from_wide(&ruta[..n]));
    con(|e| {
        let existe = elegida.exists();
        e.destino = elegida;
        e.mostrar_destino();
        let texto = if existe { textos::fallo(&Fallo::YaExiste) } else { String::new() };
        e.decir(&texto, existe);
        unsafe { _ = SetFocus(Some(e.control(PIN))) };
    });
}

/// Devuelve si el mensaje ya quedó atendido.
fn atajo(hwnd: HWND, m: &MSG) -> bool {
    if m.message != WM_KEYDOWN || unsafe { !IsChild(hwnd, m.hwnd).as_bool() } {
        return false;
    }
    let boton = |id| control(hwnd, id);
    let en = |id| m.hwnd == boton(id);
    match VIRTUAL_KEY(m.wParam.0 as u16) {
        VK_ESCAPE => _ = con(Estado::desistir),
        VK_RETURN if en(CANCELAR) || en(CAMBIAR) => unsafe {
            SendMessageW(m.hwnd, BM_CLICK, None, None);
        },
        VK_RETURN => _ = con(Estado::firmar),
        VK_TAB => unsafe {
            let atras = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let paradas: Vec<HWND> = [PIN, CAMBIAR, CANCELAR, FIRMAR]
                .map(boton)
                .into_iter()
                .filter(|c| IsWindowEnabled(*c).as_bool())
                .collect();
            let n = paradas.len();
            if n > 0 {
                let i = paradas.iter().position(|c| *c == m.hwnd).unwrap_or(0);
                _ = SetFocus(Some(paradas[(i + if atras { n - 1 } else { 1 }) % n]));
            }
        },
        _ => return false,
    }
    true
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

fn pintar_boton(d: &DRAWITEMSTRUCT) {
    let tiene = |e: ODS_FLAGS| d.itemState.0 & e.0 != 0;
    let (t, id, apagado) = (tema::actual(), d.CtlID as u16, tiene(ODS_DISABLED));
    let radio = 8 * unsafe { GetDpiForWindow(d.hwndItem) }.max(96) as i32 / 96;
    // La tinta oscura se lee bien sobre el coral; la blanca, no.
    const TINTA: COLORREF = COLORREF(0x1D1816);
    let (relleno, tinta) = match id {
        FIRMAR if !apagado => (ACENTO, TINTA),
        _ if tiene(ODS_SELECTED) => (t.elegido, t.texto),
        _ => (t.encima, if apagado { t.borde } else { t.texto }),
    };
    let borde = if tiene(ODS_FOCUS) { t.texto } else { relleno };
    let texto = match id {
        FIRMAR => textos::firmar(),
        CAMBIAR => textos::cambiar(),
        _ => textos::cancelar(),
    };
    let mut texto: Vec<u16> = texto.encode_utf16().collect();
    let mut r = d.rcItem;
    unsafe {
        FillRect(d.hDC, &r, t.pincel_barra);
        redondo(d.hDC, r, radio, relleno, borde);
        let antes = SelectObject(d.hDC, LETRAS.get()[0].into());
        SetBkMode(d.hDC, TRANSPARENT);
        SetTextColor(d.hDC, tinta);
        let modo = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        DrawTextW(d.hDC, &mut texto, &mut r, modo);
        SelectObject(d.hDC, antes);
    }
}

extern "system" fn procedimiento(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_EVENTO => {
            // De a uno: atender algo puede traer otro mensaje.
            while let Some(e) = con(|e| e.rx.try_recv().ok()).flatten() {
                con(|estado| estado.atender(e));
            }
        }
        WM_ERASEBKGND => unsafe {
            let (dc, t, mut r) = (HDC(wp.0 as _), tema::actual(), RECT::default());
            _ = GetClientRect(h, &mut r);
            FillRect(dc, &r, t.pincel_barra);
            // El borde del campo.
            let ppp = GetDpiForWindow(h).max(96);
            let k = |v: i32| v * ppp as i32 / 96;
            let c = lugares(ppp)[3].1;
            let marco = RECT {
                left: c.left - k(10),
                top: c.top - k(7),
                right: c.right + k(10),
                bottom: c.bottom + k(7),
            };
            redondo(dc, marco, k(8), t.barra, t.borde);
            return LRESULT(1);
        },
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => pintar_boton(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) }),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            let (dc, t) = (HDC(wp.0 as _), tema::actual());
            let id = unsafe { GetDlgCtrlID(HWND(lp.0 as _)) } as u16;
            let color = match id {
                DICHO if MAL.get() => Tono::Rojo.colores().icono,
                CEDULA | ROTULO | DICHO | DESTINO => t.apagado,
                _ => t.texto,
            };
            unsafe {
                SetTextColor(dc, color);
                SetBkColor(dc, t.barra);
            }
            return LRESULT(t.pincel_barra.0 as isize);
        }
        WM_DPICHANGED => acomodar(h),
        WM_COMMAND if lp.0 != 0 && (wp.0 >> 16) as u32 == BN_CLICKED => match wp.0 as u16 {
            FIRMAR => _ = con(Estado::firmar),
            CANCELAR => _ = con(Estado::desistir),
            CAMBIAR => elegir_destino(h),
            _ => {}
        },
        WM_CLOSE => _ = con(Estado::desistir),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
