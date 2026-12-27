//! Elegir dónde va el aviso de la firma. Lo dibuja y lo firma el complemento; acá se lo ve sobre la
//! página, se lo arrastra y se lo estira.

use super::*;
use crate::firmador::Firmador;
use crate::panel_firma::{self, Botones};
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
    pub fn para_firmar(&self) -> Option<(PathBuf, Edicion)> {
        let d = self.doc.as_ref().filter(|d| d.paginas > 0)?;
        Some((d.apertura.ruta.clone(), d.edicion))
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
        self.en_firma = Some(EnFirma {
            firmador,
            numero,
            vive: true,
            paso: Paso::Leyendo,
            medio: Medio::default(),
            aviso: None,
            a_medida: RefCell::default(),
            sitio: None,
            lugares: HashMap::new(),
            agarre: None,
        });
        self.decir_paso(Paso::Leyendo, textos::averiguando(Medio::default()));
    }

    /// Devuelve si había algo que dejar.
    pub fn dejar_de_firmar(&mut self) -> bool {
        let habia = self.en_firma.take().is_some();
        if habia {
            panel_firma::cerrar(self.hwnd);
            self.repintar_hojas();
        }
        habia
    }

    fn decir_paso(&mut self, paso: Paso, texto: &str) {
        let Some(f) = &mut self.en_firma else { return };
        (f.paso, f.agarre) = (paso, None);
        let botones = match paso {
            Paso::Leyendo => Botones::Cancelar,
            Paso::Colocando => Botones::FirmarOCancelar,
            Paso::Esperando => Botones::Ninguno,
            Paso::Problema(true) => Botones::ReintentarOCancelar,
            Paso::Problema(false) => Botones::Cerrar,
        };
        panel_firma::decir(self.hwnd, texto, botones, f.medio.otro());
        self.colocar_paneles();
        self.repintar_hojas();
    }

    /// `None` si el complemento terminó.
    pub fn noticia(&mut self, numero: u64, n: Option<Noticia>) -> Sigue {
        let Some(f) = self.en_firma.as_mut().filter(|f| f.numero == numero) else {
            return Sigue::Nada;
        };
        match n {
            Some(Noticia::Medio(medio)) => {
                f.medio = medio;
                self.decir_paso(Paso::Leyendo, textos::averiguando(medio));
            }
            Some(Noticia::Aviso { medidas, dibujo }) => {
                f.aviso = Some((medidas, dibujo));
                f.a_medida.take();
                self.decir_paso(Paso::Colocando, textos::colocar_aviso());
                self.seguir_aviso();
            }
            Some(Noticia::Problema { texto, insistir }) => {
                self.decir_paso(Paso::Problema(insistir), &texto)
            }
            // No llegó a decir quién firma: no hay nada que colocar.
            Some(Noticia::Desistio) if f.aviso.is_none() => _ = self.dejar_de_firmar(),
            Some(Noticia::Desistio) => self.decir_paso(Paso::Colocando, textos::colocar_aviso()),
            Some(Noticia::Firmado(ruta)) => return Sigue::Abrir(ruta),
            None => {
                f.vive = false;
                // Si ya había dicho por qué no se puede, eso explica más.
                if !matches!(f.paso, Paso::Problema(_)) {
                    self.decir_paso(Paso::Problema(true), textos::sin_firmador());
                }
            }
        }
        Sigue::Nada
    }

    /// El botón principal del panel. Devuelve `false` si hay que abrir el complemento de nuevo.
    pub fn seguir_firma(&mut self) -> bool {
        let Some(f) = &mut self.en_firma else { return true };
        let (orden, paso, texto) = match (f.paso, f.sitio) {
            (Paso::Colocando, Some(s)) => {
                (Orden::Firmar(s), Paso::Esperando, textos::esperando(f.medio))
            }
            (Paso::Problema(true), _) => (Orden::Leer, Paso::Leyendo, textos::averiguando(f.medio)),
            _ => return true,
        };
        if !f.vive || f.firmador.pedir(orden).is_err() {
            return false;
        }
        self.decir_paso(paso, texto);
        true
    }

    /// Pasa de la tarjeta al teléfono, o al revés. Devuelve lo mismo que `seguir_firma`.
    pub fn cambiar_medio(&mut self) -> bool {
        let Some(f) = &mut self.en_firma else { return true };
        if !matches!(f.paso, Paso::Colocando | Paso::Problema(_)) {
            return true;
        }
        let medio = f.medio.otro();
        if !f.vive || f.firmador.pedir(Orden::Con(medio)).is_err() {
            return false;
        }
        // El aviso lleva los datos de quien firma: el que había ya no vale.
        f.aviso = None;
        f.medio = medio;
        self.decir_paso(Paso::Leyendo, textos::averiguando(medio));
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
            let (info, puntos) = (informar(w, h), d.pixeles.as_ptr().cast());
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
