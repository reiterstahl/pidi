//! Un documento en una pantalla: el lector y lo que la pantalla todavía no vino a buscar.

use pidi_nucleo::formato::Copiado;
use pidi_nucleo::indice::Marcador;
use pidi_nucleo::lector::{Aviso, Gustos, Lector, Marco};
use pidi_nucleo::texto::Destino;
use pidi_nucleo::vista::{Ajuste, Area, Encuadre, Presentacion};
use pidi_nucleo::{Mapa, Respuesta, Trabajador};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

/// Lo que cambió, como se lo dice a la pantalla.
const HOJAS: i32 = 1;
const ESTADO: i32 = 1 << 1;
const AVISO: i32 = 1 << 2;
const CUENTA: i32 = 1 << 3;
const ESPERA: i32 = 1 << 4;
const INDICE: i32 = 1 << 5;
const COPIA: i32 = 1 << 6;

pub struct Mesa {
    pub lector: Lector,
    respuestas: Receiver<Respuesta>,
    /// Suena cuando hay algo en `respuestas`. La otra punta la mira el hilo de la pantalla.
    timbre: UnixStream,
    para_la_pantalla: Option<UnixStream>,
    pub indice: Vec<Marcador>,
    pub copia: Option<Copiado>,
    /// Lo que se mandó a pintar y todavía hay que copiar.
    laminas: HashMap<usize, Arc<Mapa>>,
    resaltes: Vec<Arc<Mapa>>,
}

fn marco(ancho: i32, alto: i32, ppp: i32) -> Marco {
    let [ancho, alto, ppp] = [ancho, alto, ppp].map(|v| v.max(1) as u32);
    Marco { area: Area { ancho, alto, ppp }, franja: 0 }
}

impl Mesa {
    pub fn nueva(pdfium: PathBuf, ancho: i32, alto: i32, ppp: i32) -> std::io::Result<Self> {
        let (timbre, para_la_pantalla) = UnixStream::pair()?;
        timbre.set_nonblocking(true)?;
        para_la_pantalla.set_nonblocking(true)?;
        let (tx, respuestas) = channel();
        let avisa = timbre.try_clone()?;
        let trabajador = Trabajador::nuevo(pdfium, move |r| {
            _ = tx.send(r);
            // Si está lleno, ya hay de sobra para que la pantalla venga a mirar.
            _ = (&avisa).write(&[1]);
        });
        // En un teléfono el índice no entra al lado de la página: se abre encima, cuando se pide.
        let presentacion = Presentacion { continua: true, doble: false };
        let ajuste = Ajuste::Ancho;
        let gustos = Gustos { presentacion, suave: true, marcadores: false, ajuste };
        let mut lector = Lector::nuevo(trabajador, marco(ancho, alto, ppp), gustos);
        lector.ya_se_ve();
        Ok(Self {
            lector,
            respuestas,
            timbre: para_la_pantalla.try_clone()?,
            para_la_pantalla: Some(para_la_pantalla),
            indice: vec![],
            copia: None,
            laminas: HashMap::new(),
            resaltes: vec![],
        })
    }

    /// La punta que mira la pantalla, una sola vez: desde ahí es suya.
    pub fn entregar_timbre(&mut self) -> Option<OwnedFd> {
        self.para_la_pantalla.take().map(OwnedFd::from)
    }

    pub fn medir(&mut self, ancho: i32, alto: i32, ppp: i32) {
        self.lector.medir(marco(ancho, alto, ppp));
    }

    /// Atiende todo lo que haya llegado.
    pub fn recibir(&mut self) {
        // Primero se apaga el timbre: lo que llegue después vuelve a sonar.
        while matches!((&self.timbre).read(&mut [0; 64]), Ok(1..)) {}
        while let Ok(r) = self.respuestas.try_recv() {
            self.lector.recibir(r);
        }
    }

    pub fn cambios(&mut self) -> i32 {
        let c = self.lector.cambios();
        let mut v = 0;
        for (si, cual) in [
            (c.hojas, HOJAS),
            (c.estado, ESTADO),
            (c.aviso, AVISO),
            (c.cuenta, CUENTA),
            (c.espera, ESPERA),
            (c.indice.is_some(), INDICE),
            (c.copia.is_some(), COPIA),
        ] {
            v |= if si { cual } else { 0 };
        }
        if let Some(i) = c.indice {
            self.indice = i;
        }
        if let Some(copia) = c.copia {
            self.copia = copia;
        }
        v
    }

    /// Lo que hay que pintar. Por cada hoja: página, lugar (4), si no se pudo mostrar, número de la
    /// lámina o cero, su lugar (4), lo que mide su mapa (2) y cuántos resaltes lleva; y por cada uno
    /// de ellos, lugar y medidas (4).
    pub fn pintar(&mut self) -> Vec<i32> {
        let mut v = vec![];
        self.laminas.clear();
        self.resaltes.clear();
        for h in self.lector.por_pintar() {
            let e = &h.lugar;
            v.extend([h.pagina as i32, e.x, e.y, e.ancho, e.alto, h.mala as i32]);
            match h.lamina {
                Some(l) => {
                    let (x, y, w, h_) = l.lugar(e);
                    v.extend([l.id as i32, x, y, w, h_, l.mapa.ancho as i32, l.mapa.alto as i32]);
                    self.laminas.insert(h.pagina, l.mapa.clone());
                }
                None => v.extend([0; 7]),
            }
            v.push(h.resaltes.len() as i32);
            for r in h.resaltes {
                v.extend([r.x, r.y, r.mapa.ancho as i32, r.mapa.alto as i32]);
                self.resaltes.push(r.mapa);
            }
        }
        v
    }

    pub fn lamina(&self, pagina: usize) -> Option<Arc<Mapa>> {
        self.laminas.get(&pagina).cloned()
    }

    pub fn resalte(&self, cual: usize) -> Option<&Mapa> {
        self.resaltes.get(cual).map(|m| &**m)
    }

    /// La hoja que está en ese punto, o la más cercana hacia arriba o hacia abajo.
    fn hoja_en(&self, y: f32) -> Option<Encuadre> {
        let lejos = |e: &Encuadre| (e.y as f32 - y).max(y - (e.y + e.alto) as f32).max(0.0);
        let hojas = self.lector.por_pintar();
        hojas.iter().map(|h| h.lugar).min_by(|a, b| lejos(a).total_cmp(&lejos(b)))
    }

    /// Cuántas veces entra la hoja a todo el ancho de la pantalla. Uno: justo.
    pub fn a_lo_ancho(&self, y: f32) -> f32 {
        let a = self.lector.area();
        let util = (a.ancho as i32 - 2 * a.entre_filas()).max(1) as f32;
        self.hoja_en(y).map_or(1.0, |e| e.ancho as f32 / util)
    }

    /// Cambia el zoom alrededor de un punto. En una pantalla chica, más lejos que la hoja entera no
    /// sirve para nada.
    pub fn acercar(&mut self, factor: f32, x: f32, y: f32) {
        let Some(e) = self.hoja_en(y).filter(|_| factor.is_finite() && factor > 0.0) else {
            return;
        };
        let a = self.lector.area();
        let util = |largo: u32| (largo as i32 - 2 * a.entre_filas()).max(1) as f32;
        let entera = (util(a.ancho) / e.ancho as f32).min(util(a.alto) / e.alto as f32);
        let factor = factor.max(entera.min(1.0));
        if factor != 1.0 {
            self.lector.acercar(factor, (x, y));
        }
    }

    /// Un toque: si hay un enlace a otro lugar del documento, va; si es a la web, devuelve a dónde; y si es la
    /// seña de una firma, «firma».
    pub fn tocar(&mut self, x: i32, y: i32) -> Option<String> {
        self.lector.soltar_seleccion();
        match self.lector.enlace_en(x, y).cloned()? {
            Destino::Web(direccion) => Some(direccion),
            // No se confunde con una dirección: esas empiezan con http, https o mailto.
            Destino::Firma => Some("firma".into()),
            d @ Destino::Pagina { .. } => {
                self.lector.seguir_enlace(&d);
                // No hay nada que preguntar.
                Some(String::new())
            }
        }
    }

    /// Lo que se dice en el lugar de la página: qué es, título y detalle, en renglones.
    pub fn aviso(&self) -> String {
        match self.lector.aviso() {
            None => String::new(),
            Some(Aviso::Bienvenida) => "bienvenida".into(),
            Some(Aviso::Clave { mala }) => if *mala { "mala" } else { "clave" }.into(),
            Some(Aviso::Fallo { titulo, detalle }) => format!("fallo\n{titulo}\n{detalle}"),
        }
    }

    /// Un marcador por renglón: el nivel, la página desde uno (o cero si no lleva a ninguna) y el título.
    pub fn indice(&self) -> String {
        let pagina = |m: &Marcador| m.meta.map_or(0, |x| x.pagina + 1);
        self.indice.iter().map(|m| format!("{} {} {}\n", m.nivel, pagina(m), m.titulo)).collect()
    }
}
