//! La ventana que pide el PIN, o los datos de quien firma con el teléfono. Es del complemento y no de
//! Pidi: así el PIN nunca pasa por el lector.
//!
//! Apenas arranca averigua quién firma, casi siempre sin mostrarse, y espera a que Pidi diga dónde va
//! el aviso. Mientras se aprueba en el teléfono tampoco se muestra: lo dice la franja de Pidi. Aparece
//! si algo salió mal, o si la persona quiere cambiar algo.

use crate::recuerdos;
use crate::tema::{self, ACENTO, Tono};
use esign_motor::firmar::Avance;
use esign_motor::persona::Persona;
use pidi_firma::dibujo::Aviso;
use pidi_firma::firma::{self, Documento, Fallo, Intentos, Leida};
use pidi_firma::telefono::{self, Solicitud, TIPOS};
use pidi_firma::{disenos, nombres, textos};
use pidi_nucleo::complemento::{Dibujo, Edicion, Medio, Noticia, Orden, Sitio, recibir_clave};
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io::{BufReader, Stdin, stdin, stdout};
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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
use zeroize::{Zeroize, Zeroizing};

/// La última tanda de muestras: el hilo que dibuja una anterior deja de hacerlo.
static TANDA: AtomicU64 = AtomicU64::new(0);

const WM_EVENTO: u32 = WM_APP;
/// Medidas a 96 ppp.
const ANCHO: i32 = 420;
/// El encabezado, que dibuja Pidi: el de Windows pone el título casi en el borde, y no se puede correr.
const ENCABEZADO: i32 = 32;
const ANCHO_CERRAR: i32 = 46;
/// Lo que va debajo del encabezado.
const ALTO: i32 = 306;
/// Cuando alcanza con el número.
const ALTO_CORTO: i32 = 240;

const FIRMAR: u16 = 1;
const CANCELAR: u16 = 2;
const CAMBIAR: u16 = 3;
const PIN: u16 = 4;
const QUIEN: u16 = 5;
const CEDULA: u16 = 6;
const ROTULO: u16 = 7;
const DICHO: u16 = 8;
const DESTINO: u16 = 9;
const PASO: u16 = 10;
const MIS_DATOS: u16 = 11;
const ELEGIR: u16 = 12;
const PIDE_NOMBRE: u16 = 13;
const NOMBRE: u16 = 14;
const PIDE_NUMERO: u16 = 15;
const NUMERO: u16 = 16;
/// Uno por cada tipo de documento, seguidos.
const TIPO: u16 = 17;
const TIPO_ULTIMO: u16 = TIPO + TIPOS.len() as u16 - 1;

/// Cada cuánto se mira si GAUDI ya dejó la copia firmada.
const CADA: u32 = 1500;
const RELOJ: usize = 1;

// Estilos de STATIC: el paquete `windows` los tiene en un módulo enorme que no hace falta.
const SS_NOPREFIX: i32 = 0x80;
const SS_ENDELLIPSIS: i32 = 0x4000;
/// Ningún PIN es más largo.
const PIN_MAXIMO: usize = 64;

/// Qué está mostrando la ventana.
#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Pin,
    /// Quién firma con el teléfono.
    Datos,
    /// Esperando la aprobación.
    Telefono,
}

impl Modo {
    /// Los que reciben el teclado, en orden.
    fn paradas(self) -> &'static [u16] {
        match self {
            Self::Pin => &[PIN, CAMBIAR, CANCELAR, FIRMAR],
            Self::Datos if PIDE.get() => {
                &[TIPO, TIPO + 1, TIPO + 2, NUMERO, NOMBRE, CANCELAR, FIRMAR]
            }
            Self::Datos => &[TIPO, TIPO + 1, TIPO + 2, NUMERO, CANCELAR, FIRMAR],
            Self::Telefono => &[MIS_DATOS, CAMBIAR, ELEGIR, CANCELAR, FIRMAR],
        }
    }
}

/// Lo que llega de otros hilos.
enum Evento {
    Pidi(Orden),
    /// Pidi se cerró o ya no quiere firmar.
    Fin,
    /// Con el turno en que se pidió.
    Leido(u64, Result<Leido, Fallo>),
    /// El aviso con otro diseño.
    Redibujado(Dibujado),
    /// En chico, y de qué tanda.
    Muestra(u64, usize, Dibujo),
    Avance(Avance),
    Firmado(Result<PathBuf, Fallo>, Option<Intentos>),
    /// La copia está lista, y si se le pudo entregar a GAUDI.
    Enviada(u64, Result<(Arc<Solicitud>, bool), Fallo>),
    /// Dónde quedó guardada y quién la firmó, si ya está.
    Revisada(u64, Result<Option<(PathBuf, Persona)>, Fallo>),
}

#[derive(Clone)]
enum Quien {
    Tarjeta(Leida),
    Telefono(Persona),
}

/// Con qué diseño, lo que mide en puntos y cómo se ve.
struct Dibujado {
    diseno: usize,
    medidas: (f32, f32),
    dibujo: Dibujo,
}

enum Leido {
    Listo {
        documento: Arc<Documento>,
        quien: Quien,
        aviso: Arc<Aviso>,
        dibujado: Dibujado,
    },
    /// Con el teléfono, la primera vez hay que preguntar quién firma.
    FaltaQuien,
}

#[derive(Default)]
struct Opciones {
    ruta: PathBuf,
    edicion: Option<Edicion>,
    /// La del documento, o vacía.
    clave: Zeroizing<String>,
    pidi: isize,
}

struct Estado {
    hwnd: HWND,
    opciones: Opciones,
    tx: mpsc::Sender<Evento>,
    rx: mpsc::Receiver<Evento>,
    medio: Medio,
    /// Con qué se firmaba antes de cambiar, por si no se completa el cambio.
    antes: Option<Medio>,
    persona: Option<Persona>,
    /// De quiénes hay una firma digital en este equipo.
    conocidos: Vec<Persona>,
    /// El nombre se corrigió, y Pidi todavía muestra el aviso anterior.
    corregido: bool,
    /// Lo que conteste un hilo de un turno anterior ya no interesa.
    turno: u64,
    leyendo: bool,
    listo: Option<(Arc<Documento>, Quien)>,
    /// Lo que dice el aviso, para dibujarlo con otro diseño.
    aviso: Option<Arc<Aviso>>,
    diseno: usize,
    /// Cada aviso nuevo pide todas las muestras otra vez. Las de antes ya no interesan.
    tanda: u64,
    sitio: Option<Sitio>,
    solicitud: Option<Arc<Solicitud>>,
    /// Se está preparando o entregando la copia.
    enviando: bool,
    /// Hay un hilo mirando si ya está firmada.
    revisando: bool,
    destino: PathBuf,
    firmando: bool,
    /// Pidi se cerró mientras se firmaba: al terminar no queda nadie a quien avisarle.
    solo: bool,
}

thread_local! {
    static ESTADO: RefCell<Option<Estado>> = const { RefCell::new(None) };
    static LETRAS: Cell<[HFONT; 3]> = const { Cell::new([HFONT(std::ptr::null_mut()); 3]) };
    /// Si el ratón está sobre la cruz de cerrar.
    static EN_LA_CRUZ: Cell<bool> = const { Cell::new(false) };
    /// Lo último que se dijo es un problema: va en rojo.
    static MAL: Cell<bool> = const { Cell::new(false) };
    static MODO: Cell<Modo> = const { Cell::new(Modo::Pin) };
    /// Qué documento de identidad está elegido, de `TIPOS`.
    static ELEGIDO: Cell<usize> = const { Cell::new(0) };
    /// Hay que preguntar también el nombre.
    static PIDE: Cell<bool> = const { Cell::new(false) };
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
    let mut opciones = leer_opciones();
    if opciones.ruta.as_os_str().is_empty() {
        let texto = HSTRING::from(textos::suelto());
        unsafe { MessageBoxW(None, &texto, w!("Pidi x eSign"), MB_OK | MB_ICONINFORMATION) };
        return;
    }
    let mut entrada = BufReader::new(stdin());
    let Ok(clave) = recibir_clave(&mut entrada) else { std::process::exit(1) };
    opciones.clave = Zeroizing::new(clave);
    tema::leer();
    let Ok(hwnd) = crear(HWND(opciones.pidi as _)) else { std::process::exit(1) };
    let (tx, rx) = mpsc::channel();
    escuchar(hwnd, entrada, tx.clone());
    ESTADO.set(Some(Estado {
        hwnd,
        opciones,
        tx,
        rx,
        medio: recuerdos::medio(),
        antes: None,
        persona: recuerdos::persona(),
        conocidos: vec![],
        corregido: false,
        turno: 0,
        leyendo: false,
        listo: None,
        aviso: None,
        diseno: recuerdos::diseno(),
        tanda: 0,
        sitio: None,
        solicitud: None,
        enviando: false,
        revisando: false,
        destino: PathBuf::new(),
        firmando: false,
        solo: false,
    }));
    con(|e| {
        contar(Noticia::Medio(e.medio));
        contar(Noticia::Disenos(disenos::nombres()));
        e.leer();
    });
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
fn escuchar(hwnd: HWND, mut r: BufReader<Stdin>, tx: mpsc::Sender<Evento>) {
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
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
    /// Lee el documento, averigua quién firma y dibuja el aviso. Todavía no se usa el PIN.
    fn leer(&mut self) {
        if std::mem::replace(&mut self.leyendo, true) {
            return;
        }
        self.turno += 1;
        let (hwnd, tx, turno) = (self.hwnd.0 as isize, self.tx.clone(), self.turno);
        let (ruta, edicion) = (self.opciones.ruta.clone(), self.opciones.edicion);
        let clave = self.opciones.clave.clone();
        let (medio, persona, diseno) = (self.medio, self.persona.clone(), self.diseno);
        en_su_hilo(move || {
            let leer = || -> Result<Leido, Fallo> {
                let documento = Arc::new(Documento::leer(&ruta, edicion, &clave)?);
                let (quien, aviso) = match medio {
                    Medio::Tarjeta => {
                        let leida = firma::leer_tarjeta()?;
                        let a = Aviso::con_tarjeta(&documento, &leida);
                        (Quien::Tarjeta(leida), a)
                    }
                    Medio::Telefono => {
                        telefono::admite(&documento)?;
                        telefono::limpiar();
                        let Some(persona) = persona else { return Ok(Leido::FaltaQuien) };
                        let a = Aviso::con_telefono(&documento, &persona);
                        (Quien::Telefono(persona), a)
                    }
                };
                let dibujado = dibujar(&aviso, diseno)?;
                Ok(Leido::Listo { documento, quien, aviso: Arc::new(aviso), dibujado })
            };
            mandar(hwnd, &tx, Evento::Leido(turno, leer()));
        });
    }

    /// Dibujar el aviso de otra manera. Si todavía se está leyendo, sale así.
    fn cambiar_diseno(&mut self, n: usize) {
        if self.firmando || self.enviando || self.solicitud.is_some() {
            return;
        }
        self.diseno = n;
        recuerdos::guardar_diseno(n);
        let Some(aviso) = self.aviso.clone() else { return };
        let (hwnd, tx) = (self.hwnd.0 as isize, self.tx.clone());
        en_su_hilo(move || {
            if let Ok(d) = dibujar(&aviso, n) {
                mandar(hwnd, &tx, Evento::Redibujado(d));
            }
        });
    }

    /// Dibuja todos en chico, de a uno.
    fn pedir_muestras(&mut self) {
        let Some(aviso) = self.aviso.clone() else { return };
        self.tanda += 1;
        let (hwnd, tx, tanda) = (self.hwnd.0 as isize, self.tx.clone(), self.tanda);
        TANDA.store(tanda, Ordering::Relaxed);
        en_su_hilo(move || {
            for n in 0..disenos::CUANTOS {
                if TANDA.load(Ordering::Relaxed) != tanda {
                    return;
                }
                if let Ok(d) = aviso.muestra(&pdfium(), n) {
                    mandar(hwnd, &tx, Evento::Muestra(tanda, n, d));
                }
            }
        });
    }

    /// Firmar con otra cosa, y averiguar de nuevo quién firma.
    fn cambiar_medio(&mut self, medio: Medio) {
        self.medio = medio;
        self.empezar_de_nuevo();
    }

    fn empezar_de_nuevo(&mut self) {
        (self.leyendo, self.listo, self.aviso) = (false, None, None);
        contar(Noticia::Medio(self.medio));
        self.leer();
    }

    fn atender(&mut self, e: Evento) {
        match e {
            Evento::Pidi(Orden::Leer) => self.leer(),
            Evento::Pidi(Orden::Con(medio)) => {
                if medio != self.medio && !self.firmando && self.solicitud.is_none() {
                    self.antes = Some(self.medio);
                    self.cambiar_medio(medio);
                }
            }
            Evento::Pidi(Orden::Diseno(n)) => self.cambiar_diseno(n),
            Evento::Pidi(Orden::Opciones) => {
                if self.esperando() && !self.a_la_vista() {
                    self.mostrar(Modo::Telefono, None);
                }
            }
            Evento::Pidi(Orden::Desistir) => self.desistir(),
            Evento::Pidi(Orden::Firmar(sitio)) => {
                if self.firmando || self.esperando() {
                    return;
                }
                self.sitio = Some(sitio);
                match &self.listo {
                    Some((_, Quien::Tarjeta(_))) => self.preguntar(),
                    Some((_, Quien::Telefono(_))) => self.enviar(),
                    None => {}
                }
            }
            Evento::Fin if self.firmando => self.solo = true,
            Evento::Fin => unsafe { PostQuitMessage(0) },
            Evento::Leido(turno, r) => {
                if turno != self.turno {
                    return;
                }
                self.leyendo = false;
                match r {
                    Ok(Leido::Listo { documento, quien, aviso, dibujado }) => {
                        if let Quien::Tarjeta(l) = &quien {
                            self.conocidos.insert(0, l.persona.clone());
                        }
                        self.corregido = false;
                        self.listo = Some((documento, quien));
                        self.antes = None;
                        recuerdos::guardar_medio(self.medio);
                        self.aviso = Some(aviso);
                        let al_dia = dibujado.diseno == self.diseno;
                        dibujado.contar();
                        self.pedir_muestras();
                        if !al_dia {
                            // Se eligió otro mientras se leía.
                            self.cambiar_diseno(self.diseno);
                        }
                    }
                    Ok(Leido::FaltaQuien) => self.pedir_datos(),
                    Err(f) => contar(Noticia::Problema {
                        texto: textos::fallo(&f),
                        insistir: f.insistir(),
                    }),
                }
            }
            // Al cambiar varias veces seguidas, solo cuenta el último.
            Evento::Redibujado(d) if d.diseno == self.diseno => d.contar(),
            Evento::Muestra(tanda, diseno, dibujo) if tanda == self.tanda => {
                contar(Noticia::Muestra { diseno, dibujo })
            }
            Evento::Redibujado(_) | Evento::Muestra(..) => {}
            Evento::Avance(a) => self.decir(textos::avance(Some(a)), false),
            Evento::Firmado(r, intentos) => self.firmado(r, intentos),
            Evento::Enviada(turno, r) if turno == self.turno => self.enviada(r),
            Evento::Revisada(turno, r) if turno == self.turno => self.revisada(r),
            Evento::Enviada(..) | Evento::Revisada(..) => {}
        }
    }

    fn control(&self, id: u16) -> HWND {
        control(self.hwnd, id)
    }

    fn a_la_vista(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    /// Si hay una copia en camino al teléfono.
    fn esperando(&self) -> bool {
        self.enviando || self.solicitud.is_some()
    }

    fn decir(&self, texto: &str, mal: bool) {
        MAL.set(mal);
        escribir(self.control(DICHO), texto);
    }

    /// Muestra la ventana, con el teclado en el PIN.
    fn preguntar(&mut self) {
        let Some((_, Quien::Tarjeta(leida))) = &self.listo else { return };
        let (persona, intentos) = (leida.persona.clone(), leida.pin);
        self.presentar(&persona);
        self.decir(textos::intentos(intentos), intentos == Intentos::Uno);
        self.mostrar(Modo::Pin, Some(PIN));
    }

    /// Quién firma y dónde va a quedar.
    fn presentar(&mut self, p: &Persona) {
        if let Some((documento, _)) = &self.listo
            && (self.destino.as_os_str().is_empty() || self.destino.exists())
        {
            self.destino = firma::destino_para(&documento.ruta);
        }
        escribir(self.control(QUIEN), &p.nombre);
        escribir(self.control(CEDULA), &format!("{} {}", p.tipo, p.identificacion));
        self.mostrar_destino();
    }

    fn mostrar(&self, modo: Modo, foco: Option<u16>) {
        poner_modo(self.hwnd, modo);
        self.permitir(true);
        if modo == Modo::Telefono {
            // Antes de que se vea: prenderlos y apagarlos enseguida parpadea.
            self.apagar(self.enviando);
        }
        let pidi = HWND(self.opciones.pidi as _);
        unsafe {
            if !self.a_la_vista() {
                colocar(self.hwnd, pidi);
                // Como cualquier diálogo: mientras está, la ventana de la que cuelga no responde.
                _ = EnableWindow(pidi, false);
                mostrar_pintada(self.hwnd);
                _ = SetForegroundWindow(self.hwnd);
            }
            _ = SetFocus(Some(foco.map_or(self.hwnd, |id| self.control(id))));
        }
    }

    // --- Con el teléfono -------------------------------------------------------------------------

    /// Pregunta quién firma. GAUDI lo dice recién al final, y el aviso se dibuja antes. Con el número
    /// alcanza si su firma digital está en este equipo; si no, se pide también el nombre.
    fn pedir_datos(&mut self) {
        self.conocidos.extend(nombres::en_windows());
        let unico = self.conocidos.first().filter(|p| self.conocidos.iter().all(|q| q == *p));
        let falta = self.persona.as_ref().is_some_and(|p| self.conocido(p).is_none());
        if let Some(p) = self.persona.as_ref().or(unico) {
            ELEGIDO.set(TIPOS.iter().position(|t| *t == p.tipo).unwrap_or(0));
            escribir(self.control(NOMBRE), &p.nombre);
            escribir(self.control(NUMERO), &p.identificacion);
        }
        PIDE.set(falta);
        self.mostrar(Modo::Datos, Some(NUMERO));
        elegir_todo(self.control(NUMERO));
        self.reconocer();
    }

    fn conocido(&self, p: &Persona) -> Option<Persona> {
        nombres::buscar(&self.conocidos, &p.tipo, &p.identificacion)
    }

    /// Lo que hay escrito: el número, si ya está completo, y de quién es, si se sabe.
    fn escrito(&self) -> (Option<String>, Option<Persona>) {
        let tipo = TIPOS[ELEGIDO.get()];
        let numero = telefono::identificacion(tipo, &leer_campo(self.control(NUMERO)));
        let suyo = numero.as_ref().and_then(|n| nombres::buscar(&self.conocidos, tipo, n));
        (numero, suyo)
    }

    /// Mientras se escribe el número, dice de quién es.
    fn reconocer(&mut self) {
        match self.escrito().1 {
            Some(p) => {
                self.pedir_nombre(false);
                self.decir(&textos::firmas_como(&p.nombre), false);
            }
            None if PIDE.get() => self.decir(textos::falta_nombre(), false),
            None => self.decir(textos::con_el_numero(), false),
        }
    }

    fn pedir_nombre(&self, si: bool) {
        if PIDE.replace(si) != si {
            poner_modo(self.hwnd, Modo::Datos);
        }
    }

    fn aceptar_datos(&mut self) {
        let tipo = TIPOS[ELEGIDO.get()];
        let (numero, suyo) = self.escrito();
        let Some(numero) = numero else {
            unsafe { _ = SetFocus(Some(self.control(NUMERO))) };
            return self.decir(textos::revisa_numero(), true);
        };
        let p = suyo.or_else(|| {
            let nombre = PIDE.get().then(|| leer_campo(self.control(NOMBRE)))?;
            telefono::persona(&nombre, tipo, &numero)
        });
        let Some(p) = p else {
            if PIDE.get() {
                self.decir(textos::revisa_nombre(), true);
            } else {
                self.pedir_nombre(true);
                self.decir(textos::falta_nombre(), false);
            }
            unsafe { _ = SetFocus(Some(self.control(NOMBRE))) };
            return elegir_todo(self.control(NOMBRE));
        };
        self.recordar(p);
        self.esconder();
        self.empezar_de_nuevo();
    }

    fn recordar(&mut self, p: Persona) {
        recuerdos::guardar_persona(&p);
        self.persona = Some(p);
    }

    /// Prepara la copia y se la entrega a GAUDI. Si ya se había enviado, antes mira si no estaba
    /// firmada.
    fn enviar(&mut self) {
        let Some((documento, Quien::Telefono(persona))) = self.listo.clone() else { return };
        let Some(sitio) = self.sitio else { return };
        if self.solicitud.is_none() {
            self.presentar(&persona);
        }
        self.contar_paso(textos::preparando(), "", false);
        self.en_curso(true);
        // Mientras vaya bien no hace falta la ventana.
        if self.a_la_vista() && MODO.get() != Modo::Telefono {
            self.mostrar(Modo::Telefono, None);
        }
        self.turno += 1;
        // El hilo empieza por mirar si ya está firmada: que no lo haga también el reloj.
        self.revisando = true;
        let (hwnd, tx, turno) = (self.hwnd.0 as isize, self.tx.clone(), self.turno);
        let (anterior, destino) = (self.solicitud.clone(), self.destino.clone());
        let diseno = disenos::cual(self.diseno);
        en_su_hilo(move || {
            if let Some(s) = &anterior
                && let Ok(Some(p)) = s.revisar(None, &destino)
            {
                return mandar(hwnd, &tx, Evento::Revisada(turno, Ok(Some((destino, p)))));
            }
            let s = match anterior {
                Some(s) => Ok(s),
                None => {
                    telefono::preparar(&documento, &persona, &diseno, sitio, &destino).map(Arc::new)
                }
            };
            let r = s.map(|s| {
                let entregada = s.enviar();
                (s, entregada)
            });
            mandar(hwnd, &tx, Evento::Enviada(turno, r));
        });
    }

    /// Mientras se prepara o se envía, lo único que se puede es cancelar.
    fn en_curso(&mut self, si: bool) {
        self.enviando = si;
        self.apagar(si);
        if si && self.a_la_vista() {
            // Si no, el teclado quedaría en un botón apagado.
            unsafe { _ = SetFocus(Some(self.hwnd)) };
        }
    }

    fn apagar(&self, si: bool) {
        for id in [MIS_DATOS, CAMBIAR, ELEGIR, FIRMAR] {
            unsafe { _ = EnableWindow(self.control(id), !si) };
        }
    }

    fn enviada(&mut self, r: Result<(Arc<Solicitud>, bool), Fallo>) {
        self.en_curso(false);
        self.revisando = false;
        match r {
            Ok((s, entregada)) => {
                if entregada {
                    self.contar_paso(textos::aprueba(), textos::esperando(), false);
                } else {
                    let copia = s.archivo().file_name().unwrap_or_default().to_string_lossy();
                    self.contar_paso(textos::abre_gaudi(), &textos::sin_agente(&copia), true);
                }
                self.solicitud = Some(s);
                unsafe { SetTimer(Some(self.hwnd), RELOJ, CADA, None) };
            }
            Err(f) => self.contar_paso(textos::no_enviado(), &textos::fallo(&f), true),
        }
    }

    /// `elegido` es el archivo que señaló la persona, si GAUDI lo dejó en otra carpeta.
    fn revisar(&mut self, elegido: Option<PathBuf>) {
        let Some(s) = self.solicitud.clone().filter(|_| !self.revisando) else { return };
        self.revisando = true;
        let (hwnd, tx, turno) = (self.hwnd.0 as isize, self.tx.clone(), self.turno);
        let destino = self.destino.clone();
        en_su_hilo(move || {
            let r = s.revisar(elegido.as_deref(), &destino).map(|p| Some((destino, p?)));
            drop(s);
            mandar(hwnd, &tx, Evento::Revisada(turno, r));
        });
    }

    fn revisada(&mut self, r: Result<Option<(PathBuf, Persona)>, Fallo>) {
        self.revisando = false;
        match r {
            Ok(None) => {}
            Ok(Some((ruta, p))) => {
                // La próxima vez, con el nombre tal como está en su firma digital.
                self.recordar(p);
                if let Some(s) = self.solicitud.take().and_then(Arc::into_inner) {
                    s.borrar();
                }
                self.terminar(ruta);
            }
            Err(Fallo::OtroNombre(nombre)) => self.corregir_nombre(nombre),
            Err(f) => {
                let texto = textos::fallo(&f);
                // Se vuelve a mirar cada tanto: que no parpadee si sigue igual.
                if leer_campo(self.control(DICHO)) != texto {
                    self.contar_paso(textos::no_guardada(), &texto, true);
                }
            }
        }
    }

    /// El aviso es parte de lo firmado: con otro nombre hay que aprobarlo de nuevo.
    fn corregir_nombre(&mut self, nombre: String) {
        let Some((_, Quien::Telefono(p))) = &mut self.listo else { return };
        p.nombre = nombre;
        let p = p.clone();
        self.olvidar_solicitud();
        self.corregido = true;
        self.presentar(&p);
        self.contar_paso(textos::otro_nombre(), &textos::corregido(&p.nombre), true);
        self.recordar(p);
    }

    /// Lo que salió mal no cabe en la franja de Pidi: para eso está la ventana.
    fn contar_paso(&self, paso: &str, texto: &str, mal: bool) {
        escribir(self.control(PASO), paso);
        self.decir(texto, mal);
        if mal && !self.a_la_vista() {
            self.mostrar(Modo::Telefono, None);
        }
    }

    /// Deja de esperar. La copia queda un día en su carpeta, porque GAUDI podría tenerla abierta.
    fn olvidar_solicitud(&mut self) {
        self.turno += 1;
        (self.solicitud, self.enviando, self.revisando) = (None, false, false);
        unsafe { _ = KillTimer(Some(self.hwnd), RELOJ) };
    }

    fn corregir_datos(&mut self) {
        self.olvidar_solicitud();
        self.pedir_datos();
    }

    // --- Con la tarjeta --------------------------------------------------------------------------

    fn mostrar_destino(&self) {
        let nombre = self.destino.file_name().unwrap_or_default().to_string_lossy();
        escribir(self.control(DESTINO), &textos::se_guarda(&nombre));
    }

    /// Mientras se firma no se puede hacer otra cosa.
    fn permitir(&self, si: bool) {
        for &id in MODO.get().paradas() {
            unsafe { _ = EnableWindow(self.control(id), si) };
        }
    }

    /// El botón de siempre, según lo que se está mostrando.
    fn aceptar(&mut self) {
        match MODO.get() {
            Modo::Pin => self.firmar(),
            Modo::Datos => self.aceptar_datos(),
            Modo::Telefono => self.enviar(),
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
        let Some((documento, Quien::Tarjeta(leida))) = self.listo.clone() else { return };
        self.firmando = true;
        self.permitir(false);
        self.decir(textos::avance(None), false);
        let (hwnd, tx, destino) = (self.hwnd.0 as isize, self.tx.clone(), self.destino.clone());
        let diseno = disenos::cual(self.diseno);
        en_su_hilo(move || {
            let avance = |a| mandar(hwnd, &tx, Evento::Avance(a));
            let r = firma::firmar(&documento, &leida, &pin, &diseno, sitio, &destino, &avance);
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
        });
    }

    fn firmado(&mut self, r: Result<PathBuf, Fallo>, intentos: Option<Intentos>) {
        self.firmando = false;
        match r {
            Ok(ruta) => self.terminar(ruta),
            Err(_) if self.solo => unsafe { PostQuitMessage(0) },
            Err(f) => {
                self.permitir(true);
                let mut texto = textos::fallo(&f);
                if let Some(i) = intentos.filter(|i| *i == Intentos::Uno) {
                    texto = format!("{texto} {}", textos::intentos(i));
                }
                if let (Some(i), Some((_, Quien::Tarjeta(l)))) = (intentos, &mut self.listo) {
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

    fn terminar(&self, ruta: PathBuf) {
        self.esconder();
        contar(Noticia::Firmado(ruta));
        unsafe { PostQuitMessage(0) };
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
        if self.firmando {
            return;
        }
        tomar_pin(self.control(PIN)).zeroize();
        self.olvidar_solicitud();
        self.permitir(true);
        if self.a_la_vista() {
            self.esconder();
        }
        match self.antes.take() {
            // Sin los datos no se puede firmar con el teléfono: queda como antes.
            Some(medio) if self.listo.is_none() => self.cambiar_medio(medio),
            _ if self.corregido => self.empezar_de_nuevo(),
            _ => contar(Noticia::Desistio),
        }
    }
}

impl Dibujado {
    fn contar(self) {
        let Self { diseno, medidas, dibujo } = self;
        contar(Noticia::Aviso { diseno, medidas, dibujo });
    }
}

fn dibujar(aviso: &Aviso, diseno: usize) -> Result<Dibujado, Fallo> {
    let (medidas, dibujo) =
        aviso.dibujar(&pdfium(), diseno).map_err(|e| Fallo::Otro(e.to_string()))?;
    Ok(Dibujado { diseno, medidas, dibujo })
}

/// PDFium y los PDF muy anidados piden más pila que la de costumbre.
fn en_su_hilo(tarea: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new().stack_size(8 << 20).spawn(tarea).expect("no se pudo crear el hilo");
}

/// Lo que dice un control.
fn leer_campo(c: HWND) -> String {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(c) } as usize + 1];
    let n = unsafe { GetWindowTextW(c, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Le pone los guiones al número, sin mover el cursor de donde se estaba escribiendo.
fn dar_forma(campo: HWND) {
    let (tipo, texto) = (TIPOS[ELEGIDO.get()], leer_campo(campo));
    let queda = telefono::con_forma(tipo, &texto);
    if queda == texto {
        return;
    }
    let mut fin = 0u32;
    unsafe {
        SendMessageW(campo, EM_GETSEL, None, Some(LPARAM(&raw mut fin as isize)));
        let va = telefono::cursor(tipo, &texto, fin as usize);
        // Avisa de nuevo, y esa vez ya no hay nada que cambiar.
        escribir(campo, &queda);
        SendMessageW(campo, EM_SETSEL, Some(WPARAM(va)), Some(LPARAM(va as isize)));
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

/// Así lo que se escriba reemplaza lo que ya había.
fn elegir_todo(campo: HWND) {
    unsafe { SendMessageW(campo, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
}

fn escribir(c: HWND, texto: &str) {
    // Volver a poner lo mismo lo borra y lo dibuja de nuevo.
    if leer_campo(c) != texto {
        unsafe { _ = SetWindowTextW(c, &HSTRING::from(texto)) };
    }
}

/// La destapa cuando ya está dibujada: si no, un instante se la ve vacía.
unsafe fn mostrar_pintada(h: HWND) {
    let tapar = |si: bool| {
        let si = windows::core::BOOL::from(si);
        unsafe { _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const si).cast(), 4) };
    };
    tapar(true);
    unsafe {
        _ = ShowWindow(h, SW_SHOW);
        _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_UPDATENOW);
        // Que Windows junte lo dibujado antes de que se vea.
        _ = DwmFlush();
    }
    tapar(false);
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
            // Compuesta: cada cambio aparece entero, sin que se vea borrar lo anterior.
            WS_EX_DLGMODALFRAME | WS_EX_COMPOSITED,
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
        // El rótulo va justo antes del campo: así los lectores de pantalla saben qué se pide.
        for (id, clase, texto, estilo) in [
            (QUIEN, w!("STATIC"), "", SS_NOPREFIX | SS_ENDELLIPSIS),
            (CEDULA, w!("STATIC"), "", SS_NOPREFIX),
            (MIS_DATOS, w!("BUTTON"), textos::mis_datos(), BS_OWNERDRAW),
            (ROTULO, w!("STATIC"), textos::pin(), SS_NOPREFIX),
            (PIN, w!("EDIT"), "", ES_PASSWORD | ES_AUTOHSCROLL),
            (PIDE_NOMBRE, w!("STATIC"), textos::quien_firma(), SS_NOPREFIX),
            (NOMBRE, w!("EDIT"), "", ES_AUTOHSCROLL),
            (TIPO, w!("BUTTON"), TIPOS[0], BS_OWNERDRAW),
            (TIPO + 1, w!("BUTTON"), TIPOS[1], BS_OWNERDRAW),
            (TIPO + 2, w!("BUTTON"), TIPOS[2], BS_OWNERDRAW),
            (PIDE_NUMERO, w!("STATIC"), textos::numero(), SS_NOPREFIX),
            (NUMERO, w!("EDIT"), "", ES_AUTOHSCROLL),
            (PASO, w!("STATIC"), "", SS_NOPREFIX),
            (DICHO, w!("STATIC"), "", SS_NOPREFIX),
            (DESTINO, w!("STATIC"), "", SS_NOPREFIX | SS_ENDELLIPSIS),
            (CAMBIAR, w!("BUTTON"), textos::cambiar(), BS_OWNERDRAW),
            (ELEGIR, w!("BUTTON"), textos::elegir_copia(), BS_OWNERDRAW),
            (CANCELAR, w!("BUTTON"), textos::cancelar(), BS_OWNERDRAW),
            (FIRMAR, w!("BUTTON"), textos::firmar(), BS_OWNERDRAW),
        ] {
            crear_control(hwnd, clase, texto, estilo, id)?;
        }
        let campo = control(hwnd, PIN);
        SendMessageW(campo, EM_SETPASSWORDCHAR, Some(WPARAM('●' as usize)), None);
        SendMessageW(campo, EM_SETLIMITTEXT, Some(WPARAM(PIN_MAXIMO)), None);
        SendMessageW(control(hwnd, NOMBRE), EM_SETLIMITTEXT, Some(WPARAM(120)), None);
        SendMessageW(control(hwnd, NUMERO), EM_SETLIMITTEXT, Some(WPARAM(20)), None);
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

/// Los controles que se ven, y dónde.
fn lugares(ppp: u32) -> Vec<(u16, RECT)> {
    let pin = [
        (QUIEN, 20, 18, 380, 24),
        (CEDULA, 20, 43, 380, 20),
        (ROTULO, 20, 78, 380, 20),
        (PIN, 30, 108, 360, 19),
        (DICHO, 20, 144, 380, 58),
        (DESTINO, 20, 211, 290, 20),
        (CAMBIAR, 318, 206, 82, 29),
        (CANCELAR, 184, 254, 104, 34),
        (FIRMAR, 296, 254, 104, 34),
    ];
    let numero = [
        (PIDE_NUMERO, 20, 18, 380, 20),
        (TIPO, 20, 46, 82, 29),
        (TIPO + 1, 108, 46, 82, 29),
        (TIPO + 2, 196, 46, 82, 29),
        (NUMERO, 30, 95, 360, 19),
        (DICHO, 20, 134, 380, 40),
        (CANCELAR, 184, 188, 104, 34),
        (FIRMAR, 296, 188, 104, 34),
    ];
    let datos = [
        (PIDE_NUMERO, 20, 18, 380, 20),
        (TIPO, 20, 46, 82, 29),
        (TIPO + 1, 108, 46, 82, 29),
        (TIPO + 2, 196, 46, 82, 29),
        (NUMERO, 30, 95, 360, 19),
        (PIDE_NOMBRE, 20, 132, 380, 20),
        (NOMBRE, 30, 162, 360, 19),
        (DICHO, 20, 200, 380, 40),
        (CANCELAR, 184, 254, 104, 34),
        (FIRMAR, 296, 254, 104, 34),
    ];
    let telefono = [
        (QUIEN, 20, 18, 276, 24),
        (CEDULA, 20, 43, 276, 20),
        (MIS_DATOS, 304, 22, 96, 29),
        (PASO, 20, 84, 380, 24),
        (DICHO, 20, 113, 380, 82),
        (DESTINO, 20, 211, 290, 20),
        (CAMBIAR, 318, 206, 82, 29),
        (ELEGIR, 20, 254, 128, 34),
        (CANCELAR, 176, 254, 104, 34),
        (FIRMAR, 288, 254, 112, 34),
    ];
    let cuales: &[(u16, i32, i32, i32, i32)] = match MODO.get() {
        Modo::Pin => &pin,
        Modo::Datos if PIDE.get() => &datos,
        Modo::Datos => &numero,
        Modo::Telefono => &telefono,
    };
    let k = |v: i32| v * ppp as i32 / 96;
    let en = |&(id, x, y, w, h): &(u16, i32, i32, i32, i32)| {
        let y = y + ENCABEZADO;
        (id, RECT { left: k(x), top: k(y), right: k(x + w), bottom: k(y + h) })
    };
    cuales.iter().map(en).collect()
}

/// Deja a la vista solo lo de ese modo.
fn poner_modo(hwnd: HWND, modo: Modo) {
    MODO.set(modo);
    let aceptar = match modo {
        Modo::Pin => textos::firmar(),
        Modo::Datos => textos::continuar(),
        Modo::Telefono => textos::enviar_otra_vez(),
    };
    escribir(control(hwnd, FIRMAR), aceptar);
    let van: Vec<u16> = lugares(96).into_iter().map(|l| l.0).collect();
    for id in FIRMAR..=TIPO_ULTIMO {
        let como = if van.contains(&id) { SW_SHOWNA } else { SW_HIDE };
        unsafe { _ = ShowWindow(control(hwnd, id), como) };
    }
    acomodar(hwnd);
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
        let corto = MODO.get() == Modo::Datos && !PIDE.get();
        let alto = k(ENCABEZADO + if corto { ALTO_CORTO } else { ALTO });
        let (w, h) = (v.right - v.left - c.right + k(ANCHO), v.bottom - v.top - c.bottom + alto);
        _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        let letra = |puntos: i32, peso: i32, cual: PCWSTR| {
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
                cual,
            )
        };
        let (texto, signos) = (w!("Segoe UI"), w!("Segoe MDL2 Assets"));
        let nuevas = [letra(10, 400, texto), letra(12, 600, texto), letra(8, 400, signos)];
        let antes = LETRAS.replace(nuevas);
        let [comun, fuerte, _] = LETRAS.get();
        for (id, r) in lugares(ppp) {
            let c = control(hwnd, id);
            let f = if matches!(id, QUIEN | PASO) { fuerte } else { comun };
            SendMessageW(c, WM_SETFONT, Some(WPARAM(f.0 as usize)), Some(LPARAM(1)));
            _ = MoveWindow(c, r.left, r.top, r.right - r.left, r.bottom - r.top, true);
        }
        antes.into_iter().for_each(|f| _ = DeleteObject(f.into()));
        _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// El diálogo de archivos de Windows, que muestra `mostrar`.
fn preguntar_archivo(
    hwnd: HWND,
    actual: &Path,
    titulo: &str,
    mostrar: impl FnOnce(&mut OPENFILENAMEW) -> bool,
) -> Option<PathBuf> {
    let filtro: Vec<u16> = textos::filtro().encode_utf16().collect();
    let titulo = HSTRING::from(titulo);
    let mut ruta: Vec<u16> = HSTRING::from(actual).to_vec();
    ruta.resize(32 * 1024, 0);
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: PCWSTR(filtro.as_ptr()),
        lpstrFile: PWSTR(ruta.as_mut_ptr()),
        nMaxFile: ruta.len() as u32,
        lpstrTitle: PCWSTR(titulo.as_ptr()),
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    if !mostrar(&mut o) {
        return None;
    }
    let n = ruta.iter().position(|&c| c == 0).unwrap_or(0);
    Some(OsString::from_wide(&ruta[..n]).into())
}

/// Elegir otro lugar o nombre. Lo que ya existe nunca se reemplaza.
fn elegir_destino(hwnd: HWND) {
    let Some(actual) = con(|e| (!e.firmando).then(|| e.destino.clone())).flatten() else { return };
    let elegida = preguntar_archivo(hwnd, &actual, textos::cambiar_lugar(), |o| {
        o.lpstrDefExt = w!("pdf");
        unsafe { GetSaveFileNameW(o) }.as_bool()
    });
    let Some(elegida) = elegida else { return };
    con(|e| {
        let existe = elegida.exists();
        e.destino = elegida;
        e.mostrar_destino();
        let texto = if existe { textos::fallo(&Fallo::YaExiste) } else { String::new() };
        e.decir(&texto, existe);
        let foco = if MODO.get() == Modo::Pin { PIN } else { CAMBIAR };
        unsafe { _ = SetFocus(Some(e.control(foco))) };
    });
}

/// Si GAUDI guardó la firmada en otra carpeta.
fn elegir_copia(hwnd: HWND) {
    let Some(copia) = con(|e| Some(e.solicitud.as_ref()?.archivo().to_path_buf())).flatten() else {
        return;
    };
    let carpeta = HSTRING::from(copia.parent().unwrap_or(&copia));
    let elegida = preguntar_archivo(hwnd, Path::new(""), textos::elegir_copia_firmada(), |o| {
        o.lpstrInitialDir = PCWSTR(carpeta.as_ptr());
        o.Flags |= OFN_FILEMUSTEXIST;
        unsafe { GetOpenFileNameW(o) }.as_bool()
    });
    if let Some(ruta) = elegida {
        con(|e| e.revisar(Some(ruta)));
    }
}

/// Devuelve si el mensaje ya quedó atendido.
fn atajo(hwnd: HWND, m: &MSG) -> bool {
    let suya = m.hwnd == hwnd || unsafe { IsChild(hwnd, m.hwnd).as_bool() };
    if m.message != WM_KEYDOWN || !suya {
        return false;
    }
    let campo = [PIN, NOMBRE, NUMERO].iter().any(|&id| m.hwnd == control(hwnd, id));
    match VIRTUAL_KEY(m.wParam.0 as u16) {
        VK_ESCAPE => _ = con(Estado::desistir),
        VK_A if campo && unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 => elegir_todo(m.hwnd),
        VK_RETURN if campo => _ = con(Estado::aceptar),
        VK_RETURN if m.hwnd != hwnd => unsafe {
            SendMessageW(m.hwnd, BM_CLICK, None, None);
        },
        VK_TAB => unsafe {
            let atras = GetKeyState(VK_SHIFT.0 as i32) < 0;
            let paradas: Vec<HWND> = MODO
                .get()
                .paradas()
                .iter()
                .map(|&id| control(hwnd, id))
                .filter(|c| IsWindowEnabled(*c).as_bool())
                .collect();
            let n = paradas.len();
            if n > 0 {
                // Sin nada elegido todavía, empieza por el primero o por el último.
                let i = paradas.iter().position(|c| *c == m.hwnd);
                let i = i.unwrap_or(if atras { 0 } else { n - 1 });
                let va = paradas[(i + if atras { n - 1 } else { 1 }) % n];
                _ = SetFocus(Some(va));
                // Lo que ya estaba escrito se puede reemplazar sin borrarlo.
                if [NOMBRE, NUMERO].iter().any(|&id| va == control(hwnd, id)) {
                    elegir_todo(va);
                }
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

fn cruz(h: HWND) -> RECT {
    let ppp = unsafe { GetDpiForWindow(h) }.max(96) as i32;
    let mut r = RECT::default();
    unsafe { _ = GetClientRect(h, &mut r) };
    RECT { left: r.right - ANCHO_CERRAR * ppp / 96, bottom: ENCABEZADO * ppp / 96, ..r }
}

fn resaltar_cruz(h: HWND, si: bool) {
    if EN_LA_CRUZ.replace(si) != si {
        unsafe { _ = InvalidateRect(Some(h), Some(&cruz(h)), true) };
    }
}

/// El título, alineado con lo de abajo, y la cruz.
fn pintar_encabezado(h: HWND, dc: HDC) {
    let (t, x) = (tema::actual(), cruz(h));
    let [comun, _, signos] = LETRAS.get();
    let encima = EN_LA_CRUZ.get();
    let mut titulo = RECT { left: 20 * x.bottom / ENCABEZADO, right: x.left, ..x };
    let mut lugar = x;
    unsafe {
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, t.texto);
        let antes = SelectObject(dc, comun.into());
        let modo = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        let mut texto: Vec<u16> = textos::titulo().encode_utf16().collect();
        DrawTextW(dc, &mut texto, &mut titulo, modo);
        if encima {
            // El rojo que usa Windows en la suya.
            let rojo = CreateSolidBrush(COLORREF(0x1C2BC4));
            FillRect(dc, &x, rojo);
            _ = DeleteObject(rojo.into());
            SetTextColor(dc, COLORREF(0xFFFFFF));
        }
        SelectObject(dc, signos.into());
        DrawTextW(dc, &mut [0xE8BB], &mut lugar, modo | DT_CENTER);
        SelectObject(dc, antes);
    }
}

fn pintar_boton(d: &DRAWITEMSTRUCT) {
    let tiene = |e: ODS_FLAGS| d.itemState.0 & e.0 != 0;
    let (t, id, apagado) = (tema::actual(), d.CtlID as u16, tiene(ODS_DISABLED));
    let radio = 8 * unsafe { GetDpiForWindow(d.hwndItem) }.max(96) as i32 / 96;
    // La tinta oscura se lee bien sobre el coral; la blanca, no.
    const TINTA: COLORREF = COLORREF(0x1D1816);
    let del_tipo = (TIPO..=TIPO_ULTIMO).contains(&id) && ELEGIDO.get() == (id - TIPO) as usize;
    let (relleno, tinta) = match id {
        FIRMAR if !apagado => (ACENTO, TINTA),
        _ if del_tipo || tiene(ODS_SELECTED) => (t.elegido, t.texto),
        _ => (t.encima, if apagado { t.borde } else { t.texto }),
    };
    let borde = match () {
        _ if tiene(ODS_FOCUS) => t.texto,
        _ if del_tipo => t.apagado,
        _ => relleno,
    };
    let mut texto: Vec<u16> = leer_campo(d.hwndItem).encode_utf16().collect();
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
            // El borde de los campos.
            let ppp = GetDpiForWindow(h).max(96);
            let k = |v: i32| v * ppp as i32 / 96;
            for (_, c) in lugares(ppp).iter().filter(|l| matches!(l.0, PIN | NOMBRE | NUMERO)) {
                let marco = RECT {
                    left: c.left - k(10),
                    top: c.top - k(7),
                    right: c.right + k(10),
                    bottom: c.bottom + k(7),
                };
                redondo(dc, marco, k(8), t.barra, t.borde);
            }
            pintar_encabezado(h, dc);
            return LRESULT(1);
        },
        // El encabezado pasa a ser parte de lo que dibuja Pidi. Los demás bordes quedan como los da Windows, con su sombra.
        // SAFETY: en sus dos formas, `lp` empieza con el RECT de la ventana.
        WM_NCCALCSIZE => unsafe {
            let r = lp.0 as *mut RECT;
            let arriba = (*r).top;
            DefWindowProcW(h, msg, wp, lp);
            (*r).top = arriba;
        },
        WM_NCHITTEST => unsafe {
            let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
            _ = ScreenToClient(h, &mut p);
            let x = cruz(h);
            let donde = match () {
                _ if !(0..x.right).contains(&p.x) || !(0..x.bottom).contains(&p.y) => {
                    return DefWindowProcW(h, msg, wp, lp);
                }
                _ if p.x >= x.left => HTCLOSE,
                _ => HTCAPTION,
            };
            return LRESULT(donde as isize);
        },
        WM_NCMOUSEMOVE => {
            let si = wp.0 as u32 == HTCLOSE;
            resaltar_cruz(h, si);
            let mut e = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE | TME_NONCLIENT,
                hwndTrack: h,
                dwHoverTime: 0,
            };
            unsafe {
                _ = TrackMouseEvent(&mut e);
                return DefWindowProcW(h, msg, wp, lp);
            }
        }
        WM_NCMOUSELEAVE => resaltar_cruz(h, false),
        // Windows dibujaría su propia cruz encima: se cierra al soltar, y nada más.
        WM_NCLBUTTONDOWN if wp.0 as u32 == HTCLOSE => {}
        WM_NCLBUTTONUP if wp.0 as u32 == HTCLOSE => {
            // Que no siga roja la próxima vez que aparezca.
            resaltar_cruz(h, false);
            unsafe { _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        // SAFETY: con este mensaje, `lp` es un DRAWITEMSTRUCT.
        WM_DRAWITEM => pintar_boton(unsafe { &*(lp.0 as *const DRAWITEMSTRUCT) }),
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            let (dc, t) = (HDC(wp.0 as _), tema::actual());
            let id = unsafe { GetDlgCtrlID(HWND(lp.0 as _)) } as u16;
            let color = match id {
                DICHO if MAL.get() => Tono::Rojo.colores().icono,
                CEDULA | ROTULO | DICHO | DESTINO | PIDE_NOMBRE | PIDE_NUMERO => t.apagado,
                _ => t.texto,
            };
            unsafe {
                SetTextColor(dc, color);
                SetBkColor(dc, t.barra);
            }
            return LRESULT(t.pincel_barra.0 as isize);
        }
        WM_DPICHANGED => acomodar(h),
        WM_TIMER => _ = con(|e| e.revisar(None)),
        WM_COMMAND if wp.0 == (EN_CHANGE as usize) << 16 | NUMERO as usize => {
            dar_forma(HWND(lp.0 as _));
            con(Estado::reconocer);
        }
        WM_COMMAND if lp.0 != 0 && (wp.0 >> 16) as u32 == BN_CLICKED => match wp.0 as u16 {
            FIRMAR => _ = con(Estado::aceptar),
            CANCELAR => _ = con(Estado::desistir),
            CAMBIAR => elegir_destino(h),
            MIS_DATOS => _ = con(Estado::corregir_datos),
            ELEGIR => elegir_copia(h),
            id @ TIPO..=TIPO_ULTIMO => {
                ELEGIDO.set((id - TIPO) as usize);
                for id in TIPO..=TIPO_ULTIMO {
                    unsafe { _ = InvalidateRect(Some(control(h, id)), None, false) };
                }
                dar_forma(control(h, NUMERO));
                con(Estado::reconocer);
            }
            _ => {}
        },
        WM_CLOSE => _ = con(Estado::desistir),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}
