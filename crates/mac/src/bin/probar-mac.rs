//! Usa Pidi como una persona, con teclado y ratón, y comprueba en la pantalla lo que pasó.
//!
//! `probar-mac Pidi.app carpeta-con-las-muestras salida`
//!
//! Con `PIDI_ARQ=x86_64` usa la parte para Mac con Intel.
//!
//! La primera hoja de las muestras tiene un bloque magenta de 150 × 50 puntos: dónde está y cuánto
//! mide en la pantalla dice qué parte se ve y con cuánto zoom.

#[cfg(target_os = "macos")]
#[path = "../origen.rs"]
mod origen;

#[cfg(target_os = "macos")]
fn main() {
    match mac::ejecutar() {
        Ok(0) => {}
        Ok(fallas) => {
            eprintln!("{fallas} fallas");
            std::process::exit(1);
        }
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Esta prueba es para macOS.");
}

#[cfg(target_os = "macos")]
mod mac {
    use crate::origen;
    use objc2_core_foundation::*;
    use objc2_core_graphics::*;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{Duration, Instant};

    const A: u16 = 0;
    const F: u16 = 3;
    const C: u16 = 8;
    const B: u16 = 11;
    const Q: u16 = 12;
    const W: u16 = 13;
    const UNO: u16 = 18;
    const DOS: u16 = 19;
    const MAS: u16 = 24;
    const CERO: u16 = 29;
    const P: u16 = 35;
    const RETORNO: u16 = 36;
    const M: u16 = 46;
    const ESC: u16 = 53;
    const INICIO: u16 = 115;
    const FIN: u16 = 119;
    const DERECHA: u16 = 124;
    const ABAJO: u16 = 125;
    const IDENTIDAD: &str = "com.centeran.pidi";

    /// El bloque magenta, en puntos de pantalla desde arriba a la izquierda.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    struct Bloque {
        x: f64,
        y: f64,
        ancho: f64,
        alto: f64,
    }

    impl Bloque {
        fn hay(&self) -> bool {
            self.ancho > 0.0
        }
        fn mide(&self, ancho: f64) -> bool {
            (self.ancho - ancho).abs() <= 2.5
        }
    }

    struct Prueba {
        app: String,
        /// Lo que se le agrega a `open` para elegir el procesador.
        arq: Vec<String>,
        muestras: PathBuf,
        salida: PathBuf,
        /// Tamaño de la pantalla, en puntos.
        tamano: CGSize,
        pasos: usize,
        fallas: usize,
    }

    type Nada = Result<(), String>;

    pub fn ejecutar() -> Result<usize, String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let [que, archivo] = &args[..]
            && que == "origen"
        {
            origen::mostrar(archivo);
            return Ok(0);
        }
        let [app, muestras, salida] = &args[..] else {
            return Err("uso: probar-mac Pidi.app carpeta salida".into());
        };
        let entera = |p: &str| std::fs::canonicalize(p).map_err(|e| format!("{p}: {e}"));
        std::fs::create_dir_all(salida).map_err(|e| e.to_string())?;
        let arq = std::env::var("PIDI_ARQ")
            .ok()
            .filter(|a| !a.is_empty())
            .map(|a| vec!["--arch".into(), a])
            .unwrap_or_default();
        let mut p = Prueba {
            arq,
            app: entera(app)?.to_string_lossy().into_owned(),
            muestras: entera(muestras)?,
            salida: entera(salida)?,
            tamano: CGDisplayBounds(CGMainDisplayID()).size,
            pasos: 0,
            fallas: 0,
        };
        type Escena = (&'static str, fn(&mut Prueba) -> Nada);
        let escenas: [Escena; 11] = [
            ("leer", Prueba::leer),
            ("texto", Prueba::texto),
            ("marcadores", Prueba::marcadores),
            ("avisos", Prueba::avisos),
            ("bienvenida", Prueba::bienvenida),
            ("soltar", Prueba::soltar),
            ("enlaces", Prueba::enlaces),
            ("oscuro en inglés", Prueba::en_ingles),
            ("largo", Prueba::largo),
            ("tiempos", Prueba::tiempos),
            // Al imprimir, macOS deja una pregunta suya en la pantalla: va última.
            ("menus", Prueba::menus),
        ];
        for (nombre, escena) in escenas {
            println!("== {nombre}");
            p.preparar("es");
            if let Err(e) = escena(&mut p) {
                p.anotar(nombre, false, &e);
            }
            p.matar();
        }
        Ok(p.fallas)
    }

    impl Prueba {
        // --- Escenas ---------------------------------------------------------------------------

        fn leer(&mut self) -> Nada {
            self.abrir("factura.pdf")?;
            let ancho = self.ver("abre una factura", |b| b.hay())?;
            if !self.arq.is_empty() {
                self.traducida();
            }
            self.tecla(UNO);
            self.ver("1: a tamaño real", |b| b.mide(200.0))?;
            self.tecla(MAS);
            let mas = self.ver("+: más cerca", |b| b.ancho > 210.0)?;
            self.tecla(CERO);
            let entera = self.ver("0: la hoja entera", |b| b.hay() && b.ancho < mas.ancho - 5.0)?;
            self.tecla(DOS);
            let al_ancho = self.ver("2: todo el ancho", |b| b.ancho > entera.ancho + 5.0)?;
            // En el medio de la pantalla, sobre la hoja.
            let centro = (self.tamano.width / 2.0, self.tamano.height / 2.0);
            self.rueda(centro, -2, false);
            self.ver("rueda: baja", |b| b.y < al_ancho.y - 20.0 || !b.hay())?;
            self.tecla(INICIO);
            self.ver("Inicio: vuelve arriba", |b| *b == al_ancho)?;
            self.rueda(centro, 1, true);
            self.ver("⌘ y rueda: más cerca", |b| b.ancho > al_ancho.ancho * 1.1)?;
            self.rueda(centro, -1, true);
            self.ver("⌘ y rueda: más lejos", |b| b.mide(al_ancho.ancho))?;
            println!("  al abrir medía {:.0} puntos", ancho.ancho);
            self.con_cmd(W);
            self.quedan("⌘W: se cierra la ventana y Pidi sigue", 0, 1)?;
            self.lanzar(None)?;
            self.quedan("abrirlo otra vez: la bienvenida", 1, 1)?;
            self.con_cmd(Q);
            self.quedan("⌘Q: sale", 0, 0)
        }

        fn texto(&mut self) -> Nada {
            self.abrir("factura.pdf")?;
            let b = self.ver("abre", |b| b.hay())?;
            _ = Command::new("sh").args(["-c", "printf nada | pbcopy"]).status();
            // «TOTAL 1 234 567,89» va 28 puntos debajo del bloque, y mide menos de 200.
            let k = b.ancho / 150.0;
            let y = b.y + b.alto + 22.0 * k;
            self.arrastrar((b.x + 1.0, y), (b.x + 260.0 * k, y));
            self.capturar("arrastrar: el total elegido");
            self.con_cmd(C);
            self.pegado("⌘C: copia lo elegido", |t| t.trim() == "TOTAL 1 234 567,89");
            self.con_cmd(A);
            self.con_cmd(C);
            self.pegado("⌘A y ⌘C: copia todo", |t| t.len() > 300 && t.contains("TOTAL"));
            self.tecla(B);
            self.escribir("total");
            std::thread::sleep(Duration::from_millis(700));
            self.capturar("B: buscar");
            self.tecla(RETORNO);
            std::thread::sleep(Duration::from_millis(300));
            self.capturar("Enter: el siguiente");
            self.tecla(ESC);
            // De vuelta en la página, las letras son otra vez atajos.
            std::thread::sleep(Duration::from_millis(400));
            self.tecla(INICIO);
            self.tecla(UNO);
            self.ver("Esc: el teclado vuelve a la página", |b| b.mide(200.0))?;
            Ok(())
        }

        fn marcadores(&mut self) -> Nada {
            self.abrir("marcadores.pdf")?;
            let con = self.ver("abre con su índice", |b| b.hay())?;
            self.tecla(M);
            let sin = self.ver("M: sin el índice", |b| b.hay() && b.x < con.x - 20.0)?;
            self.tecla(M);
            self.ver("M: otra vez con él", |b| *b == con)?;
            let v = self.ventana()?;
            // El tercer renglón: más o menos en su lugar, y siempre sobre la lista.
            self.clic((v.origin.x + 90.0, v.origin.y + 52.0 + 10.0 + 26.0 * 2.5));
            self.ver("clic en un capítulo: va a su hoja", |b| b.y < con.y - 20.0 || !b.hay())?;
            println!("  sin índice empezaba en {:.0}; con él, en {:.0}", sin.x, con.x);
            Ok(())
        }

        fn avisos(&mut self) -> Nada {
            self.abrir("protegido.pdf")?;
            std::thread::sleep(Duration::from_millis(1500));
            self.capturar("pide la contraseña");
            self.escribir("mala");
            self.tecla(RETORNO);
            std::thread::sleep(Duration::from_millis(900));
            self.capturar("la contraseña no es esa");
            self.escribir("pidi");
            self.tecla(RETORNO);
            std::thread::sleep(Duration::from_millis(1200));
            self.capturar("con la contraseña buena");
            self.matar();
            for (cual, que) in [
                ("danado.pdf", "un archivo dañado"),
                ("firmas/valida.pdf", "un documento firmado"),
                ("tamanos.pdf", "hojas de varios tamaños"),
                ("enlaces.pdf", "enlaces"),
            ] {
                self.abrir(cual)?;
                std::thread::sleep(Duration::from_millis(1500));
                self.ventana()?;
                self.capturar(que);
                self.matar();
            }
            Ok(())
        }

        fn bienvenida(&mut self) -> Nada {
            for vez in 1..=2 {
                self.lanzar(None)?;
                let v = self.ventana()?;
                std::thread::sleep(Duration::from_millis(500));
                self.capturar(&format!("bienvenida {vez}: el logo se mueve"));
                std::thread::sleep(Duration::from_millis(2500));
                self.capturar(&format!("bienvenida {vez}: quieta"));
                let antes = self.cuantas()?;
                self.clic((v.origin.x + v.size.width / 2.0, v.origin.y + v.size.height * 0.55));
                let inicio = Instant::now();
                while self.cuantas()? <= antes && inicio.elapsed() < Duration::from_secs(12) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                let bien = self.cuantas()? > antes;
                std::thread::sleep(Duration::from_millis(700));
                let detalle = format!("a los {} ms", inicio.elapsed().as_millis());
                self.anotar(&format!("clic {vez}: elegir un documento"), bien, &detalle);
                self.matar();
            }
            Ok(())
        }

        /// Suelta un documento sobre la bienvenida y otro sobre el que quedó.
        fn soltar(&mut self) -> Nada {
            self.lanzar(None)?;
            self.ventana()?;
            std::thread::sleep(Duration::from_millis(1500));
            let centro = (self.tamano.width / 2.0, self.tamano.height / 2.0);
            let mut antes = Bloque::default();
            for (cual, que) in [
                ("factura.pdf", "soltar en la bienvenida"),
                ("marcadores.pdf", "soltar otro encima"),
            ] {
                let este = std::env::current_exe().map_err(|e| e.to_string())?;
                let mut origen = Command::new(este)
                    .arg("origen")
                    .arg(self.muestras.join(cual))
                    .spawn()
                    .map_err(|e| e.to_string())?;
                std::thread::sleep(Duration::from_millis(1200));
                let medio = origen::LADO / 2.0;
                self.arrastrar((origen::LUGAR.0 + medio, origen::LUGAR.1 + medio), centro);
                let visto = self.ver(que, |b| b.hay() && *b != antes);
                _ = origen.kill();
                _ = origen.wait();
                antes = visto?;
            }
            Ok(())
        }

        fn enlaces(&mut self) -> Nada {
            self.abrir("enlaces.pdf")?;
            let v = self.ventana()?;
            std::thread::sleep(Duration::from_millis(1200));
            // «A la página 3», con la hoja a todo el ancho.
            let k = (v.size.width - 20.0) / 595.0;
            let enlace = (v.origin.x + 10.0 + 90.0 * k, v.origin.y + 62.0 + 186.0 * k);
            self.mouse(CGEventType::MouseMoved, enlace, 0);
            std::thread::sleep(Duration::from_millis(400));
            self.capturar("el ratón sobre un enlace");
            self.clic(enlace);
            std::thread::sleep(Duration::from_millis(900));
            self.capturar("clic en el enlace: a la página 3");
            Ok(())
        }

        fn menus(&mut self) -> Nada {
            self.abrir("factura.pdf")?;
            let b = self.ver("abre", |b| b.hay())?;
            let centro = (self.tamano.width / 2.0, self.tamano.height / 2.0);
            self.menu(centro);
            self.capturar("menú del clic derecho");
            self.tecla(ESC);
            // Cada menú de arriba, para mirarlo.
            self.clic((85.0, 12.0));
            std::thread::sleep(Duration::from_millis(500));
            for que in ["Pidi", "Archivo", "Edición", "Ver", "Ir", "Ventana", "Ayuda"] {
                self.capturar(&format!("menú {que}"));
                self.tecla(DERECHA);
                std::thread::sleep(Duration::from_millis(250));
            }
            self.tecla(ESC);
            self.tecla(ESC);
            let antes = self.cuantas()?;
            self.tecla(P);
            let inicio = Instant::now();
            while self.cuantas()? <= antes && inicio.elapsed() < Duration::from_secs(12) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let detalle = format!("a los {} ms", inicio.elapsed().as_millis());
            let bien = self.cuantas()? > antes;
            std::thread::sleep(Duration::from_millis(2500));
            self.anotar("P: imprimir", bien, &detalle);
            self.tecla(ESC);
            std::thread::sleep(Duration::from_millis(800));
            self.ver("Esc: vuelve a la página", |v| *v == b)?;
            Ok(())
        }

        fn en_ingles(&mut self) -> Nada {
            self.preparar("en");
            let marcadores = self.muestras.join("marcadores.pdf");
            let mut orden = Command::new("open");
            orden.args(&self.arq).arg("-a").arg(&self.app).arg(marcadores);
            let aspecto = ["write", "-g", "AppleInterfaceStyle", "Dark"];
            _ = Command::new("defaults").args(aspecto).status();
            _ = orden.status();
            let con = self.ver("en inglés y oscuro", |b| b.hay())?;
            self.tecla(B);
            self.ver("B: sin los marcadores", |b| b.hay() && b.x < con.x - 20.0)?;
            self.tecla(F);
            self.escribir("primeros");
            std::thread::sleep(Duration::from_millis(900));
            self.capturar("F: buscar en inglés");
            self.tecla(ESC);
            self.menu((self.tamano.width / 2.0, self.tamano.height / 2.0));
            self.capturar("menú en inglés");
            self.tecla(ESC);
            _ = Command::new("defaults").args(["delete", "-g", "AppleInterfaceStyle"]).status();
            Ok(())
        }

        /// Un documento largo, y otro más con el primero abierto.
        fn largo(&mut self) -> Nada {
            self.abrir("largo.pdf")?;
            let b = self.ver("abre uno de 800 hojas", |b| b.hay())?;
            self.tecla(FIN);
            self.ver("Fin: la última hoja", |b| !b.hay())?;
            self.tecla(INICIO);
            self.ver("Inicio: la primera", |v| *v == b)?;
            for _ in 0..6 {
                self.tecla(ABAJO);
            }
            self.ver("abajo: se corre", |v| v.y < b.y - 20.0 || !v.hay())?;
            self.abrir("factura.pdf")?;
            self.quedan("otro documento: otra ventana", 2, 1)?;
            self.ver("se ve la factura", |b| b.hay())?;
            self.abrir("largo.pdf")?;
            std::thread::sleep(Duration::from_millis(800));
            self.quedan("el que ya estaba: la misma ventana", 2, 1)?;
            self.tecla(FIN);
            self.ver("las teclas van a la que está adelante", |b| !b.hay())?;
            self.con_cmd(W);
            self.quedan("⌘W: queda la otra", 1, 1)?;
            self.tecla(UNO);
            self.ver("y sigue andando", |b| b.mide(200.0))?;
            Ok(())
        }

        /// Desde que se pide abrir hasta que el documento está en la pantalla.
        fn tiempos(&mut self) -> Nada {
            for cual in ["factura.pdf", "largo.pdf"] {
                let mut medidas = vec![];
                for _ in 0..5 {
                    self.matar();
                    let inicio = Instant::now();
                    self.abrir(cual)?;
                    while !self.bloque()?.hay() {
                        if inicio.elapsed() > Duration::from_secs(8) {
                            return Err(format!("{cual} no apareció"));
                        }
                    }
                    medidas.push(inicio.elapsed().as_millis());
                }
                medidas.sort();
                println!("  {cual}: {} ms ({medidas:?})", medidas[2]);
            }
            // Lo más común en una Mac: Pidi ya estaba abierto.
            self.con_cmd(W);
            let mut medidas = vec![];
            for _ in 0..5 {
                std::thread::sleep(Duration::from_millis(700));
                let inicio = Instant::now();
                self.abrir("factura.pdf")?;
                while !self.bloque()?.hay() {
                    if inicio.elapsed() > Duration::from_secs(8) {
                        return Err("factura.pdf no apareció con Pidi abierto".into());
                    }
                }
                medidas.push(inicio.elapsed().as_millis());
                self.con_cmd(W);
            }
            medidas.sort();
            println!("  factura.pdf con Pidi ya abierto: {} ms ({medidas:?})", medidas[2]);
            Ok(())
        }

        // --- Pidi ------------------------------------------------------------------------------

        fn preparar(&self, idioma: &str) {
            _ = Command::new("defaults").args(["delete", IDENTIDAD]).output();
            _ = Command::new("defaults").args(["write", IDENTIDAD, "PidiIdioma", idioma]).status();
        }

        fn abrir(&self, cual: &str) -> Nada {
            self.lanzar(Some(self.muestras.join(cual)))
        }

        fn lanzar(&self, que: Option<PathBuf>) -> Nada {
            let mut orden = Command::new("open");
            orden.args(&self.arq).arg("-a").arg(&self.app).args(que);
            let r = orden.status().map_err(|e| e.to_string())?;
            r.success().then_some(()).ok_or("open falló".into())
        }

        fn programa(&self) -> String {
            format!("{}/Contents/MacOS/Pidi", self.app)
        }

        fn procesos(&self) -> usize {
            let r = Command::new("pgrep").arg("-f").arg(self.programa()).output();
            r.map_or(0, |o| String::from_utf8_lossy(&o.stdout).lines().count())
        }

        fn matar(&self) {
            _ = Command::new("pkill").arg("-f").arg(self.programa()).status();
            let inicio = Instant::now();
            while self.procesos() > 0 && inicio.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(300));
        }

        /// Que esté corriendo la parte para Intel, y no la de Apple Silicon.
        fn traducida(&mut self) {
            const TRADUCIDO: u32 = 0x20000; // P_TRANSLATED, de sys/proc.h
            let ps = Command::new("ps").args(["-axo", "flags=,comm="]).output();
            let ps = ps.map(|s| String::from_utf8_lossy(&s.stdout).into_owned());
            let (linea, programa) = (ps.unwrap_or_default(), self.programa());
            let linea = linea.lines().find(|l| l.ends_with(&programa)).unwrap_or("no está");
            let flags = linea.split_whitespace().next().unwrap_or_default();
            let si = u32::from_str_radix(flags, 16).is_ok_and(|f| f & TRADUCIDO != 0);
            self.anotar("corre la parte para Intel", si, linea.trim());
        }

        /// Espera a que Pidi tenga esas ventanas y esos procesos.
        fn quedan(&mut self, que: &str, ventanas: usize, procesos: usize) -> Nada {
            let inicio = Instant::now();
            loop {
                let hay = (self.documentos()?, self.procesos());
                let bien = hay == (ventanas, procesos);
                if bien || inicio.elapsed() > Duration::from_secs(8) {
                    std::thread::sleep(Duration::from_millis(500));
                    self.anotar(que, bien, &format!("{} ventanas, {} procesos", hay.0, hay.1));
                    return Ok(());
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        /// Las ventanas grandes: no cuentan los avisos ni las ayudas.
        fn documentos(&self) -> Result<usize, String> {
            Ok(self.ventanas()?.iter().filter(|v| v.size.height > 200.0).count())
        }

        fn pegado(&mut self, que: &str, sirve: impl Fn(&str) -> bool) {
            let inicio = Instant::now();
            let mut texto = String::new();
            while inicio.elapsed() < Duration::from_secs(3) {
                let r = Command::new("pbpaste").env("LC_ALL", "en_US.UTF-8").output();
                texto = r.map_or(String::new(), |o| String::from_utf8_lossy(&o.stdout).into());
                if sirve(&texto) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            let corto: String = texto.chars().take(60).collect();
            self.anotar(que, sirve(&texto), &format!("{} letras: {corto:?}", texto.len()));
        }

        // --- La pantalla -----------------------------------------------------------------------

        /// Las ventanas de Pidi que se ven. No hace falta permiso para saber dónde están.
        fn ventanas(&self) -> Result<Vec<CGRect>, String> {
            let quien = CFString::from_static_str("kCGWindowOwnerName");
            let donde = CFString::from_static_str("kCGWindowBounds");
            let lista = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0)
                .ok_or("macOS no dice qué ventanas hay")?;
            let lista: CFRetained<CFArray<CFDictionary<CFString, CFType>>> =
                unsafe { CFRetained::cast_unchecked(lista) };
            let mut ventanas = vec![];
            for v in lista.iter() {
                let nombre = v.get(&quien).and_then(|n| n.downcast::<CFString>().ok());
                if nombre.is_none_or(|n| n.to_string() != "Pidi") {
                    continue;
                }
                let marco = v.get(&donde).and_then(|m| m.downcast::<CFDictionary>().ok());
                let mut r = CGRect::default();
                if unsafe { CGRectMakeWithDictionaryRepresentation(marco.as_deref(), &mut r) } {
                    ventanas.push(r);
                }
            }
            Ok(ventanas)
        }

        /// Espera a que Pidi tenga una ventana, y dice dónde.
        fn ventana(&self) -> Result<CGRect, String> {
            let inicio = Instant::now();
            loop {
                let grande = self.ventanas()?.into_iter().find(|v| v.size.height > 200.0);
                if let Some(v) = grande {
                    return Ok(v);
                }
                if inicio.elapsed() > Duration::from_secs(15) {
                    return Err("no hay ninguna ventana de Pidi".into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        /// Cuántas ventanas hay en total: los diálogos de macOS son de otro programa.
        fn cuantas(&self) -> Result<usize, String> {
            let l = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0);
            Ok(l.ok_or("macOS no dice qué ventanas hay")?.count() as usize)
        }

        #[allow(deprecated)] // ScreenCaptureKit avisa por cuadros; para esto alcanza con mirar.
        fn bloque(&self) -> Result<Bloque, String> {
            let todo = CGDisplayBounds(CGMainDisplayID());
            let imagen = CGDisplayCreateImageForRect(CGMainDisplayID(), todo)
                .ok_or("macOS no deja mirar la pantalla")?;
            let (ancho, por_fila) =
                (CGImage::width(Some(&imagen)), CGImage::bytes_per_row(Some(&imagen)));
            let datos = CGDataProvider::data(CGImage::data_provider(Some(&imagen)).as_deref())
                .ok_or("la captura vino vacía")?;
            let datos = unsafe { datos.as_bytes_unchecked() };
            // Solo en la ventana de Pidi: en el Dock hay iconos con ese color.
            let k = ancho as f64 / todo.size.width;
            let ventana = self.ventanas()?.into_iter().find(|v| v.size.height > 200.0);
            let Some(v) = ventana else { return Ok(Bloque::default()) };
            let entre = |v: f64, largo: f64| {
                ((v * k).max(0.0) as usize)..(((v + largo) * k).max(0.0) as usize)
            };
            let (en_x, en_y) = (entre(v.origin.x, v.size.width), entre(v.origin.y, v.size.height));
            let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
            for (y, fila) in datos.chunks_exact(por_fila).enumerate() {
                if !en_y.contains(&y) {
                    continue;
                }
                for (x, p) in fila[..ancho * 4].as_chunks::<4>().0.iter().enumerate() {
                    if en_x.contains(&x) && p[0] > 190 && p[1] < 90 && p[2] > 190 {
                        (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                    }
                }
            }
            if x0 > x1 {
                return Ok(Bloque::default());
            }
            let p = |v: usize| v as f64 / k;
            Ok(Bloque { x: p(x0), y: p(y0), ancho: p(x1 + 1 - x0), alto: p(y1 + 1 - y0) })
        }

        /// Dos miradas seguidas que cumplan y sean iguales: una sola puede ser de paso.
        fn ver(&mut self, que: &str, sirve: impl Fn(&Bloque) -> bool) -> Result<Bloque, String> {
            let inicio = Instant::now();
            let mut antes = None;
            loop {
                let b = self.bloque()?;
                let bien = sirve(&b) && antes == Some(b);
                if bien || inicio.elapsed() > Duration::from_secs(8) {
                    let Bloque { x, y, ancho, alto } = b;
                    self.anotar(que, bien, &format!("{ancho:.0} × {alto:.0} en {x:.0}, {y:.0}"));
                    return if bien { Ok(b) } else { Err(format!("no pasó: {que}")) };
                }
                antes = Some(b);
                std::thread::sleep(Duration::from_millis(80));
            }
        }

        fn anotar(&mut self, que: &str, bien: bool, detalle: &str) {
            println!("{} {que} ({detalle})", if bien { "✔" } else { "✘" });
            self.fallas += !bien as usize;
            self.capturar(que);
        }

        fn capturar(&mut self, que: &str) {
            self.pasos += 1;
            let nombre = format!("{:02} {}.png", self.pasos, que.replace(['/', ':'], ","));
            _ = Command::new("screencapture").arg("-x").arg(self.salida.join(nombre)).status();
        }

        // --- Teclado y ratón -------------------------------------------------------------------

        fn tecla(&self, codigo: u16) {
            self.tecla_con(codigo, CGEventFlags::empty());
        }

        fn con_cmd(&self, codigo: u16) {
            self.tecla_con(codigo, CGEventFlags::MaskCommand);
            std::thread::sleep(Duration::from_millis(150));
        }

        fn tecla_con(&self, codigo: u16, con: CGEventFlags) {
            for abajo in [true, false] {
                let e = CGEvent::new_keyboard_event(None, codigo, abajo);
                CGEvent::set_flags(e.as_deref(), con);
                mandar(e);
            }
        }

        fn escribir(&self, texto: &str) {
            // A y Z del teclado de Estados Unidos, que es el de los equipos de GitHub.
            const LETRAS: [u16; 26] = [
                0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13,
                7, 16, 6,
            ];
            std::thread::sleep(Duration::from_millis(300));
            for l in texto.bytes() {
                self.tecla(LETRAS[(l - b'a') as usize]);
            }
        }

        fn mouse(&self, tipo: CGEventType, p: (f64, f64), clics: i64) {
            let punto = CGPoint { x: p.0, y: p.1 };
            let e = CGEvent::new_mouse_event(None, tipo, punto, CGMouseButton::Left);
            CGEvent::set_integer_value_field(
                e.as_deref(),
                CGEventField::MouseEventClickState,
                clics,
            );
            mandar(e);
        }

        fn clic(&self, p: (f64, f64)) {
            self.mouse(CGEventType::MouseMoved, p, 0);
            self.mouse(CGEventType::LeftMouseDown, p, 1);
            self.mouse(CGEventType::LeftMouseUp, p, 1);
        }

        fn arrastrar(&self, desde: (f64, f64), hasta: (f64, f64)) {
            const PARTES: usize = 12;
            self.mouse(CGEventType::MouseMoved, desde, 0);
            self.mouse(CGEventType::LeftMouseDown, desde, 1);
            for i in 1..=PARTES {
                let k = i as f64 / PARTES as f64;
                let p = (desde.0 + (hasta.0 - desde.0) * k, desde.1 + (hasta.1 - desde.1) * k);
                self.mouse(CGEventType::LeftMouseDragged, p, 1);
            }
            // macOS necesita un momento para saber sobre qué ventana quedó.
            std::thread::sleep(Duration::from_millis(250));
            self.mouse(CGEventType::LeftMouseUp, hasta, 1);
        }

        fn rueda(&self, p: (f64, f64), pasos: i32, con_cmd: bool) {
            self.mouse(CGEventType::MouseMoved, p, 0);
            let e = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Line, 1, pasos, 0, 0);
            if con_cmd {
                CGEvent::set_flags(e.as_deref(), CGEventFlags::MaskCommand);
            }
            mandar(e);
        }

        fn menu(&self, p: (f64, f64)) {
            let punto = CGPoint { x: p.0, y: p.1 };
            self.mouse(CGEventType::MouseMoved, p, 0);
            std::thread::sleep(Duration::from_millis(100));
            for tipo in [CGEventType::RightMouseDown, CGEventType::RightMouseUp] {
                mandar(CGEvent::new_mouse_event(None, tipo, punto, CGMouseButton::Right));
            }
            std::thread::sleep(Duration::from_millis(700));
        }
    }

    fn mandar(e: Option<CFRetained<CGEvent>>) {
        CGEvent::post(CGEventTapLocation::HIDEventTap, e.as_deref());
        std::thread::sleep(Duration::from_millis(25));
    }
}
