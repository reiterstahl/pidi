//! El complemento que firma, si está instalado. Es otro programa: Pidi lo abre recién al firmar, le
//! dice dónde va el aviso y escucha lo que cuenta. El PIN lo pide él y nunca pasa por Pidi.

use crate::{preferencias, textos};
use pidi_nucleo::Apertura;
use pidi_nucleo::complemento::{Edicion, Noticia, Orden, entregar_clave};
use pidi_nucleo::tienda;
use std::io::BufReader;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

/// Va en su propia carpeta, al lado de Pidi.
pub fn instalado() -> Option<PathBuf> {
    let ruta = std::env::current_exe().ok()?.with_file_name("firma").join("pidi-firma.exe");
    ruta.is_file().then_some(ruta)
}

/// Lo mismo, si además la persona quiere firmar. Con el instalador se elige ahí; con la Store, en el menú.
pub fn ofrecido() -> Option<PathBuf> {
    instalado().filter(|_| tienda::familia().is_none() || preferencias::firma_digital())
}

/// Al soltarlo se cierra su entrada, y con eso termina.
pub struct Firmador {
    proceso: Child,
    entrada: ChildStdin,
}

impl Firmador {
    /// Empieza a leer la tarjeta. `contar` recibe lo que diga, desde otro hilo, y `None` al terminar.
    pub fn lanzar(
        programa: &Path,
        documento: &Apertura,
        edicion: Edicion,
        hwnd: HWND,
        contar: impl Fn(Option<Noticia>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let mut proceso = Command::new(programa)
            .args(["--idioma", textos::idioma()])
            .args(["--ventana", &(hwnd.0 as isize).to_string()])
            .args(["--edicion", &edicion.to_string()])
            .arg(&documento.ruta)
            // Ni la carpeta del documento queda ocupada, ni se carga nada de ella.
            .current_dir(programa.parent().unwrap_or(programa))
            .creation_flags(CREATE_NO_WINDOW.0)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(mut entrada), Some(salida)) = (proceso.stdin.take(), proceso.stdout.take())
        else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        entregar_clave(&mut entrada, documento.clave.as_deref().unwrap_or_default())?;
        std::thread::spawn(move || {
            let mut salida = BufReader::new(salida);
            while let Ok(Some(n)) = Noticia::leer(&mut salida) {
                contar(Some(n));
            }
            contar(None);
        });
        Ok(Self { proceso, entrada })
    }

    pub fn pedir(&mut self, o: Orden) -> std::io::Result<()> {
        // Pidi está al frente: sin este permiso, la ventana del PIN quedaría detrás.
        unsafe { _ = AllowSetForegroundWindow(self.proceso.id()) };
        o.escribir(&mut self.entrada)
    }
}
