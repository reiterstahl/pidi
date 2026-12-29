//! Lo que se está leyendo y cómo responde a cada acción, sin saber nada de ventanas. Lo usan las
//! versiones para macOS y Android. No espera nunca a PDFium.
//!
//! Los puntos se cuentan en píxeles desde la esquina del lugar de la página: la ventana ya descontó
//! lo que ocupan la barra, la franja y el índice. Después de cada acción, `cambios` dice qué hay que
//! volver a mostrar.

use crate::complemento::Edicion;
use crate::formato::Copiado;
use crate::indice::{Marcador, Meta};
use crate::texto::Destino;
use crate::vista::{
    self, Ajuste, Area, Disposicion, Encuadre, Pieza, Posicion, Presentacion, disponer, faltantes,
};
use crate::{Apertura, Fallo, Mapa, Pedido, Respuesta, Trabajador, textos};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

mod letras;
pub use letras::{Resalte, Unidad};

/// Después de este rato sin respuesta, la página anterior deja de mostrarse.
pub const ESPERA: Duration = Duration::from_millis(150);
/// Cuánto baja una flecha, en píxeles a 96 ppp.
const LINEA: i32 = 48;
/// Dos tamaños que a la vista son el mismo.
const CASI: f32 = 0.01;
/// Al deslizarse, en cuántos segundos se recorren dos tercios de lo que falta.
const FRENADO: f32 = 0.055;
/// Más lejos que esto se salta: pasar volando por muchas hojas marea.
const FILAS_DESLIZADAS: usize = 6;
/// Cuánto hay que empujar contra el borde para pasar de hoja, y la pausa entre una y otra.
const EMPUJE: f32 = 60.0;
const PAUSA: Duration = Duration::from_millis(120);
/// El índice, a 96 ppp y como parte del ancho que haya.
const ANCHO_DEL_INDICE: u32 = 264;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gustos {
    pub presentacion: Presentacion,
    /// Moverse deslizándose, en vez de a saltos.
    pub suave: bool,
    /// Si el documento trae un índice, se ve al lado de la página.
    pub marcadores: bool,
    /// Con qué tamaño se abre un documento.
    pub ajuste: Ajuste,
}

/// Lo que hay para la página y para lo que va a su alrededor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marco {
    pub area: Area,
    /// Lo que ocupa la franja de la firma cuando el documento trae una.
    pub franja: u32,
}

impl Marco {
    fn indice(&self) -> u32 {
        (ANCHO_DEL_INDICE * self.area.ppp / 96).min(self.area.ancho * 2 / 5)
    }
}

/// Qué cambió desde la última vez que se preguntó.
#[derive(Default)]
pub struct Cambios {
    /// Lo que se ve de las hojas.
    pub hojas: bool,
    /// La página, el zoom, el título, la franja o lo que ocupa el índice.
    pub estado: bool,
    pub aviso: bool,
    pub cuenta: bool,
    /// Se empezó a esperar: hay que llamar a `espera_cumplida` después de `ESPERA`.
    pub espera: bool,
    pub indice: Option<Vec<Marcador>>,
    /// Lo que se mandó a copiar. `None` adentro si es demasiado.
    pub copia: Option<Option<Copiado>>,
}

/// Lo que se dice en el lugar de la página.
#[derive(Clone, Debug, PartialEq)]
pub enum Aviso {
    Bienvenida,
    /// `mala` si la que se dio no lo abrió.
    Clave {
        mala: bool,
    },
    Fallo {
        titulo: String,
        detalle: String,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estado {
    /// Desde uno. Cero si no hay documento.
    pub pagina: usize,
    pub paginas: usize,
    pub hay_mas: bool,
    /// En tanto por ciento.
    pub zoom: Option<u32>,
    pub al_ancho: bool,
    pub entera: bool,
    /// Si el documento trae un índice, y si se está mostrando.
    pub indice: Option<bool>,
    pub firmado: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Paso {
    Anterior,
    Siguiente,
    Primera,
    Ultima,
    Subir,
    Bajar,
    Izquierda,
    Derecha,
    PantallaArriba,
    PantallaAbajo,
    Acercar,
    Alejar,
    TamanoReal,
    Ancho,
    Pagina,
}

struct Abierto {
    apertura: Apertura,
    nombre: String,
    /// Cero mientras no se sepa.
    paginas: usize,
    pagina: usize,
    imprimible: bool,
    copiable: bool,
    edicion: Edicion,
    ajuste: Ajuste,
    /// Tamaño de las páginas que ya se conocen.
    hojas: HashMap<usize, (f32, f32)>,
    /// Las que PDFium no pudo mostrar.
    malas: HashSet<usize>,
    /// Dónde va cada hoja. `None` si todavía no se sabe cuánto mide la que se pidió.
    lugar: Option<Disposicion>,
}

/// Un pedazo de página ya dibujado.
pub struct Lamina {
    /// No se repite: con otro número, es otro dibujo.
    pub id: u64,
    /// De qué apertura es: el documento anterior se sigue viendo hasta que llega el nuevo.
    apertura: u64,
    pieza: Pieza,
    pub mapa: Arc<Mapa>,
}

impl Lamina {
    /// Dónde va con ese encuadre de su página: esquina, ancho y alto. Con otro zoom, es un adelanto
    /// estirado hasta que llegue el dibujo nuevo.
    pub fn lugar(&self, e: &Encuadre) -> (i32, i32, i32, i32) {
        let k = e.escala / self.pieza.escala;
        let a = |v: i32| if k == 1.0 { v } else { (v as f32 * k).round() as i32 };
        let p = &self.pieza;
        (e.x + a(p.x), e.y + a(p.y), a(p.ancho).max(1), a(p.alto).max(1))
    }
}

/// Una hoja a la vista.
pub struct Hojeada<'a> {
    pub pagina: usize,
    pub lugar: Encuadre,
    /// PDFium no la pudo mostrar.
    pub mala: bool,
    pub lamina: Option<&'a Lamina>,
    /// Van encima, y el primero tapa a los que siguen.
    pub resaltes: Vec<Resalte>,
}

/// Lo que hay en la pantalla.
struct Mostrado {
    apertura: u64,
    lugar: Disposicion,
}

/// Qué se imprimiría.
#[derive(Clone)]
pub struct ParaImprimir {
    pub documento: Apertura,
    pub edicion: Edicion,
    pub nombre: String,
}

pub struct Lector {
    trabajador: Trabajador,
    gustos: Gustos,
    marco: Marco,
    /// Lo que queda para la página.
    area: Area,
    firmado: bool,
    con_indice: bool,
    /// Se fue a un marcador: es el que se lee hasta que la persona se mueva. Con la página y la
    /// altura en que quedó, cuando se sepan.
    en_marcador: Option<Option<(usize, i32)>>,
    doc: Option<Abierto>,
    /// El que espera su contraseña.
    cerrado: Option<Apertura>,
    aviso: Option<Aviso>,
    letras: letras::Letras,
    laminas: Vec<Lamina>,
    /// Cuántas se recibieron.
    recibidas: u64,
    mostrado: Option<Mostrado>,
    /// Lo pedido todavía no está: mientras tanto se sigue viendo lo de antes.
    esperando: Option<Instant>,
    /// El último pedido fue solo por lo que se ve.
    falta_alrededor: bool,
    /// La ventana ya está a la vista: recién entonces importa lo que no sea la página.
    a_la_vista: bool,
    /// Turno del último pedido y de la última apertura.
    turno: u64,
    apertura: u64,
    empuje: f32,
    ultimo_paso: Instant,
    /// Píxeles que faltan por deslizarse, y la fila a la que se va, si se pidió una.
    pendiente: f32,
    destino: Option<usize>,
    reloj: Instant,
    cambios: Cambios,
}

pub fn nombre_de(ruta: &Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}

fn primer_pedido(marco: Marco, gustos: &Gustos) -> Pedido {
    Pedido {
        pagina: 0,
        presentacion: gustos.presentacion,
        ajuste: gustos.ajuste,
        posicion: Posicion::Inicio,
        area: marco.area,
        franja: marco.franja,
        indice: if gustos.marcadores { marco.indice() } else { 0 },
        tengo: vec![],
        // Lo de alrededor se pide después de mostrar la página.
        alrededor: false,
    }
}

impl Lector {
    pub fn nuevo(trabajador: Trabajador, marco: Marco, gustos: Gustos) -> Self {
        Self {
            trabajador,
            gustos,
            marco,
            area: marco.area,
            firmado: false,
            con_indice: false,
            en_marcador: None,
            doc: None,
            cerrado: None,
            aviso: None,
            letras: Default::default(),
            laminas: vec![],
            recibidas: 0,
            mostrado: None,
            esperando: None,
            falta_alrededor: false,
            a_la_vista: false,
            turno: 0,
            apertura: 0,
            empuje: 0.0,
            ultimo_paso: Instant::now(),
            pendiente: 0.0,
            destino: None,
            reloj: Instant::now(),
            cambios: Cambios::default(),
        }
    }

    /// Lo que cambió. La próxima vez empieza de cero.
    pub fn cambios(&mut self) -> Cambios {
        std::mem::take(&mut self.cambios)
    }

    // --- Abrir -----------------------------------------------------------------------------------

    pub fn abrir(&mut self, ruta: PathBuf) {
        // Absoluta: la carpeta de trabajo puede cambiar.
        self.abrir_con(std::path::absolute(&ruta).unwrap_or(ruta).into());
    }

    /// Uno que ya está abierto. Del nombre solo se usa lo que se muestra.
    pub fn abrir_archivo(&mut self, nombre: String, archivo: File) {
        let archivo = Some(Arc::new(archivo));
        self.abrir_con(Apertura { ruta: nombre.into(), clave: None, archivo });
    }

    fn abrir_con(&mut self, a: Apertura) {
        let turno = self.trabajador.abrir(a.clone(), primer_pedido(self.marco, &self.gustos));
        (self.turno, self.apertura) = (turno, turno);
        self.frenar();
        self.firmado = false;
        self.olvidar_texto();
        self.cerrado = None;
        self.doc = Some(Abierto {
            nombre: nombre_de(&a.ruta),
            apertura: a,
            paginas: 0,
            pagina: 0,
            imprimible: false,
            copiable: false,
            edicion: Edicion::default(),
            ajuste: self.gustos.ajuste,
            hojas: HashMap::new(),
            malas: HashSet::new(),
            lugar: None,
        });
        self.falta_alrededor = true;
        self.esperar();
        self.hacer_area();
    }

    /// Prueba otra vez con el que pidió contraseña.
    pub fn entrar(&mut self, clave: String) {
        if let Some(a) = self.cerrado.take() {
            self.abrir_con(Apertura { clave: Some(clave), ..a });
        }
    }

    pub fn dar_bienvenida(&mut self) {
        self.avisar(Some(Aviso::Bienvenida));
    }

    pub fn en_bienvenida(&self) -> bool {
        self.aviso == Some(Aviso::Bienvenida)
    }

    pub fn aviso(&self) -> Option<&Aviso> {
        self.aviso.as_ref()
    }

    pub fn nombre(&self) -> Option<&str> {
        let cerrado = || self.cerrado.as_ref()?.ruta.file_name()?.to_str();
        self.doc.as_ref().map(|d| &*d.nombre).or_else(cerrado)
    }

    /// Hay un documento, y ya se sabe cuántas páginas tiene.
    pub fn hay_documento(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.paginas > 0)
    }

    /// `Err` si quien lo hizo no lo permite.
    pub fn para_imprimir(&self) -> Option<Result<ParaImprimir, ()>> {
        let d = self.doc.as_ref().filter(|d| d.paginas > 0)?;
        let (documento, edicion) = (d.apertura.clone(), d.edicion);
        let que = ParaImprimir { documento, edicion, nombre: d.nombre.clone() };
        Some(if d.imprimible { Ok(que) } else { Err(()) })
    }

    // --- El lugar --------------------------------------------------------------------------------

    /// Cuánto le quitan a la página el índice, a la izquierda, y la franja, arriba.
    pub fn bordes(&self) -> (u32, u32) {
        let a = self.marco.area;
        (a.ancho - self.area.ancho, a.alto - self.area.alto)
    }

    pub fn area(&self) -> Area {
        self.area
    }

    fn se_ve_el_indice(&self) -> bool {
        self.con_indice && self.gustos.marcadores
    }

    fn hacer_area(&mut self) {
        let a = self.marco.area.sin_franja(if self.firmado { self.marco.franja } else { 0 });
        self.area = if self.se_ve_el_indice() { a.sin_costado(self.marco.indice()) } else { a };
        self.cambios.estado = true;
    }

    /// La ventana cambió de tamaño o de pantalla.
    pub fn medir(&mut self, marco: Marco) {
        if marco != self.marco && marco.area.ancho > 0 && marco.area.alto > 0 {
            self.marco = marco;
            self.hacer_lugar();
        }
    }

    /// Cambió lo que queda para la página.
    fn hacer_lugar(&mut self) {
        self.frenar();
        let area = self.area;
        self.hacer_area();
        let Some(d) = &self.doc else { return self.cambios.aviso = true };
        // Se conserva la parte de la página que se estaba leyendo.
        let posicion = match &d.lugar {
            Some(antes) => {
                let e = antes.encuadre;
                let ahora = self.disponer(d, d.ajuste, Posicion::Inicio);
                let k = ahora.map_or(1.0, |l| l.encuadre.escala / e.escala);
                e.seguir(k, area, self.area)
            }
            None => Posicion::Inicio,
        };
        self.mirar(posicion);
    }

    fn disponer(&self, d: &Abierto, ajuste: Ajuste, posicion: Posicion) -> Option<Disposicion> {
        let p = self.gustos.presentacion;
        let mut hoja = |n: usize| d.hojas.get(&n).copied();
        disponer(p, d.paginas, ajuste, p.fila(d.pagina), posicion, self.area, &mut hoja)
    }

    // --- Mostrar ---------------------------------------------------------------------------------

    fn esperar(&mut self) {
        self.esperando = Some(Instant::now());
        self.cambios.espera = true;
    }

    /// Pasó el rato: mejor nada que una página que ya no corresponde.
    pub fn espera_cumplida(&mut self) {
        if self.esperando.is_some_and(|desde| desde.elapsed() >= ESPERA) {
            self.mostrar();
        }
    }

    /// Lleva a la pantalla lo que se pidió, aunque falte dibujar una parte.
    fn mostrar(&mut self) {
        self.esperando = None;
        let lugar = self.doc.as_ref().and_then(|d| d.lugar.clone());
        self.mostrado = lugar.map(|lugar| Mostrado { apertura: self.apertura, lugar });
        // Solo queda en memoria lo que se ve y lo que está cerca.
        match &self.mostrado {
            Some(m) => self.laminas.retain(|l| {
                l.apertura == m.apertura
                    && m.lugar.puestos.iter().any(|p| p.pagina == l.pieza.pagina)
            }),
            None => self.laminas.clear(),
        }
        self.soltar_textos();
        self.pedir_textos();
        self.cambios.hojas = true;
    }

    /// La ventana ya se ve: se puede pedir lo que no hacía falta para la primera página.
    pub fn ya_se_ve(&mut self) {
        self.a_la_vista = true;
        self.pedir_textos();
    }

    pub fn hay_pagina(&self) -> bool {
        self.mostrado.is_some()
    }

    /// Lo ya dibujado del documento actual. Una página que falló cuenta como dibujada.
    fn tengo(&self) -> Vec<Pieza> {
        let Some(d) = &self.doc else { return vec![] };
        let hechas = self.laminas.iter().filter(|l| l.apertura == self.apertura).map(|l| l.pieza);
        let puestos = d.lugar.iter().flat_map(|l| &l.puestos);
        let malas = puestos.filter(|p| d.malas.contains(&p.pagina)).map(|p| Pieza {
            pagina: p.pagina,
            escala: p.lugar.escala,
            x: 0,
            y: 0,
            ancho: p.lugar.ancho,
            alto: p.lugar.alto,
        });
        hechas.chain(malas).collect()
    }

    /// Si todo lo que se tiene que ver ya está dibujado.
    pub fn lista(&self) -> bool {
        let lugar = self.doc.as_ref().and_then(|d| d.lugar.as_ref());
        lugar.is_some_and(|l| faltantes(l, self.area, &self.tengo()).0.is_empty())
    }

    /// Las hojas que hay que pintar, de arriba a abajo.
    pub fn por_pintar(&self) -> Vec<Hojeada<'_>> {
        let Some(m) = &self.mostrado else { return vec![] };
        let actual = m.apertura == self.apertura;
        let una = |p: &vista::Puesto| {
            let suya = |l: &&Lamina| l.apertura == m.apertura && l.pieza.pagina == p.pagina;
            let lamina = self.laminas.iter().find(suya);
            let malas = self.doc.as_ref().filter(|_| actual).map(|d| &d.malas);
            Hojeada {
                pagina: p.pagina,
                lugar: p.lugar,
                mala: malas.is_some_and(|m| m.contains(&p.pagina)),
                lamina,
                // Con otro zoom, las marcas esperan al dibujo que les corresponde.
                resaltes: lamina
                    .filter(|l| actual && l.pieza.escala == p.lugar.escala)
                    .map_or(vec![], |l| self.resaltes(l, &p.lugar)),
            }
        };
        m.lugar.puestos.iter().map(una).collect()
    }

    /// Muestra la página actual en esa posición. Lo que falte dibujar llega enseguida.
    fn mirar(&mut self, posicion: Posicion) {
        let Some(d) = &self.doc else { return };
        let lugar = self.disponer(d, d.ajuste, posicion);
        // Con la posición ya corregida, de los dos lados sale lo mismo.
        let posicion = match &lugar {
            Some(l) => Posicion::En(l.encuadre.x as f32, l.encuadre.y as f32),
            None => posicion,
        };
        if let Some(d) = &mut self.doc {
            d.lugar = lugar;
        }
        self.pedir(posicion);
        if self.esperando.is_none() || self.lista() {
            self.mostrar();
        }
        self.cambios.estado = true;
    }

    /// Le pide a PDFium lo que falte, si falta algo.
    fn pedir(&mut self, posicion: Posicion) {
        let Some(d) = &self.doc else { return };
        let tengo = self.tengo();
        let falta = |l| faltantes(l, self.area, &tengo) != (vec![], vec![]);
        if !d.lugar.as_ref().is_none_or(falta) {
            return;
        }
        self.falta_alrededor = false;
        self.turno = self.trabajador.pedir(Pedido {
            pagina: d.pagina,
            presentacion: self.gustos.presentacion,
            ajuste: d.ajuste,
            posicion,
            area: self.marco.area,
            franja: self.marco.franja,
            indice: self.bordes().0,
            tengo,
            alrededor: true,
        });
    }

    /// Pide lo que rodea a lo visible.
    fn completar(&mut self) {
        self.falta_alrededor = false;
        let lugar = self.doc.as_ref().and_then(|d| d.lugar.as_ref());
        if let Some(e) = lugar.map(|l| l.encuadre) {
            self.pedir(Posicion::En(e.x as f32, e.y as f32));
        }
    }

    // --- Lo que contesta PDFium ------------------------------------------------------------------

    pub fn recibir(&mut self, r: Respuesta) {
        // Lo que se pidió antes de lo último ya no interesa, salvo saber que el documento abrió y lo
        // que alcanzó a dibujarse.
        if r.turno() < self.apertura {
            return;
        }
        match r {
            Respuesta::Abierto {
                paginas,
                firmado,
                con_indice,
                imprimible,
                copiable,
                edicion,
                ..
            } => {
                let Some(d) = &mut self.doc else { return };
                (d.paginas, d.imprimible, d.copiable) = (paginas, imprimible, copiable);
                d.edicion = edicion;
                (self.firmado, self.con_indice) = (firmado, con_indice);
                self.en_marcador = None;
                if !con_indice {
                    self.cambios.indice = Some(vec![]);
                }
                self.hacer_area();
                self.avisar(None);
                self.repetir_busqueda();
            }
            Respuesta::Lugar { turno, encuadre, hojas, .. } => {
                let Some(d) = &mut self.doc else { return };
                d.hojas.extend(hojas);
                if turno == self.turno {
                    self.ubicar(encuadre);
                }
            }
            Respuesta::Pagina { pieza, mapa, .. } => self.llego_pagina(pieza, mapa),
            Respuesta::Indice { marcadores, .. } => self.cambios.indice = Some(marcadores),
            Respuesta::Texto { pagina, texto, .. } => self.llego_texto(pagina, texto),
            Respuesta::Hallado { busqueda, pagina, letras, fin, .. } => {
                self.hallar(busqueda, pagina, letras, fin)
            }
            Respuesta::Copia { copiado, .. } => {
                if self.llego_copia() {
                    self.cambios.copia = Some(copiado);
                }
            }
            Respuesta::Fallo { fallo: Fallo::Protegido, .. } => self.pedir_clave(),
            Respuesta::Fallo { turno, fallo: fallo @ Fallo::Pagina(_) } => {
                if turno == self.turno {
                    self.fallar(&fallo);
                }
            }
            Respuesta::Fallo { fallo, .. } => {
                self.fallar(&fallo);
                self.cerrar();
            }
            // Comprobar una firma es de cada sistema.
            Respuesta::Firmas { .. } | Respuesta::Impresa { .. } => {}
        }
    }

    fn llego_pagina(&mut self, pieza: Pieza, mapa: Option<Mapa>) {
        let Some(d) = &mut self.doc else { return };
        let mut puestos = d.lugar.iter().flat_map(|l| &l.puestos);
        // Con otro zoom, o de una página que ya quedó lejos, no sirve.
        let sirve = puestos.any(|p| p.pagina == pieza.pagina && p.lugar.escala == pieza.escala);
        if !sirve {
            return;
        }
        let apertura = self.apertura;
        self.laminas.retain(|l| l.apertura != apertura || l.pieza.pagina != pieza.pagina);
        match mapa {
            Some(mapa) => {
                self.recibidas += 1;
                let mapa = Arc::new(mapa);
                self.laminas.push(Lamina { id: self.recibidas, apertura, pieza, mapa });
            }
            None => _ = d.malas.insert(pieza.pagina),
        }
        if self.lista() {
            if self.esperando.is_some() {
                self.mostrar();
            }
            if self.falta_alrededor {
                self.completar();
            }
        }
        self.cambios.hojas = true;
    }

    /// PDFium ya midió la página pedida y dice dónde va.
    fn ubicar(&mut self, e: Encuadre) {
        let posicion = Posicion::En(e.x as f32, e.y as f32);
        let Some(d) = &self.doc else { return };
        let mut ajuste = d.ajuste;
        if ajuste == Ajuste::Legible {
            // Desde ahora queda fijo: al achicar la ventana no salta de uno a otro.
            let entera = self.disponer(d, Ajuste::Pagina, posicion);
            let es_entera = entera.is_some_and(|l| l.encuadre.escala == e.escala);
            ajuste = if es_entera { Ajuste::Pagina } else { Ajuste::Ancho };
        }
        let lugar = self.disponer(d, ajuste, posicion);
        if let Some(d) = &mut self.doc {
            (d.ajuste, d.lugar) = (ajuste, lugar);
        }
        if self.esperando.is_none() || self.lista() {
            self.mostrar();
        }
        self.cambios.estado = true;
    }

    fn pedir_clave(&mut self) {
        let Some(Abierto { apertura, .. }) = self.doc.take() else { return };
        let mala = apertura.clave.is_some();
        self.cerrado = Some(apertura);
        self.cerrar();
        self.avisar(Some(Aviso::Clave { mala }));
    }

    fn fallar(&mut self, f: &Fallo) {
        let nombre = self.doc.as_ref().map_or(textos::el_archivo(), |d| &d.nombre);
        let (titulo, detalle) = textos::fallo(f, nombre);
        if let Some(d) = &mut self.doc {
            d.lugar = None;
        }
        self.mostrar();
        self.avisar(Some(Aviso::Fallo { titulo, detalle }));
    }

    /// Ya no hay documento, pero queda lo que se esté diciendo.
    fn cerrar(&mut self) {
        self.doc = None;
        (self.firmado, self.con_indice, self.en_marcador) = (false, false, None);
        self.cambios.indice = Some(vec![]);
        self.hacer_area();
        self.mostrar();
    }

    fn avisar(&mut self, aviso: Option<Aviso>) {
        if self.aviso != aviso || aviso.is_some() {
            self.aviso = aviso;
            self.cambios.aviso = true;
        }
    }

    pub fn estado(&self) -> Estado {
        let Some(d) = self.doc.as_ref().filter(|d| d.paginas > 0) else {
            return Estado::default();
        };
        let p = self.gustos.presentacion;
        Estado {
            pagina: d.pagina + 1,
            paginas: d.paginas,
            hay_mas: p.fila(d.pagina) + p.paso() < d.paginas,
            zoom: d.lugar.as_ref().map(|l| (l.encuadre.zoom(self.area) * 100.0).round() as u32),
            al_ancho: d.ajuste == Ajuste::Ancho,
            entera: d.ajuste == Ajuste::Pagina,
            indice: self.con_indice.then_some(self.gustos.marcadores),
            firmado: self.firmado,
        }
    }

    // --- Moverse ---------------------------------------------------------------------------------

    pub fn hacer(&mut self, p: Paso) {
        let Some(d) = &self.doc else { return };
        let paso = self.gustos.presentacion.paso();
        let siguiente = (self.fila_actual(d) + paso).min(d.paginas);
        let linea = LINEA * self.area.ppp as i32 / 96;
        let pantalla = self.area.alto as i32 * 9 / 10;
        let encuadre = d.lugar.as_ref().map(|l| l.encuadre);
        let sobra = encuadre.is_some_and(|e| e.ancho > self.area.ancho as i32);
        match p {
            Paso::Primera => self.ir_a(0, Posicion::Inicio),
            Paso::Ultima => self.ir_a(usize::MAX, Posicion::Inicio),
            Paso::Subir => self.bajar(-linea),
            Paso::Bajar => self.bajar(linea),
            Paso::PantallaArriba => self.bajar(-pantalla),
            Paso::PantallaAbajo => self.bajar(pantalla),
            Paso::Izquierda if sobra => _ = self.mover(linea, 0),
            Paso::Derecha if sobra => _ = self.mover(-linea, 0),
            Paso::Anterior | Paso::Izquierda => self.anterior(Posicion::Inicio),
            Paso::Siguiente | Paso::Derecha => self.siguiente(siguiente),
            Paso::Acercar | Paso::Alejar => {
                if let Some(e) = encuadre {
                    self.ampliar(vista::escalon(e.zoom(self.area), p == Paso::Acercar), None);
                }
            }
            Paso::TamanoReal => self.ampliar(1.0, None),
            Paso::Ancho => self.ajustar(Ajuste::Ancho),
            Paso::Pagina => self.ajustar(Ajuste::Pagina),
        }
    }

    pub fn gustos(&self) -> Gustos {
        self.gustos
    }

    pub fn alternar_suave(&mut self) {
        self.frenar();
        self.gustos.suave ^= true;
    }

    pub fn presentar(&mut self, p: Presentacion) {
        if p != self.gustos.presentacion {
            self.frenar();
            self.gustos.presentacion = p;
            if self.hay_documento() {
                self.esperar();
                self.mirar(Posicion::Inicio);
            }
        }
    }

    /// Salta a una página contada desde uno, como la escribe una persona.
    pub fn saltar(&mut self, numero: usize) {
        self.ir_a(numero.saturating_sub(1), Posicion::Inicio);
    }

    fn ir_a(&mut self, pagina: usize, posicion: Posicion) {
        let Some(d) = &mut self.doc else { return };
        let pagina = pagina.min(d.paginas.saturating_sub(1));
        if d.paginas == 0 || pagina == d.pagina && d.lugar.is_some() && posicion != Posicion::Inicio
        {
            return;
        }
        d.pagina = pagina;
        self.empuje = 0.0;
        self.frenar();
        self.avisar(None);
        self.esperar();
        self.mirar(posicion);
    }

    fn siguiente(&mut self, pagina: usize) {
        if self.doc.as_ref().is_some_and(|d| pagina < d.paginas) && !self.deslizar_hasta(pagina) {
            self.ir_a(pagina, Posicion::Inicio);
        }
    }

    fn anterior(&mut self, posicion: Posicion) {
        let Some(d) = &self.doc else { return };
        if let Some(p) = self.fila_actual(d).checked_sub(self.gustos.presentacion.paso())
            && !self.deslizar_hasta(p)
        {
            self.ir_a(p, posicion);
        }
    }

    fn ajustar(&mut self, ajuste: Ajuste) {
        self.frenar();
        if let Some(d) = &mut self.doc {
            d.ajuste = ajuste;
            self.mirar(Posicion::Inicio);
        }
    }

    /// Cambia el zoom alrededor de un punto; sin punto, del centro.
    fn ampliar(&mut self, zoom: f32, punto: Option<(f32, f32)>) {
        self.frenar();
        let area = self.area;
        let Some(d) = &mut self.doc else { return };
        let Some(l) = &d.lugar else { return };
        let zoom = zoom.clamp(vista::ZOOM_MINIMO, vista::ZOOM_MAXIMO);
        let punto = punto.unwrap_or((area.ancho as f32 / 2.0, area.alto as f32 / 2.0));
        let (fila, e) = l.fila_en(punto.1 as i32);
        // De vuelta al ancho con el que se abre: que lo siga siendo al girar la pantalla.
        let a_lo_ancho = vista::encuadrar(
            (e.ancho as f32 / e.escala, e.alto as f32 / e.escala),
            Ajuste::Ancho,
            Posicion::Inicio,
            area,
        );
        let lejos = |z: f32| (z / a_lo_ancho.zoom(area) - 1.0).abs();
        // Solo al acercarse a él: dos dedos que recién empiezan a separarse también dan pasos así.
        let vuelve = self.gustos.ajuste == Ajuste::Ancho
            && lejos(zoom) < CASI
            && lejos(zoom) < lejos(e.zoom(area));
        if fila != l.fila {
            d.pagina = fila;
        }
        d.ajuste = if vuelve { Ajuste::Ancho } else { Ajuste::Zoom(zoom) };
        self.mirar(e.acercar(punto, zoom, area));
    }

    /// Multiplica el zoom, sin mover lo que está debajo de ese punto.
    pub fn acercar(&mut self, factor: f32, punto: (f32, f32)) {
        let lugar = self.doc.as_ref().and_then(|d| d.lugar.as_ref());
        if let Some((_, e)) = lugar.map(|l| l.fila_en(punto.1 as i32)) {
            self.ampliar(e.zoom(self.area) * factor, Some(punto));
        }
    }

    /// Mueve la página dentro de la ventana. Devuelve si había lugar.
    pub fn mover(&mut self, dx: i32, dy: i32) -> bool {
        let Some(d) = &self.doc else { return false };
        let Some(e) = d.lugar.as_ref().map(|l| l.encuadre) else { return false };
        let Some(nuevo) = self.disponer(d, d.ajuste, e.mover(dx, dy)) else { return false };
        if nuevo.encuadre == e {
            return false;
        }
        // En las continuas, la página actual es la que está en el medio.
        let (mut fila, mut e) = (nuevo.fila, nuevo.encuadre);
        if self.gustos.presentacion.continua {
            (fila, e) = nuevo.fila_en(self.area.alto as i32 / 2);
        }
        if let Some(d) = self.doc.as_mut().filter(|_| fila != nuevo.fila) {
            d.pagina = fila;
        }
        self.mirar(Posicion::En(e.x as f32, e.y as f32));
        true
    }

    /// Lo que mandan una rueda o un panel táctil, en píxeles. `inercia` si los dedos ya se
    /// levantaron: con eso no se pasa de hoja.
    pub fn rodar(&mut self, dx: i32, dy: i32, inercia: bool) {
        self.frenar();
        if self.mover(dx, dy) {
            (self.empuje, self.ultimo_paso) = (0.0, Instant::now());
            return;
        }
        if inercia || self.gustos.presentacion.continua || dy == 0 {
            return;
        }
        self.empuje += dy as f32;
        let hace_falta = EMPUJE * self.area.ppp as f32 / 96.0;
        if self.empuje.abs() >= hace_falta && self.ultimo_paso.elapsed() >= PAUSA {
            let hacia = -self.empuje.signum() as i32;
            (self.empuje, self.ultimo_paso) = (0.0, Instant::now());
            self.bajar(hacia);
        }
    }

    /// Baja por la página y, al llegar al final, sigue con la próxima.
    fn bajar(&mut self, pixeles: i32) {
        if self.correr(-pixeles) || self.gustos.presentacion.continua {
            return;
        }
        // Sin lugar, la página actual todavía está en camino.
        let Some(d) = self.doc.as_ref().filter(|d| d.lugar.is_some()) else { return };
        let p = self.gustos.presentacion;
        if pixeles > 0 {
            self.siguiente(p.fila(d.pagina) + p.paso());
        } else {
            self.anterior(Posicion::Final);
        }
    }

    /// Hacia dónde se está yendo, o dónde se está.
    fn fila_actual(&self, d: &Abierto) -> usize {
        self.destino.unwrap_or(self.gustos.presentacion.fila(d.pagina))
    }

    /// Como `mover`, pero deslizándose si así se prefiere.
    fn correr(&mut self, dy: i32) -> bool {
        if !self.gustos.suave {
            return self.mover(0, dy);
        }
        let Some(d) = &self.doc else { return false };
        let Some(e) = d.lugar.as_ref().map(|l| l.encuadre) else { return false };
        let llega = |falta: f32| {
            let lugar = self.disponer(d, d.ajuste, e.mover(0, falta.round() as i32));
            lugar.map_or(e.y, |l| l.encuadre.y)
        };
        let (antes, ahora) = (llega(self.pendiente), llega(self.pendiente + dy as f32));
        if antes == ahora && !self.en_movimiento() {
            return false;
        }
        self.deslizar((ahora - e.y) as f32, None);
        true
    }

    fn deslizar(&mut self, pendiente: f32, destino: Option<usize>) {
        if !self.en_movimiento() {
            self.reloj = Instant::now();
        }
        (self.pendiente, self.destino) = (pendiente, destino);
    }

    /// Se desliza hasta una fila cercana. Devuelve si pudo.
    fn deslizar_hasta(&mut self, hasta: usize) -> bool {
        let p = self.gustos.presentacion;
        let Some(d) = self.doc.as_ref().filter(|_| self.gustos.suave && p.continua) else {
            return false;
        };
        let Some(e) = d.lugar.as_ref().map(|l| l.encuadre) else { return false };
        let (desde, hasta) = (p.fila(d.pagina), p.fila(hasta));
        if desde.abs_diff(hasta) > FILAS_DESLIZADAS * p.paso() {
            return false;
        }
        // Sin el tamaño de alguna no se sabe cuánto falta.
        let lugar = |fila: usize| {
            let mut hoja = |n: usize| d.hojas.get(&n).copied();
            let inicio = Posicion::Inicio;
            let l = disponer(p, d.paginas, d.ajuste, fila, inicio, self.area, &mut hoja)?;
            Some(l.encuadre)
        };
        let mut y = e.y;
        for f in (desde.min(hasta)..desde.max(hasta)).step_by(p.paso()) {
            let Some(o) = lugar(f) else { return false };
            let alto = o.alto + self.area.entre_filas();
            y += if hasta > desde { alto } else { -alto };
        }
        let Some(fin) = lugar(hasta) else { return false };
        self.empuje = 0.0;
        self.deslizar((fin.y - y) as f32, Some(hasta));
        true
    }

    /// Mientras sea cierto, la ventana llama a `avanzar` en cada cuadro.
    pub fn en_movimiento(&self) -> bool {
        self.pendiente != 0.0
    }

    pub fn frenar(&mut self) {
        (self.pendiente, self.destino) = (0.0, None);
    }

    /// Un cuadro más: rápido al principio y suave al llegar.
    pub fn avanzar(&mut self) {
        if !self.en_movimiento() {
            return;
        }
        let dt = self.reloj.elapsed().as_secs_f32().min(0.05);
        self.reloj = Instant::now();
        let paso = self.pendiente * (1.0 - (-dt / FRENADO).exp());
        // Siempre al menos un píxel, sin pasarse.
        let paso = paso.abs().max(1.0).min(self.pendiente.abs()).copysign(self.pendiente).round();
        self.pendiente -= paso;
        if !self.mover(0, paso as i32) || self.pendiente.abs() < 0.5 {
            self.frenar();
        }
    }

    /// Si hay algo fuera de la ventana y se puede arrastrar.
    pub fn se_mueve(&self) -> bool {
        self.mostrado.as_ref().is_some_and(|m| m.lugar.se_mueve(self.area))
    }

    // --- El índice -------------------------------------------------------------------------------

    /// Muestra el índice o lo esconde. Devuelve si había algo que cambiar.
    pub fn alternar_indice(&mut self) -> bool {
        if self.con_indice {
            self.gustos.marcadores ^= true;
            self.hacer_lugar();
        }
        self.con_indice
    }

    pub fn ir_al_marcador(&mut self, m: Meta) {
        self.en_marcador = Some(None);
        self.ir_al_lugar(m.pagina, m.hoja, m.arriba);
    }

    /// La página y la altura que se están leyendo, para señalarlas en el índice. `None` si no hay que
    /// cambiar lo que esté señalado.
    pub fn leyendo(&mut self) -> Option<(usize, f32)> {
        let m = self.mostrado.as_ref().filter(|m| m.apertura == self.apertura)?;
        if !self.con_indice || self.esperando.is_some() {
            return None;
        }
        let quieto = (m.lugar.fila, m.lugar.encuadre.y);
        match self.en_marcador {
            Some(None) => {
                self.en_marcador = Some(Some(quieto));
                return None;
            }
            Some(Some(antes)) if antes == quieto => return None,
            _ => {}
        }
        // Se lee cerca de arriba, y no en el medio.
        let y = self.area.alto as i32 / 4;
        let (fila, e) = m.lugar.fila_en(y);
        self.en_marcador = None;
        Some((fila, (y - e.y) as f32 / e.escala))
    }

    /// Va a donde lleva un enlace de adentro del documento.
    pub fn seguir_enlace(&mut self, d: &Destino) {
        if let Destino::Pagina { numero, hoja, arriba } = d {
            self.ir_al_lugar(*numero, *hoja, *arriba);
        }
    }
}

#[cfg(test)]
mod pruebas;
