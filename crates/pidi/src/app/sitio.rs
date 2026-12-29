//! Elegir dónde va el aviso de la firma. Lo dibuja y lo firma el complemento; acá se lo ve sobre la
//! página, se lo arrastra y se lo estira.

use super::*;
use crate::firmador::Firmador;
use crate::panel_firma::Botones;
use crate::tema::ACENTO;
use pidi_nucleo::complemento::{Dibujo, Edicion, Medio, Noticia, Orden, Sitio};
use std::cell::RefCell;

/// Lado del cuadrito para estirar, y cuánto alrededor de él ya se lo puede agarrar. A 96 ppp.
const ESQUINA: i32 = 12;
const AIRE_ESQUINA: i32 = 6;
/// Lo que cambia el tamaño con una flecha, y con el mismo gesto el lugar, en puntos.
const PASO_ESCALA: f32 = 0.05;
const PASO: f32 = 6.0;

/// Por dónde se agarró, y a qué distancia de su esquina, en píxeles.
#[derive(Clone, Copy)]
enum Agarre {
    Entero(i32, i32),
    Esquina(i32),
}

#[derive(Clone, Copy, PartialEq)]
enum Paso {
    Leyendo,
    Colocando,
    /// Manda la ventana del complemento.
    Esperando,
    /// Con `true`, vale la pena probar otra vez.
    Problema(bool),
}

pub(super) struct EnFirma {
    firmador: Firmador,
    /// Para no hacerle caso al anterior.
    numero: u64,
    vive: bool,
    paso: Paso,
    medio: Medio,
    /// El aviso, con lo que mide en puntos.
    aviso: Option<((f32, f32), Dibujo)>,
    /// El mismo, del tamaño con que se vio la última vez.
    a_medida: RefCell<Option<Dibujo>>,
    sitio: Option<Sitio>,
    /// Dónde quedó en cada página por la que pasó.
    lugares: HashMap<usize, Sitio>,
    agarre: Option<Agarre>,
}

/// Lo que sigue después de una noticia del complemento.
pub enum Sigue {
    Nada,
    /// La copia firmada, para mostrarla.
    Abrir(PathBuf),
}

impl App {
    /// Lo que se está viendo, y con qué contenido se abrió.
    pub fn para_firmar(&self) -> Option<(Apertura, Edicion)> {
        let d = self.doc.as_ref().filter(|d| d.paginas > 0)?;
        Some((d.apertura.clone(), d.edicion))
    }

    pub fn firmando(&self) -> bool {
        self.en_firma.is_some()
    }

    pub fn colocando(&self) -> bool {
        self.en_firma.as_ref().is_some_and(|f| f.paso == Paso::Colocando)
    }

    pub fn empezar_firma(&mut self, firmador: Firmador, numero: u64) {
        self.frenar();
        self.soltar_seleccion();
        disenos::olvidar_muestras();
        let medio = preferencias::medio_de_firma();
        self.en_firma = Some(EnFirma {
            firmador,
            numero,
            vive: true,
            paso: Paso::Leyendo,
            medio,
            aviso: None,
            a_medida: RefCell::default(),
            sitio: None,
            lugares: HashMap::new(),
            agarre: None,
        });
        self.decir_paso(Paso::Leyendo, (textos::averiguando(medio), ""));
        // El lugar de lo que se sabía de las otras firmas es para esto.
        self.poner_franja();
        self.actualizar();
    }

    /// Escape, o el botón: deja de esperar al teléfono, o de firmar. Devuelve si había algo que dejar.
    pub fn desistir_de_firmar(&mut self) -> bool {
        if disenos::cerrar(self.hwnd) {
            return true;
        }
        let Some(f) = &mut self.en_firma else { return false };
        if f.paso == Paso::Esperando && f.vive && f.firmador.pedir(Orden::Desistir).is_ok() {
            return true; // cuando conteste, el aviso sigue donde estaba
        }
        self.quitar_firma();
        self.poner_franja();
        self.hacer_lugar();
        self.repintar();
        self.actualizar();
        true
    }

    /// Sin devolverle el lugar a la página.
    pub(super) fn quitar_firma(&mut self) {
        if self.en_firma.take().is_some() {
            disenos::cerrar(self.hwnd);
            panel_firma::cerrar(self.hwnd);
        }
    }

    fn decir_paso(&mut self, paso: Paso, texto: (&str, &str)) {
        let Some(f) = &mut self.en_firma else { return };
        (f.paso, f.agarre) = (paso, None);
        let botones = match paso {
            Paso::Leyendo => Botones::Buscando,
            Paso::Colocando => Botones::Colocando,
            Paso::Esperando if f.medio == Medio::Telefono => Botones::Telefono,
            Paso::Esperando => Botones::Ninguno,
            Paso::Problema(true) => Botones::Reintentar,
            Paso::Problema(false) => Botones::Cerrar,
        };
        if paso != Paso::Colocando {
            disenos::cerrar(self.hwnd);
        }
        panel_firma::decir(self.hwnd, texto, botones, f.medio);
        // Según lo que diga, puede ser más alta.
        if self.area_libre() != self.area {
            self.hacer_lugar();
            self.repintar();
        }
        self.colocar_paneles();
        self.repintar_hojas();
    }

    /// Muestra los diseños, o los esconde.
    pub fn alternar_disenos(&mut self) {
        if !disenos::cerrar(self.hwnd) && self.colocando() {
            disenos::abrir(self.hwnd);
            self.colocar_paneles();
        }
    }

    /// Cambia el diseño del aviso. Mientras el complemento lo dibuja, se ve la muestra.
    pub fn elegir_diseno(&mut self, n: usize) {
        if !disenos::se_puede(n) {
            return self.cargar_firma();
        }
        let Some(f) = self.en_firma.as_mut().filter(|f| f.paso == Paso::Colocando) else { return };
        if n == disenos::elegido() || !f.vive || f.firmador.pedir(Orden::Diseno(n)).is_err() {
            return;
        }
        disenos::elegir(n);
        if let (Some((_, dibujo)), Some(m)) = (&mut f.aviso, disenos::muestra(n)) {
            *dibujo = m;
            f.a_medida.take();
        }
        disenos::actualizar(self.hwnd);
        panel_firma::actualizar(self.hwnd);
        self.repintar_hojas();
    }

    /// La ventana del complemento donde se dibuja la firma manuscrita. Si la guarda, llega como un aviso.
    pub fn cargar_firma(&mut self) {
        if let Some(f) = self.en_firma.as_mut().filter(|f| f.vive && f.paso == Paso::Colocando) {
            _ = f.firmador.pedir(Orden::MiFirma);
        }
    }

    /// La ventana del complemento: corregir los datos, enviarla otra vez, elegir la copia firmada.
    pub fn opciones_de_firma(&mut self) {
        if let Some(f) = self.en_firma.as_mut().filter(|f| f.vive && f.paso == Paso::Esperando) {
            _ = f.firmador.pedir(Orden::Opciones);
        }
    }

    /// `None` si el complemento terminó.
    pub fn noticia(&mut self, numero: u64, n: Option<Noticia>) -> Sigue {
        let Some(f) = self.en_firma.as_mut().filter(|f| f.numero == numero) else {
            return Sigue::Nada;
        };
        match n {
            Some(Noticia::Medio(medio)) => {
                f.medio = medio;
                disenos::olvidar_muestras();
                self.decir_paso(Paso::Leyendo, (textos::averiguando(medio), ""));
            }
            Some(Noticia::Disenos(nombres)) => disenos::nombrar(nombres),
            Some(Noticia::MiFirma(hay)) => disenos::hay_firma(self.hwnd, hay),
            Some(Noticia::Muestra { diseno, dibujo }) => disenos::llego(self.hwnd, diseno, dibujo),
            Some(Noticia::Aviso { diseno, medidas, dibujo }) => {
                disenos::elegir(diseno);
                disenos::llego_aviso(self.hwnd, diseno, &dibujo);
                f.aviso = Some((medidas, dibujo));
                f.a_medida.take();
                match f.paso {
                    // Solo cambió de diseño.
                    Paso::Colocando | Paso::Esperando => {
                        disenos::actualizar(self.hwnd);
                        panel_firma::actualizar(self.hwnd);
                        self.repintar_hojas();
                    }
                    _ => self.decir_paso(Paso::Colocando, textos::coloca_tu_firma()),
                }
                self.seguir_aviso();
            }
            Some(Noticia::Problema { texto, insistir }) => {
                self.decir_paso(Paso::Problema(insistir), (&texto, ""))
            }
            // No llegó a decir quién firma: no hay nada que colocar.
            Some(Noticia::Desistio) if f.aviso.is_none() => {
                f.vive = false;
                self.desistir_de_firmar();
            }
            Some(Noticia::Desistio) => self.decir_paso(Paso::Colocando, textos::coloca_tu_firma()),
            Some(Noticia::Firmado(ruta)) => return Sigue::Abrir(ruta),
            None => {
                f.vive = false;
                // Si ya había dicho por qué no se puede, eso explica más.
                if !matches!(f.paso, Paso::Problema(_)) {
                    self.decir_paso(Paso::Problema(true), (textos::sin_firmador(), ""));
                }
            }
        }
        Sigue::Nada
    }

    /// El botón principal de la franja. Devuelve `false` si hay que abrir el complemento de nuevo.
    pub fn seguir_firma(&mut self) -> bool {
        let Some(f) = &mut self.en_firma else { return true };
        let (orden, paso, texto) = match (f.paso, f.sitio) {
            (Paso::Colocando, Some(s)) => {
                (Orden::Firmar(s), Paso::Esperando, textos::esperando(f.medio))
            }
            (Paso::Problema(true), _) => {
                (Orden::Leer, Paso::Leyendo, (textos::averiguando(f.medio), ""))
            }
            _ => return true,
        };
        if !f.vive || f.firmador.pedir(orden).is_err() {
            return false;
        }
        self.decir_paso(paso, texto);
        true
    }

    /// Pasa de la tarjeta al teléfono, o al revés. Devuelve lo mismo que `seguir_firma`.
    pub fn cambiar_medio(&mut self, medio: Medio) -> bool {
        let Some(f) = &mut self.en_firma else { return true };
        if medio == f.medio || f.paso == Paso::Esperando {
            return true;
        }
        if !f.vive || f.firmador.pedir(Orden::Con(medio)).is_err() {
            return false;
        }
        // El aviso lleva los datos de quien firma: el que había ya no vale.
        f.aviso = None;
        f.medio = medio;
        disenos::olvidar_muestras();
        self.decir_paso(Paso::Leyendo, (textos::averiguando(medio), ""));
        true
    }

    // --- Dónde va --------------------------------------------------------------------------------

    /// La hoja con ese número, si se está viendo aunque sea un poco.
    fn a_la_vista(&self, pagina: usize) -> Option<Encuadre> {
        let m = self.mostrado.as_ref().filter(|m| m.apertura == self.apertura)?;
        let (w, h) = (self.area.ancho as i32, self.area.alto as i32);
        let e = m.lugar.puestos.iter().find(|p| p.pagina == pagina)?.lugar;
        (e.x < w && e.x + e.ancho > 0 && e.y < h && e.y + e.alto > 0).then_some(e)
    }

    fn mide(&self, pagina: usize) -> Option<(f32, f32)> {
        self.doc.as_ref()?.hojas.get(&pagina).copied()
    }

    /// Si su página ya no se ve, el aviso pasa a la que se está leyendo.
    pub(super) fn seguir_aviso(&mut self) {
        let Some(f) = self.en_firma.as_ref().filter(|f| f.paso != Paso::Esperando) else { return };
        let Some((medidas, _)) = &f.aviso else { return };
        if f.sitio.is_some_and(|s| self.a_la_vista(s.pagina).is_some()) {
            return;
        }
        let Some(pagina) = self.doc.as_ref().map(|d| d.pagina) else { return };
        let (Some(e), Some(hoja)) = (self.a_la_vista(pagina), self.mide(pagina)) else { return };
        let sitio = f.lugares.get(&pagina).copied().unwrap_or_else(|| {
            let (w, h) = (self.area.ancho as i32, self.area.alto as i32);
            let ve = (
                (-e.x).max(0) as f32 / e.escala,
                (-e.y).max(0) as f32 / e.escala,
                (w - e.x).min(e.ancho) as f32 / e.escala,
                (h - e.y).min(e.alto) as f32 / e.escala,
            );
            Sitio::inicial(pagina, hoja, *medidas, ve)
        });
        self.poner(sitio);
    }

    fn poner(&mut self, sitio: Sitio) {
        let Some(hoja) = self.mide(sitio.pagina) else { return };
        let Some(f) = &mut self.en_firma else { return };
        let Some((medidas, _)) = &f.aviso else { return };
        let sitio = sitio.dentro(hoja, *medidas);
        if f.sitio != Some(sitio) {
            f.sitio = Some(sitio);
            f.lugares.insert(sitio.pagina, sitio);
            self.repintar_hojas();
        }
    }

    /// El recuadro del aviso en la ventana, si se ve.
    fn recuadro(&self) -> Option<RECT> {
        let f = self.en_firma.as_ref()?;
        let (s, (medidas, _)) = (f.sitio?, f.aviso.as_ref()?);
        let e = self.a_la_vista(s.pagina)?;
        let k = |v: f32| (v * e.escala).round() as i32;
        let (left, top) = (e.x + k(s.x), e.y + k(s.y) + self.arriba());
        let (w, h) = (k(medidas.0 * s.escala), k(medidas.1 * s.escala));
        Some(RECT { left, top, right: left + w, bottom: top + h })
    }

    pub(super) fn en_pixeles(&self, v: i32) -> i32 {
        v * self.area.ppp as i32 / 96
    }

    /// El cuadrito, centrado en la esquina de abajo a la derecha.
    fn esquina(&self, r: &RECT) -> RECT {
        let m = self.en_pixeles(ESQUINA) / 2;
        RECT { left: r.right - m, top: r.bottom - m, right: r.right + m, bottom: r.bottom + m }
    }

    fn agarre_en(&self, x: i32, y: i32) -> Option<Agarre> {
        let r = self.recuadro().filter(|_| self.colocando() && self.en_la_pagina(y))?;
        let (q, a) = (self.esquina(&r), self.en_pixeles(AIRE_ESQUINA));
        if x >= q.left - a && x < q.right + a && y >= q.top - a && y < q.bottom + a {
            return Some(Agarre::Esquina(r.right - x));
        }
        let dentro = x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        dentro.then_some(Agarre::Entero(x - r.left, y - r.top))
    }

    /// Qué cursor va sobre el aviso, o mientras se lo mueve.
    pub fn cursor_del_aviso(&self, x: i32, y: i32) -> Option<windows::core::PCWSTR> {
        let suelto = || self.agarre_en(x, y);
        Some(match self.en_firma.as_ref()?.agarre.or_else(suelto)? {
            Agarre::Entero(..) => IDC_SIZEALL,
            Agarre::Esquina(_) => IDC_SIZENWSE,
        })
    }

    /// Devuelve si el ratón apretó el aviso.
    pub fn agarrar_aviso(&mut self, x: i32, y: i32) -> bool {
        let agarre = self.agarre_en(x, y);
        if let Some(f) = &mut self.en_firma {
            f.agarre = agarre;
        }
        agarre.is_some()
    }

    /// Devuelve si se lo estaba arrastrando.
    pub fn soltar_aviso(&mut self) -> bool {
        self.en_firma.as_mut().is_some_and(|f| f.agarre.take().is_some())
    }

    /// Lo lleva con el ratón, también a otra hoja. Devuelve si se lo está arrastrando.
    pub fn arrastrar_aviso(&mut self, x: i32, y: i32) -> bool {
        let Some(f) = &self.en_firma else { return false };
        let (Some(agarre), Some(s), Some((medidas, _))) = (f.agarre, f.sitio, &f.aviso) else {
            return false;
        };
        let nuevo = match agarre {
            Agarre::Entero(dx, dy) => {
                // Manda la hoja en la que está el ratón.
                let Some((pagina, _)) = self.en_hoja(x, y) else { return true };
                let Some(e) = self.a_la_vista(pagina) else { return true };
                Sitio {
                    pagina,
                    x: (x - dx - e.x) as f32 / e.escala,
                    y: (y - dy - self.arriba() - e.y) as f32 / e.escala,
                    ..s
                }
            }
            Agarre::Esquina(d) => {
                let Some(e) = self.a_la_vista(s.pagina) else { return true };
                let ancho = (x + d - e.x) as f32 / e.escala - s.x;
                self.estirado(s, ancho / medidas.0)
            }
        };
        self.poner(nuevo);
        true
    }

    /// Con otro tamaño, sin mover la esquina de arriba: crece hasta donde haya hoja.
    fn estirado(&self, s: Sitio, escala: f32) -> Sitio {
        let medidas = self.en_firma.as_ref().and_then(|f| f.aviso.as_ref()).map(|a| a.0);
        let (Some((w, h)), Some(hoja)) = (medidas, self.mide(s.pagina)) else { return s };
        let cabe = ((hoja.0 - s.x) / w).min((hoja.1 - s.y) / h);
        Sitio { escala: escala.min(cabe), ..s }
    }

    /// Con las flechas. `estirar` cambia el tamaño en vez del lugar.
    pub fn empujar_aviso(&mut self, dx: i32, dy: i32, estirar: bool) {
        let Some(s) = self.en_firma.as_ref().and_then(|f| f.sitio) else { return };
        self.poner(if estirar {
            self.estirado(s, s.escala + (dx + dy) as f32 * PASO_ESCALA)
        } else {
            Sitio { x: s.x + dx as f32 * PASO, y: s.y + dy as f32 * PASO, ..s }
        });
    }

    /// El aviso como se va a ver, con lo que la página tiene debajo.
    fn sobre_la_pagina(&self, dc: HDC, r: &RECT, d: &Dibujo) -> Option<Vec<u8>> {
        unsafe {
            let info = informar(d.ancho, d.alto);
            let mut puntos = std::ptr::null_mut();
            let mapa = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut puntos, None, 0).ok()?;
            let aparte = CreateCompatibleDC(Some(dc));
            let antes = SelectObject(aparte, mapa.into());
            _ = SetViewportOrgEx(aparte, -r.left, -r.top, None);
            FillRect(aparte, r, tema::actual().pincel_fondo);
            self.pintar_hojas(aparte, self.arriba());
            _ = GdiFlush();
            // `mapa` mide lo que `d`, con cuatro bytes por punto.
            let mut junto =
                std::slice::from_raw_parts(puntos.cast::<u8>(), d.pixeles.len()).to_vec();
            SelectObject(aparte, antes);
            _ = DeleteDC(aparte);
            _ = DeleteObject(mapa.into());
            d.sobre(&mut junto);
            Some(junto)
        }
    }

    /// Lo pinta por delante de las hojas, y deja recortado su lugar.
    pub(super) fn pintar_aviso(&self, dc: HDC) {
        let Some(r) = self.recuadro() else { return };
        let Some(f) = &self.en_firma else { return };
        let Some((_, original)) = &f.aviso else { return };
        let (w, h) = ((r.right - r.left).max(1) as usize, (r.bottom - r.top).max(1) as usize);
        let mut visto = f.a_medida.borrow_mut();
        if visto.as_ref().is_none_or(|d| (d.ancho, d.alto) != (w, h)) {
            *visto = Some(original.a_medida(w, h));
        }
        let Some(d) = &*visto else { return };
        let tapar = |r: &RECT| unsafe {
            ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
        };
        unsafe {
            SetDCBrushColor(dc, ACENTO);
            let pincel = HBRUSH(GetStockObject(DC_BRUSH).0);
            if self.colocando() {
                let q = self.esquina(&r);
                FillRect(dc, &q, pincel);
                tapar(&q);
            }
            // Si deja ver la página, sale ya junto con ella: pintarla antes haría un parpadeo.
            let junto = if d.opaco() { None } else { self.sobre_la_pagina(dc, &r, d) };
            let puntos = junto.as_ref().unwrap_or(&d.pixeles).as_ptr().cast();
            let info = informar(w, h);
            let (w, h) = (w as u32, h as u32);
            SetDIBitsToDevice(dc, r.left, r.top, w, h, 0, 0, 0, h, puntos, &info, DIB_RGB_COLORS);
            tapar(&r);
            let b = self.en_pixeles(1).max(1);
            let marco =
                RECT { left: r.left - b, top: r.top - b, right: r.right + b, bottom: r.bottom + b };
            FillRect(dc, &marco, pincel);
            tapar(&marco);
        }
    }
}
