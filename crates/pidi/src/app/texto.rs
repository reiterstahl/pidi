//! Seleccionar con el ratón, copiar y buscar. La ventana tiene el texto de las hojas que se ven, así
//! que elegir no espera a nadie; lo que abarca más lo hace el hilo de PDFium.

use super::*;
use crate::buscador;
use pidi_nucleo::Fin;
use pidi_nucleo::texto::{Caja, Destino, Lugar, Texto};
use std::collections::BTreeMap;
use std::ops::Range;

/// Aire alrededor de las letras en el que el ratón ya las toca, en píxeles a 96 ppp.
const AIRE_TEXTO: f32 = 2.0;
/// Hasta cuánto de lo elegido pasa solo al campo de buscar.
const FRASE: usize = 80;

const ELEGIDO: [u8; 3] = [0xA8, 0xCE, 0xFF];
const HALLADO: [u8; 3] = [0xFF, 0xE2, 0x7A];
const HALLADO_ACTUAL: [u8; 3] = [0xFF, 0xA3, 0x5C];
/// Con más que esto conviene pintar la lámina entera de una vez. Pasa al escribir la primera letra de
/// lo que se busca.
const MARCAS_SUELTAS: usize = 60;

/// De a cuánto se elige: con un clic, dos o tres.
#[derive(Clone, Copy, PartialEq)]
pub enum Unidad {
    Letra,
    Palabra,
    Renglon,
}

/// Lo elegido va de donde se empezó a donde está el ratón. Cada punta es una unidad entera, y así una
/// palabra elegida con doble clic nunca queda por la mitad.
struct Seleccion {
    unidad: Unidad,
    ancla: Range<Lugar>,
    punta: Range<Lugar>,
}

impl Seleccion {
    fn rango(&self) -> Range<Lugar> {
        self.ancla.start.min(self.punta.start)..self.ancla.end.max(self.punta.end)
    }
}

struct Busqueda {
    que: String,
    /// La página en la que se empezó.
    origen: usize,
    hallados: BTreeMap<usize, Vec<Range<usize>>>,
    total: usize,
    /// Página y número dentro de ella.
    actual: Option<(usize, usize)>,
    fin: Option<Fin>,
}

#[derive(Default)]
pub struct Letras {
    /// El texto de las hojas que se ven.
    textos: HashMap<usize, Texto>,
    pedidos: Vec<usize>,
    seleccion: Option<Seleccion>,
    /// Se está armando en el otro hilo.
    copiando: bool,
    busqueda: Option<Busqueda>,
    /// Lo último que se buscó, por si se abre el panel otra vez.
    ultima: String,
    /// Con qué número se pidió la última.
    numero: u64,
    /// Lo que hay que llevar a la vista apenas se sepa dónde está.
    por_revelar: Option<(usize, Range<usize>)>,
}

/// Qué pasó al copiar.
pub enum Copia {
    Nada,
    NoSePuede,
    Lista(String),
    EnCamino,
}

impl App {
    /// Se abrió otro documento.
    pub(super) fn olvidar_texto(&mut self) {
        let l = &mut self.letras;
        l.textos.clear();
        l.pedidos.clear();
        (l.seleccion, l.copiando, l.por_revelar) = (None, false, None);
        l.numero += 1;
        if let Some(b) = &mut l.busqueda {
            (b.origen, b.actual, b.fin, b.total) = (0, None, None, 0);
            b.hallados.clear();
        }
    }

    /// Pide el texto que falte de lo que se ve. Nunca antes de mostrar la primera página.
    pub(super) fn pedir_textos(&mut self) {
        let Some(lugar) = self.doc.as_ref().and_then(|d| d.lugar.as_ref()) else { return };
        if self.barra.is_none() {
            return;
        }
        let l = &mut self.letras;
        let revelar = l.por_revelar.iter().map(|r| r.0);
        let faltan: Vec<usize> = revelar
            .chain(lugar.puestos.iter().map(|p| p.pagina))
            .filter(|p| !l.textos.contains_key(p))
            .collect();
        if faltan != l.pedidos {
            l.pedidos.clone_from(&faltan);
            self.trabajador.textos(faltan);
        }
    }

    /// Solo queda en memoria el texto de lo que está cerca.
    pub(super) fn soltar_textos(&mut self) {
        let Some(m) = &self.mostrado else { return self.letras.textos.clear() };
        let revelar = self.letras.por_revelar.as_ref().map(|r| r.0);
        self.letras
            .textos
            .retain(|n, _| revelar == Some(*n) || m.lugar.puestos.iter().any(|p| p.pagina == *n));
    }

    pub(super) fn llego_texto(&mut self, pagina: usize, texto: Texto) {
        self.letras.pedidos.retain(|p| *p != pagina);
        self.letras.textos.insert(pagina, texto);
        self.revelar();
        if self.letras.seleccion.is_some() || self.letras.busqueda.is_some() {
            self.repintar_hojas();
        }
    }

    // --- Seleccionar -----------------------------------------------------------------------------

    /// La hoja más cercana a un punto de la ventana, y el punto en ella.
    pub(super) fn en_hoja(&self, x: i32, y: i32) -> Option<(usize, (f32, f32))> {
        let m = self.mostrado.as_ref().filter(|m| m.apertura == self.apertura)?;
        let y = y - self.arriba();
        let lejos = |e: &Encuadre| {
            let dx = (e.x - x).max(x - e.x - e.ancho).max(0) as i64;
            let dy = (e.y - y).max(y - e.y - e.alto).max(0) as i64;
            dx * dx + dy * dy
        };
        let p = m.lugar.puestos.iter().min_by_key(|p| lejos(&p.lugar))?;
        let e = &p.lugar;
        Some((p.pagina, ((x - e.x) as f32 / e.escala, (y - e.y) as f32 / e.escala)))
    }

    /// Si el ratón está sobre texto que se puede elegir.
    pub fn sobre_texto(&self, x: i32, y: i32) -> bool {
        let Some((pagina, p)) = self.en_hoja(x, y).filter(|_| self.en_la_pagina(y)) else {
            return false;
        };
        let escala = self.mostrado.as_ref().map_or(1.0, |m| m.lugar.encuadre.escala);
        let aire = AIRE_TEXTO * self.area.ppp as f32 / 96.0 / escala;
        self.letras.textos.get(&pagina).is_some_and(|t| t.hay_en(p, aire))
    }

    /// A dónde lleva lo que hay en ese punto, si es un enlace.
    pub fn enlace_en(&self, x: i32, y: i32) -> Option<&Destino> {
        // Mientras se coloca la firma, un clic es para la firma.
        if self.firmando() || !self.en_la_pagina(y) {
            return None;
        }
        let (pagina, p) = self.en_hoja(x, y)?;
        self.letras.textos.get(&pagina)?.enlace_en(p)
    }

    /// Va a otro lugar del documento.
    pub fn seguir_enlace(&mut self, numero: usize, hoja: (f32, f32), arriba: Option<f32>) {
        /// Un poco de lo que hay antes, para ubicarse.
        const AIRE: i32 = 16;
        match arriba {
            Some(y) => {
                let c = Caja { x0: 0.0, y0: y, x1: hoja.0, y1: y };
                let aire = self.en_pixeles(AIRE);
                self.llevar_a(numero, hoja, &c, aire);
            }
            None => self.ir_a(numero, Posicion::Inicio),
        }
    }

    /// Lo que hay que elegir en ese punto.
    fn unidad_en(&self, unidad: Unidad, x: i32, y: i32) -> Option<Range<Lugar>> {
        let (pagina, p) = self.en_hoja(x, y)?;
        let t = self.letras.textos.get(&pagina)?;
        let r = match unidad {
            Unidad::Letra => t.lugar_en(p).map(|i| i..i),
            Unidad::Palabra => t.palabra_en(p),
            Unidad::Renglon => t.renglon_en(p),
        }?;
        Some((pagina, r.start)..(pagina, r.end))
    }

    /// Empieza a elegir, o con `extender` cambia hasta dónde. Devuelve si ahí se puede.
    pub fn empezar_seleccion(&mut self, x: i32, y: i32, unidad: Unidad, extender: bool) -> bool {
        if extender && self.letras.seleccion.is_some() {
            self.seguir_seleccion(x, y);
            return true;
        }
        let Some(r) = self.unidad_en(unidad, x, y) else { return false };
        self.letras.seleccion = Some(Seleccion { unidad, ancla: r.clone(), punta: r });
        self.repintar_hojas();
        true
    }

    pub fn seguir_seleccion(&mut self, x: i32, y: i32) {
        let Some(unidad) = self.letras.seleccion.as_ref().map(|s| s.unidad) else { return };
        let Some(r) = self.unidad_en(unidad, x, y) else { return };
        if let Some(s) = &mut self.letras.seleccion
            && s.punta != r
        {
            s.punta = r;
            self.repintar_hojas();
        }
    }

    /// Con el ratón fuera de la página mientras elige, la página lo sigue. Devuelve si está afuera.
    pub fn perseguir(&mut self, x: i32, y: i32) -> bool {
        let (arriba, abajo) = (self.arriba(), self.arriba() + self.area.alto as i32);
        let fuera = if y < arriba { y - arriba } else { (y - abajo).max(0) };
        if fuera != 0 {
            let paso = 1 + fuera.abs().min(200) / 6;
            self.mover(0, -fuera.signum() * paso);
        }
        self.seguir_seleccion(x, y);
        fuera != 0
    }

    pub fn hay_seleccion(&self) -> bool {
        self.letras.seleccion.as_ref().is_some_and(|s| !s.rango().is_empty())
    }

    /// Devuelve si había algo elegido.
    pub fn soltar_seleccion(&mut self) -> bool {
        let habia = self.hay_seleccion();
        self.letras.seleccion = None;
        if habia {
            self.repintar_hojas();
        }
        habia
    }

    pub(super) fn seleccionar_todo(&mut self) {
        if self.doc.as_ref().is_some_and(|d| d.paginas > 0) {
            let (inicio, fin) = ((0, 0), (usize::MAX, usize::MAX));
            self.letras.seleccion =
                Some(Seleccion { unidad: Unidad::Letra, ancla: inicio..inicio, punta: fin..fin });
            self.repintar_hojas();
        }
    }

    pub fn copiar(&mut self) -> Copia {
        let Some(r) = self.letras.seleccion.as_ref().map(Seleccion::rango) else {
            return Copia::Nada;
        };
        let Some(d) = self.doc.as_ref().filter(|_| !r.is_empty()) else { return Copia::Nada };
        if !d.copiable {
            return Copia::NoSePuede;
        }
        if r.start.0 == r.end.0
            && let Some(t) = self.letras.textos.get(&r.start.0)
        {
            return Copia::Lista(t.copiar(r.start.1..r.end.1));
        }
        self.letras.copiando = true;
        self.trabajador.copiar(r);
        Copia::EnCamino
    }

    /// Si falta que llegue lo que se mandó a copiar.
    pub fn copiando(&self) -> bool {
        self.letras.copiando
    }

    /// Llegó lo que se mandó a copiar. Devuelve si es de este documento.
    pub fn llego_copia(&mut self, turno: u64) -> bool {
        turno >= self.apertura && std::mem::take(&mut self.letras.copiando)
    }

    // --- Buscar ----------------------------------------------------------------------------------

    /// Con qué empieza el panel: lo elegido, que es casi siempre lo que se quiere buscar, o lo
    /// último que se buscó.
    pub fn para_buscar(&self) -> String {
        self.frase_elegida().unwrap_or_else(|| self.letras.ultima.clone())
    }

    fn frase_elegida(&self) -> Option<String> {
        let r = self.letras.seleccion.as_ref()?.rango();
        let t = self.letras.textos.get(&r.start.0).filter(|_| r.start.0 == r.end.0)?;
        let s = t.copiar(r.start.1..r.end.1);
        let s = s.trim();
        (!s.is_empty() && s.chars().count() <= FRASE && !s.contains('\n')).then(|| s.into())
    }

    /// Busca eso desde la página que se está viendo.
    pub fn buscar(&mut self, que: String) {
        let Some(d) = self.doc.as_ref().filter(|d| d.paginas > 0) else { return };
        let origen = match &self.letras.busqueda {
            Some(b) if b.que == que && !que.is_empty() => return,
            // Mientras se escribe, siempre desde el mismo lugar.
            Some(b) if !b.que.is_empty() => b.origen,
            _ => d.pagina,
        };
        self.letras.busqueda = Some(Busqueda {
            que,
            origen,
            hallados: BTreeMap::new(),
            total: 0,
            actual: None,
            fin: None,
        });
        self.mandar_a_buscar();
        self.repintar_hojas();
    }

    pub(super) fn repetir_busqueda(&mut self) {
        if self.letras.busqueda.is_some() {
            self.mandar_a_buscar();
        }
    }

    fn mandar_a_buscar(&mut self) {
        let l = &mut self.letras;
        l.numero += 1;
        l.por_revelar = None;
        match &l.busqueda {
            Some(b) if !b.que.trim().is_empty() => {
                self.trabajador.buscar(l.numero, &b.que, b.origen)
            }
            _ => self.trabajador.dejar_de_buscar(),
        }
        self.contar();
    }

    pub fn dejar_de_buscar(&mut self) {
        if let Some(b) = self.letras.busqueda.take() {
            self.letras.ultima = b.que;
            self.mandar_a_buscar();
            self.repintar_hojas();
        }
    }

    pub(super) fn hallar(
        &mut self,
        numero: u64,
        pagina: usize,
        letras: Vec<Range<usize>>,
        fin: Option<Fin>,
    ) {
        if numero != self.letras.numero {
            return;
        }
        let Some(b) = &mut self.letras.busqueda else { return };
        b.fin = fin;
        if !letras.is_empty() {
            b.total += letras.len();
            b.hallados.insert(pagina, letras);
            if b.actual.is_none() {
                self.ir_al_hallazgo((pagina, 0));
            }
            self.repintar_hojas();
        }
        self.contar();
    }

    /// Va al resultado siguiente o al anterior, y al llegar al último sigue por el primero.
    pub fn otro_hallazgo(&mut self, adelante: bool) {
        let Some(b) = &self.letras.busqueda else { return };
        let Some((p, i)) = b.actual else { return };
        let ultimo = |(p, v): (&usize, &Vec<_>)| (*p, v.len() - 1);
        let nuevo = if adelante {
            if i + 1 < b.hallados[&p].len() {
                Some((p, i + 1))
            } else {
                b.hallados.range(p + 1..).chain(&b.hallados).next().map(|(p, _)| (*p, 0))
            }
        } else if i > 0 {
            Some((p, i - 1))
        } else {
            b.hallados.range(..p).next_back().or(b.hallados.last_key_value()).map(ultimo)
        };
        if let Some(n) = nuevo {
            self.ir_al_hallazgo(n);
            self.contar();
            self.repintar_hojas();
        }
    }

    fn ir_al_hallazgo(&mut self, (pagina, i): (usize, usize)) {
        let l = &mut self.letras;
        if let Some(b) = &mut l.busqueda {
            b.actual = Some((pagina, i));
            l.por_revelar = Some((pagina, b.hallados[&pagina][i].clone()));
            self.pedir_textos();
            self.revelar();
        }
    }

    fn contar(&self) {
        let cuenta = match &self.letras.busqueda {
            Some(b) if !b.que.trim().is_empty() => match (b.actual, b.fin) {
                (Some((p, i)), _) => {
                    let antes: usize = b.hallados.range(..p).map(|(_, v)| v.len()).sum();
                    let mas = b.fin.is_some_and(|f| !f.entera);
                    textos::hallazgo(antes + i + 1, b.total, mas)
                }
                (None, None) => textos::buscando().into(),
                (None, Some(Fin { hay_texto: true, .. })) => textos::sin_resultados().into(),
                (None, Some(_)) => textos::sin_texto().into(),
            },
            _ => String::new(),
        };
        buscador::decir(self.hwnd, &cuenta);
    }

    /// Lleva a la vista lo que se encontró, si no lo está ya.
    fn revelar(&mut self) {
        let Some((pagina, rango)) = self.letras.por_revelar.clone() else { return };
        let Some(t) = self.letras.textos.get(&pagina) else { return };
        let (caja, hoja) = (t.cajas(rango).first().copied(), t.hoja);
        self.letras.por_revelar = None;
        let Some(c) = caja else { return self.ir_a(pagina, Posicion::Inicio) };
        let area = self.area;
        let Some(d) = self.doc.as_ref().filter(|d| d.lugar.is_some()) else { return };
        let a_la_vista = |l: &Disposicion| {
            let Some(q) = l.puestos.iter().find(|q| q.pagina == pagina) else { return false };
            let r = en_ventana(&c, &q.lugar);
            // El panel tapa un poco de arriba.
            let aire = buscador::ALTO * area.ppp as i32 / 96;
            r.left >= 0
                && r.right <= area.ancho as i32
                && r.top >= aire
                && r.bottom <= area.alto as i32
        };
        // Una hoja que entra completa no se puede correr.
        if d.lugar.as_ref().is_some_and(a_la_vista) {
            return;
        }
        // A un tercio de la ventana, con lo que sigue a la vista.
        self.llevar_a(pagina, hoja, &c, area.alto as i32 / 3);
    }

    /// Pone ese lugar de la página a esa distancia del borde de arriba.
    fn llevar_a(&mut self, pagina: usize, hoja: (f32, f32), c: &Caja, desde: i32) {
        let (area, p) = (self.area, self.gustos.presentacion);
        let Some(d) = self.doc.as_ref().filter(|d| d.lugar.is_some()) else { return };
        let mut medida = |n: usize| d.hojas.get(&n).copied().or(Some(hoja));
        let fila = p.fila(pagina);
        let inicio = Posicion::Inicio;
        let lugar = disponer(p, d.paginas, d.ajuste, fila, inicio, area, &mut medida);
        let Some(l) = lugar else { return };
        let Some(q) = l.puestos.iter().find(|q| q.pagina == pagina) else { return };
        let (e, r) = (l.encuadre, en_ventana(c, &q.lugar));
        let y = e.y + desde - r.top;
        let x = if e.ancho > area.ancho as i32 {
            e.x + area.ancho as i32 / 2 - (r.left + r.right) / 2
        } else {
            e.x
        };
        let cambia = d.pagina != pagina;
        self.frenar();
        if let Some(d) = &mut self.doc {
            d.hojas.entry(pagina).or_insert(hoja);
            d.pagina = pagina;
        }
        if cambia {
            self.avisar(None);
            self.esperar();
        }
        self.mirar(Posicion::En(x as f32, y as f32));
    }

    // --- Pintar ----------------------------------------------------------------------------------

    /// Los pedazos resaltados de una lámina, para pintar antes que ella. Lo primero tapa a lo que
    /// sigue.
    pub(super) fn resaltados(&self, l: &Lamina, puesto: &Encuadre) -> Vec<Lamina> {
        let mut marcas = self.marcas(l.pieza.pagina);
        let (w, h) = (self.area.ancho as i32, self.area.alto as i32);
        marcas.retain(|(c, _)| {
            let r = en_ventana(c, puesto);
            r.right > 0 && r.bottom > 0 && r.left < w && r.top < h
        });
        let recortes = marcas.iter().filter_map(|(c, color)| Some((recorte(l, c)?, *color)));
        if marcas.len() <= MARCAS_SUELTAS {
            return recortes
                .map(|(r, color)| {
                    let mut suelta = cortar(l, r);
                    tenir(&mut suelta, r, color);
                    suelta
                })
                .collect();
        }
        let mut entera = cortar(l, (l.pieza.x, l.pieza.y, l.pieza.ancho, l.pieza.alto));
        let mut hechos: Vec<Recorte> = vec![];
        for (r, color) in recortes {
            // Lo elegido y el resultado actual van primero, y no se tiñen dos veces.
            if !hechos.contains(&r) {
                tenir(&mut entera, r, color);
                if hechos.len() < MARCAS_SUELTAS {
                    hechos.push(r);
                }
            }
        }
        vec![entera]
    }

    fn marcas(&self, pagina: usize) -> Vec<(Caja, [u8; 3])> {
        let l = &self.letras;
        let Some(t) = l.textos.get(&pagina) else { return vec![] };
        let mut v = vec![];
        let mut marcar = |r: Range<usize>, color| {
            v.extend(t.cajas(r).into_iter().map(|c| (c, color)));
        };
        if let Some(r) = l.seleccion.as_ref().map(Seleccion::rango)
            && (r.start.0..=r.end.0).contains(&pagina)
        {
            let desde = if pagina == r.start.0 { r.start.1 } else { 0 };
            let hasta = if pagina == r.end.0 { r.end.1 } else { t.largo() };
            marcar(desde..hasta, ELEGIDO);
        }
        if let Some(b) = &l.busqueda
            && let Some(hallados) = b.hallados.get(&pagina)
        {
            let actual = b.actual.filter(|a| a.0 == pagina).map(|a| a.1);
            if let Some(r) = actual.and_then(|i| hallados.get(i)) {
                marcar(r.clone(), HALLADO_ACTUAL);
            }
            hallados.iter().for_each(|r| marcar(r.clone(), HALLADO));
        }
        v
    }
}

/// De puntos de una hoja a píxeles de la ventana, sin contar la barra.
pub(super) fn en_ventana(c: &Caja, e: &Encuadre) -> RECT {
    let px = |v: f32| (v * e.escala).round() as i32;
    RECT {
        left: e.x + px(c.x0),
        top: e.y + px(c.y0),
        right: e.x + px(c.x1),
        bottom: e.y + px(c.y1),
    }
}

/// Un rectángulo de una página, en píxeles: esquina, ancho y alto.
type Recorte = (i32, i32, i32, i32);

/// Lo que ocupa una caja en una lámina, si se ve.
fn recorte(l: &Lamina, c: &Caja) -> Option<Recorte> {
    let px = |v: f32| (v * l.pieza.escala).round() as i32;
    let (x0, y0) = (px(c.x0).max(l.pieza.x), px(c.y0).max(l.pieza.y));
    let x1 = px(c.x1).max(px(c.x0) + 1).min(l.pieza.x + l.pieza.ancho);
    let y1 = px(c.y1).max(px(c.y0) + 1).min(l.pieza.y + l.pieza.alto);
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1 - x0, y1 - y0))
}

/// Una copia de ese pedazo de una lámina.
fn cortar(l: &Lamina, (x, y, ancho, alto): Recorte) -> Lamina {
    let (w, h) = (ancho as usize, alto as usize);
    let (dx, dy) = ((x - l.pieza.x) as usize, (y - l.pieza.y) as usize);
    let mut pixeles = Vec::with_capacity(w * h * 4);
    for fila in dy..dy + h {
        let desde = (fila * l.mapa.ancho + dx) * 4;
        pixeles.extend_from_slice(&l.mapa.pixeles[desde..desde + w * 4]);
    }
    let mapa = Mapa { x, y, ancho: w, alto: h, pixeles };
    Lamina { apertura: l.apertura, pieza: Pieza { x, y, ancho, alto, ..l.pieza }, mapa }
}

/// Le pone color a ese rectángulo. El papel lo toma y la tinta sigue oscura; sobre un fondo negro
/// también se nota.
fn tenir(l: &mut Lamina, (x, y, ancho, alto): Recorte, color: [u8; 3]) {
    // BGRX, como los pedazos.
    let tabla = [color[2], color[1], color[0]].map(|c| {
        let (c, piso) = (c as u32, c as u32 / 4);
        std::array::from_fn::<u8, 256, _>(|v| (piso + v as u32 * (c - piso) / 255) as u8)
    });
    let (dx, dy) = ((x - l.pieza.x) as usize, (y - l.pieza.y) as usize);
    for fila in dy..dy + alto as usize {
        let desde = (fila * l.mapa.ancho + dx) * 4;
        for p in l.mapa.pixeles[desde..desde + ancho as usize * 4].as_chunks_mut::<4>().0 {
            for (v, t) in p.iter_mut().zip(&tabla) {
                *v = t[*v as usize];
            }
        }
    }
}
