//! Lo que se está viendo y cómo responde a cada acción. No espera nunca a PDFium.

use crate::barra::{self, Barra, Estado};
use crate::buscador;
use crate::firmas::Firmante;
use crate::lienzo::informar;
use crate::preferencias::{self, Preferencias};
use crate::tema::{self, PAPEL, Tono};
use crate::textos;
use crate::ventana::T_ESPERA;
use crate::{disenos, indice, panel_firma};
use pidi_nucleo::complemento::{Edicion, Medio};
use pidi_nucleo::copia::Origen;
use pidi_nucleo::firmas::{Dictamen, Estado as Firma};
use pidi_nucleo::marca;
use pidi_nucleo::vista::{
    self, Ajuste, Area, Disposicion, Encuadre, Pieza, Posicion, Presentacion, disponer, faltantes,
};
use pidi_nucleo::{Apertura, Fallo, Impresion, Impresora, Mapa, Pedido, Respuesta, Trabajador};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

mod sitio;
pub use sitio::Sigue;
mod texto;
pub use texto::Unidad;

/// Después de este rato sin respuesta, la página anterior deja de mostrarse.
const ESPERA_MS: u32 = 150;
/// Cuánto baja una flecha o un paso de la rueda, en píxeles a 96 ppp.
const LINEA: i32 = 48;
const PASO_RUEDA: i32 = 100;
/// Al deslizarse, en cuántos segundos se recorren dos tercios de lo que falta.
const FRENADO: f32 = 0.055;
/// Más lejos que esto se salta: pasar volando por muchas hojas marea.
const FILAS_DESLIZADAS: usize = 6;
/// Hasta cuándo esperar la página nítida antes de cambiar el tamaño de la ventana.
const PACIENCIA: Duration = Duration::from_millis(250);
/// Al llegar al borde con la rueda, pausa mínima entre páginas.
const PAUSA_RUEDA: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accion {
    Abrir,
    Cerrar,
    IrAPagina,
    Certificado,
    Imprimir,
    GuardarComo,
    Firmar,
    /// El botón principal de la franja para firmar.
    SeguirFirma,
    /// Con el teléfono o con la tarjeta.
    ConMedio(Medio),
    /// Muestra los diseños de la firma, o los esconde.
    Disenos,
    Diseno(usize),
    CargarFirma,
    /// Lo que se puede cambiar mientras se espera el teléfono.
    OpcionesDeFirma,
    DejarDeFirmar,
    /// Hacia dónde, y si en vez de moverse cambia de tamaño.
    EmpujarAviso(i32, i32, bool),
    Presentar(Presentacion),
    AlternarSuave,
    AlternarEfecto,
    AlternarFirmaDigital,
    Predeterminado,
    VerSiHayNueva,
    Copiar,
    SeleccionarTodo,
    Buscar,
    /// Muestra el índice, o lo esconde.
    Marcadores,
    /// Va al marcador elegido en la lista.
    IrAlMarcador,
    DejarDeBuscar,
    HallazgoSiguiente,
    HallazgoAnterior,
    /// Probar con la contraseña que se escribió.
    Entrar,
    /// Escape: deja lo que se esté haciendo.
    Soltar,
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
    /// Con qué contenido se abrió: se firma solo eso.
    edicion: Edicion,
    /// Para guardar una copia aunque borren el original.
    archivo: Option<File>,
    ajuste: Ajuste,
    /// Tamaño de las páginas que ya se conocen.
    hojas: HashMap<usize, (f32, f32)>,
    /// Las que PDFium no pudo mostrar.
    malas: HashSet<usize>,
    /// Dónde va cada hoja. `None` si todavía no se sabe cuánto mide la que se pidió.
    lugar: Option<Disposicion>,
}

/// Un pedazo de página ya dibujado.
struct Lamina {
    /// De qué apertura es: el documento anterior se sigue viendo hasta que llega el nuevo.
    apertura: u64,
    pieza: Pieza,
    mapa: Mapa,
}

/// Lo que hay en la pantalla.
struct Mostrado {
    apertura: u64,
    lugar: Disposicion,
}

pub struct App {
    hwnd: HWND,
    trabajador: Trabajador,
    gustos: Preferencias,
    /// Lo que hay debajo de la barra.
    libre: Area,
    /// Lo que queda para la página: lo mismo, menos la franja que haya y el índice.
    area: Area,
    /// Lo que dice la franja, si el documento trae una firma.
    firma: Option<barra::Firma>,
    /// El documento trae un índice.
    con_indice: bool,
    /// Se fue a un marcador: es el que se lee hasta que la persona se mueva. Con la página y la
    /// altura en que quedó, cuando se sepan.
    en_marcador: Option<Option<(usize, i32)>>,
    doc: Option<Abierto>,
    /// El que espera su contraseña.
    cerrado: Option<PathBuf>,
    letras: texto::Letras,
    en_firma: Option<sitio::EnFirma>,
    laminas: Vec<Lamina>,
    mostrado: Option<Mostrado>,
    /// Lo pedido todavía no está: mientras tanto se sigue viendo lo de antes.
    esperando: bool,
    /// El último pedido fue solo por lo que se ve.
    falta_alrededor: bool,
    barra: Option<Barra>,
    /// Turno del último pedido y de la última apertura.
    turno: u64,
    apertura: u64,
    empuje: i32,
    ultimo_paso: Instant,
    /// Píxeles que faltan por deslizarse, y la fila a la que se va, si se pidió una.
    pendiente: f32,
    destino: Option<usize>,
    reloj: Instant,
    /// Desde cuándo se ve el logo, si Pidi se abrió sin un documento.
    bienvenida: Option<Instant>,
    /// El logo se está moviendo.
    llegando: bool,
}

/// El mapa va de la barra para abajo.
pub fn area_de(ancho: i32, alto: i32, ppp: u32) -> Area {
    Area { ancho: ancho.max(0) as u32, alto: (alto - barra::alto(ppp)).max(0) as u32, ppp }
}

fn nombre_de(ruta: &std::path::Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}

pub fn primer_pedido(area: Area, gustos: &Preferencias) -> Pedido {
    Pedido {
        pagina: 0,
        presentacion: gustos.presentacion,
        ajuste: Ajuste::Legible,
        posicion: Posicion::Inicio,
        area,
        franja: barra::alto_franja(area.ppp) as u32,
        indice: if gustos.marcadores { indice::ancho(area.ancho, area.ppp) } else { 0 },
        tengo: vec![],
        // Lo de alrededor se pide después de mostrar la página.
        alrededor: false,
    }
}

impl App {
    /// `abierto` es lo que ya se pidió antes de crear la ventana.
    pub fn nueva(
        hwnd: HWND,
        trabajador: Trabajador,
        area: Area,
        gustos: Preferencias,
        abierto: Option<(PathBuf, u64)>,
    ) -> Self {
        let mut app = Self {
            hwnd,
            trabajador,
            gustos,
            libre: area,
            area,
            firma: None,
            con_indice: false,
            en_marcador: None,
            doc: None,
            cerrado: None,
            letras: Default::default(),
            en_firma: None,
            laminas: vec![],
            mostrado: None,
            esperando: false,
            falta_alrededor: false,
            barra: None,
            turno: 0,
            apertura: 0,
            empuje: 0,
            ultimo_paso: Instant::now(),
            pendiente: 0.0,
            destino: None,
            reloj: Instant::now(),
            bienvenida: None,
            llegando: false,
        };
        if let Some((ruta, turno)) = abierto {
            app.empezar(ruta.into(), turno);
        }
        app
    }

    fn empezar(&mut self, apertura: Apertura, turno: u64) {
        (self.turno, self.apertura) = (turno, turno);
        self.frenar();
        self.quitar_firma();
        self.decir_firma(None);
        self.olvidar_texto();
        self.cerrado = None;
        let nombre = nombre_de(&apertura.ruta);
        self.titular(&nombre);
        self.doc = Some(Abierto {
            apertura,
            nombre,
            paginas: 0,
            pagina: 0,
            imprimible: false,
            copiable: false,
            edicion: Edicion::default(),
            archivo: None,
            ajuste: Ajuste::Legible,
            hojas: HashMap::new(),
            malas: HashSet::new(),
            lugar: None,
        });
        self.falta_alrededor = true;
        self.esperar();
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        // Absoluta: la carpeta de trabajo puede cambiar.
        self.abrir_con(std::path::absolute(&ruta).unwrap_or(ruta).into());
    }

    fn abrir_con(&mut self, a: Apertura) {
        self.abrir_en(a, primer_pedido(self.libre, &self.gustos));
    }

    fn abrir_en(&mut self, a: Apertura, pedido: Pedido) {
        let (pagina, ajuste) = (pedido.pagina, pedido.ajuste);
        let turno = self.trabajador.abrir(a.clone(), pedido);
        self.empezar(a, turno);
        if let Some(d) = &mut self.doc {
            (d.pagina, d.ajuste) = (pagina, ajuste);
        }
        self.actualizar();
    }

    /// Una copia de lo que se está viendo: la muestra en el mismo lugar. Tiene la misma contraseña.
    pub fn abrir_copia(&mut self, ruta: PathBuf) {
        let mut pedido = primer_pedido(self.libre, &self.gustos);
        if let Some(d) = &self.doc
            && let Some(l) = &d.lugar
        {
            let posicion = Posicion::En(l.encuadre.x as f32, l.encuadre.y as f32);
            pedido = Pedido { pagina: d.pagina, ajuste: d.ajuste, posicion, ..pedido };
        }
        let clave = self.doc.as_ref().and_then(|d| d.apertura.clave.clone());
        self.abrir_en(Apertura { clave, ..ruta.into() }, pedido);
        // Se sabe que está firmada: su franja ocupa el lugar de la otra sin esperar al documento.
        self.decir_firma(Some(barra::Firma::comprobando()));
    }

    /// Prueba otra vez con el que pidió contraseña.
    pub fn entrar(&mut self, clave: String) {
        if let Some(ruta) = self.cerrado.take() {
            self.abrir_con(Apertura { clave: Some(clave), ..ruta.into() });
        }
    }

    /// Cambia la franja de la firma y le hace lugar.
    fn decir_firma(&mut self, firma: Option<barra::Firma>) {
        let cambia = self.firma.is_some() != firma.is_some();
        self.firma = firma;
        self.area = self.area_libre();
        self.poner_franja();
        if cambia || self.firma.is_some() {
            self.repintar();
        }
    }

    /// Lo que se sabe de las firmas que ya tiene. Mientras se agrega otra, ese lugar es para eso.
    fn poner_franja(&self) {
        barra::decir_firma(self.firma.clone().filter(|_| !self.firmando()));
        if self.barra.is_some() {
            barra::poner_franja(self.hwnd, self.libre.ancho as i32, self.area.ppp);
            self.colocar_paneles();
        }
    }

    /// Los que van debajo de la barra.
    pub fn colocar_paneles(&self) {
        let (ancho, arriba, ppp) = (self.libre.ancho as i32, self.arriba(), self.area.ppp);
        panel_firma::colocar(self.hwnd, ancho, ppp);
        indice::colocar(self.hwnd, &self.lugar_del_indice(), ppp);
        buscador::colocar(self.hwnd, ancho, arriba, ppp);
        disenos::colocar(self.hwnd, (ancho, self.area.alto as i32), arriba, ppp);
    }

    fn area_libre(&self) -> Area {
        let Area { ancho, ppp, .. } = self.libre;
        let franja = match () {
            _ if self.firmando() => panel_firma::alto(self.hwnd, ancho as i32, ppp),
            _ if self.firma.is_some() => barra::alto_franja(ppp),
            _ => 0,
        };
        let costado = if self.se_ve_el_indice() { indice::ancho(ancho, ppp) } else { 0 };
        self.libre.sin_franja(franja as u32).sin_costado(costado)
    }

    pub fn con_indice(&self) -> bool {
        self.con_indice
    }

    fn se_ve_el_indice(&self) -> bool {
        self.con_indice && self.gustos.marcadores
    }

    /// A la izquierda de la página, de arriba a abajo.
    fn lugar_del_indice(&self) -> RECT {
        let top = self.arriba();
        RECT { left: 0, top, right: self.izquierda(), bottom: top + self.area.alto as i32 }
    }

    /// Dónde empieza la página a lo ancho. Lo que tiene que ver con ella se cuenta desde ahí.
    pub fn izquierda(&self) -> i32 {
        (self.libre.ancho - self.area.ancho) as i32
    }

    /// El documento trae un índice, o no.
    fn poner_indice(&mut self, trae: bool) {
        self.con_indice = trae;
        self.en_marcador = None;
        if !trae {
            indice::poner(self.hwnd, vec![]);
        }
        self.area = self.area_libre();
        self.mostrar_indice();
    }

    /// Crea el panel o lo quita, según corresponda.
    fn mostrar_indice(&mut self) {
        if self.barra.is_none() {
            return; // todavía es solo un dibujo
        }
        if self.se_ve_el_indice() {
            indice::abrir(self.hwnd);
        } else {
            indice::cerrar(self.hwnd);
        }
        self.colocar_paneles();
    }

    /// Muestra el índice o lo esconde. Queda así para la próxima.
    pub fn alternar_indice(&mut self) {
        if !self.con_indice {
            return;
        }
        self.gustos.marcadores ^= true;
        preferencias::guardar(&self.gustos);
        self.hacer_lugar();
        self.mostrar_indice();
        self.actualizar();
        self.repintar();
    }

    pub fn ir_al_marcador(&mut self) {
        let Some(m) = indice::seguir_elegido(self.hwnd) else { return };
        self.en_marcador = Some(None);
        self.seguir_enlace(m.pagina, m.hoja, m.arriba);
        self.seguir_indice();
    }

    /// Señala en el índice la parte que se está leyendo.
    fn seguir_indice(&mut self) {
        let Some(m) = self.mostrado.as_ref().filter(|m| m.apertura == self.apertura) else {
            return;
        };
        if !self.con_indice || self.esperando {
            return;
        }
        let quieto = (m.lugar.fila, m.lugar.encuadre.y);
        match self.en_marcador {
            Some(None) => return self.en_marcador = Some(Some(quieto)),
            Some(Some(antes)) if antes == quieto => return,
            _ => {}
        }
        // Se lee cerca de arriba, y no en el medio.
        let y = self.area.alto as i32 / 4;
        let (fila, e) = m.lugar.fila_en(y);
        self.en_marcador = None;
        indice::seguir(self.hwnd, fila, (y - e.y) as f32 / e.escala);
    }

    /// Dónde empieza la página.
    fn arriba(&self) -> i32 {
        barra::alto(self.libre.ppp) + (self.libre.alto - self.area.alto) as i32
    }

    /// Lo que se sabe de las firmas del documento que se abrió en ese turno. Si falta consultar en
    /// línea, llega otra vez.
    pub fn firma_comprobada(
        &mut self,
        turno: u64,
        d: &Dictamen,
        consultando: bool,
        firmantes: Vec<Firmante>,
    ) {
        if turno < self.apertura || self.firma.is_none() {
            return;
        }
        let tono = match d.estado {
            Firma::Valida if consultando => Tono::Neutro,
            Firma::Valida => Tono::Verde,
            Firma::Alterada | Firma::Revocada => Tono::Rojo,
            _ => Tono::Ambar,
        };
        let (texto, detalle) = textos::firma(d, consultando);
        let firmantes = firmantes.into();
        let faltan = d.estado == Firma::FaltaAutoridad;
        self.decir_firma(Some(barra::Firma { tono, texto, detalle, firmantes, faltan }));
    }

    /// Lo que dice la franja, si el documento tiene firmas.
    pub fn firma_dicha(&self) -> Option<barra::Firma> {
        self.firma.clone()
    }

    pub fn dar_bienvenida(&mut self) {
        self.bienvenida = Some(Instant::now());
        self.llegando = preferencias::con_animaciones();
        self.decir(Some(("", textos::bienvenida())));
    }

    /// La ventana recién se ve: el logo empieza ahora, para que no se pierda el comienzo.
    pub fn empezar_logo(&mut self) {
        self.bienvenida = self.bienvenida.map(|_| Instant::now());
    }

    /// Todavía no se eligió ningún documento.
    pub fn en_bienvenida(&self) -> bool {
        self.bienvenida.is_some() && self.doc.is_none()
    }

    /// Dónde va el logo, con las medidas de Zas, y sus píxeles por unidad del dibujo.
    fn lugar_del_logo(&self) -> Option<(RECT, f64)> {
        self.bienvenida?;
        let (ancho, alto) = (self.area.ancho as f64, self.area.alto as f64);
        let [x, y, w, h] = marca::CAJA;
        let k = self.area.ppp as f64 / 96.0;
        let escala = ((380.0 * k).min(ancho * 0.6) / w).min(alto * 0.6 / h);
        let left = (ancho / 2.0 - marca::LETRAS.0 / 2.0 * escala + x * escala).round() as i32;
        let top = (alto * 0.44 - marca::LETRAS.1 / 2.0 * escala + y * escala).round() as i32;
        let (w, h) = marca::medidas(escala);
        let top = top + self.arriba();
        Some((RECT { left, top, right: left + w as i32, bottom: top + h as i32 }, escala))
    }

    fn pintar_logo(&self, dc: HDC) -> Option<RECT> {
        let (r, escala) = self.lugar_del_logo()?;
        let t = tema::actual();
        let paso = self.bienvenida.filter(|_| self.llegando);
        let pose = paso.and_then(|d| marca::pose(d.elapsed().as_secs_f64()));
        let [red, green, blue, _] = t.fondo.0.to_le_bytes();
        let pose = pose.unwrap_or(marca::Pose::QUIETA);
        let pixeles = marca::dibujar(&pose, escala, t.oscuro, [red, green, blue]);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let info = informar(w as usize, h as usize);
        let (de, x, y) = (pixeles.as_ptr().cast(), r.left, r.top);
        unsafe {
            let (w, h) = (w as u32, h as u32);
            SetDIBitsToDevice(dc, x, y, w, h, 0, 0, 0, h, de, &info, DIB_RGB_COLORS);
        }
        Some(r)
    }

    fn titular(&self, nombre: &str) {
        unsafe { _ = SetWindowTextW(self.hwnd, &HSTRING::from(format!("{nombre} - Pidi"))) };
    }

    fn esperar(&mut self) {
        self.esperando = true;
        unsafe { SetTimer(Some(self.hwnd), T_ESPERA, ESPERA_MS, None) };
    }

    /// Pasó el rato: mejor nada que una página que ya no corresponde.
    pub fn espera_cumplida(&mut self) {
        if self.esperando {
            self.mostrar();
        }
    }

    /// Lleva a la pantalla lo que se pidió, aunque falte dibujar una parte.
    fn mostrar(&mut self) {
        if self.esperando {
            self.esperando = false;
            unsafe { _ = KillTimer(Some(self.hwnd), T_ESPERA) };
        }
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
        self.seguir_aviso();
        self.seguir_indice();
        self.repintar_hojas();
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

    /// Arma la barra. Ya estaba dibujada: ahora además responde.
    pub fn poner_barra(&mut self) {
        if self.barra.is_none() {
            let (ancho, ppp) = (self.libre.ancho as i32, self.libre.ppp);
            self.barra = Some(Barra::nueva(self.hwnd, ancho, ppp, self.estado()));
            barra::poner_franja(self.hwnd, ancho, ppp);
            self.mostrar_indice();
            self.pedir_textos();
        }
    }

    fn acomodar(&self) {
        let (ancho, ppp) = (self.libre.ancho as i32, self.area.ppp);
        if let Some(b) = &self.barra {
            b.colocar(ancho, ppp);
            barra::colocar_franja(self.hwnd, ancho, ppp);
            self.colocar_paneles();
        }
        let alto = self.libre.alto as i32 + barra::alto(ppp);
        let bajo_el_logo = self.lugar_del_logo().map(|l| l.0.bottom + 34 * ppp as i32 / 96);
        let (de, a) = (self.izquierda(), ancho);
        barra::colocar_aviso(self.hwnd, (de, a), alto, bajo_el_logo, ppp);
    }

    /// La ventana cambió de tamaño o de pantalla, o está por hacerlo.
    pub fn medir(&mut self, area: Area) {
        if area == self.libre || area.ancho == 0 || area.alto == 0 {
            return;
        }
        self.libre = area;
        self.hacer_lugar();
    }

    /// Cambió lo que queda para la página.
    fn hacer_lugar(&mut self) {
        self.frenar();
        let area_vieja = self.area;
        self.area = self.area_libre();
        let area = self.area;
        let Some(d) = &self.doc else { return self.repintar() };
        // Se conserva la parte de la página que se estaba leyendo.
        let posicion = match &d.lugar {
            Some(antes) => {
                let e = antes.encuadre;
                let ahora = self.disponer(d, d.ajuste, Posicion::Inicio, area);
                let k = ahora.map_or(1.0, |l| l.encuadre.escala / e.escala);
                e.seguir(k, area_vieja, area)
            }
            _ => Posicion::Inicio,
        };
        self.mirar(posicion);
    }

    /// Pone los controles donde van con el tamaño nuevo.
    pub fn reacomodar(&mut self) {
        self.acomodar();
        self.actualizar();
    }

    /// Hasta cuándo vale la pena esperar que la página esté nítida. `None` si no hace falta.
    pub fn paciencia(&self) -> Option<Instant> {
        let hay = self.doc.as_ref().is_some_and(|d| d.lugar.is_some());
        (hay && !self.esperando && !self.lista()).then(|| Instant::now() + PACIENCIA)
    }

    fn disponer(
        &self,
        d: &Abierto,
        ajuste: Ajuste,
        posicion: Posicion,
        area: Area,
    ) -> Option<Disposicion> {
        let p = self.gustos.presentacion;
        let mut hoja = |n: usize| d.hojas.get(&n).copied();
        disponer(p, d.paginas, ajuste, p.fila(d.pagina), posicion, area, &mut hoja)
    }

    /// Muestra la página actual en esa posición. Lo que falte dibujar llega enseguida.
    fn mirar(&mut self, posicion: Posicion) {
        let Some(d) = &self.doc else { return };
        let lugar = self.disponer(d, d.ajuste, posicion, self.area);
        // Con la posición ya corregida, de los dos lados sale lo mismo.
        let posicion = match &lugar {
            Some(l) => Posicion::En(l.encuadre.x as f32, l.encuadre.y as f32),
            None => posicion,
        };
        if let Some(d) = &mut self.doc {
            d.lugar = lugar;
        }
        self.pedir(posicion);
        if !self.esperando || self.lista() {
            self.mostrar();
        }
        self.actualizar();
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
            // Firmando, la franja está aunque el documento no tenga ninguna firma.
            area: if self.firmando() {
                Area { ancho: self.libre.ancho, ..self.area }
            } else {
                self.libre
            },
            franja: if self.firmando() { 0 } else { barra::alto_franja(self.libre.ppp) as u32 },
            indice: self.izquierda() as u32,
            tengo,
            alrededor: true,
        });
    }

    fn ir_a(&mut self, pagina: usize, posicion: Posicion) {
        let Some(d) = &mut self.doc else { return };
        let pagina = pagina.min(d.paginas.saturating_sub(1));
        if d.paginas == 0 || pagina == d.pagina && d.lugar.is_some() && posicion != Posicion::Inicio
        {
            return;
        }
        d.pagina = pagina;
        self.empuje = 0;
        self.frenar();
        self.avisar(None);
        self.esperar();
        self.mirar(posicion);
    }

    /// Salta a una página contada desde uno, como la escribe una persona.
    pub fn saltar(&mut self, numero: Option<usize>) {
        if let Some(n) = numero {
            self.ir_a(n.saturating_sub(1), Posicion::Inicio);
        }
        if let Some(b) = &self.barra {
            b.escribir();
        }
    }

    /// Devuelve si ya hay algo definitivo que mostrar.
    pub fn recibir(&mut self, r: Respuesta) -> bool {
        // Lo que se pidió antes de lo último ya no interesa, salvo saber que el documento abrió y lo
        // que alcanzó a dibujarse.
        match r {
            Respuesta::Abierto {
                turno,
                paginas,
                firmado,
                con_indice,
                imprimible,
                copiable,
                edicion,
                archivo,
            } if turno >= self.apertura => {
                self.decir_firma(firmado.then(barra::Firma::comprobando));
                if let Some(d) = &mut self.doc {
                    (d.paginas, d.imprimible, d.copiable) = (paginas, imprimible, copiable);
                    (d.edicion, d.archivo) = (edicion, archivo);
                }
                self.poner_indice(con_indice);
                self.avisar(None);
                // Con el panel abierto, lo buscado se busca también acá.
                self.repetir_busqueda();
                self.actualizar();
            }
            Respuesta::Lugar { turno, encuadre, hojas, .. } if turno >= self.apertura => {
                let Some(d) = &mut self.doc else { return false };
                d.hojas.extend(hojas);
                if turno == self.turno {
                    self.ubicar(encuadre);
                }
            }
            Respuesta::Pagina { turno, pieza, mapa } if turno >= self.apertura => {
                let Some(d) = &mut self.doc else { return false };
                let puesto = d
                    .lugar
                    .as_ref()
                    .and_then(|l| l.puestos.iter().find(|p| p.pagina == pieza.pagina));
                // Con otro zoom, o de una página que ya quedó lejos, no sirve.
                if puesto.is_some_and(|p| p.lugar.escala == pieza.escala) {
                    let apertura = self.apertura;
                    self.laminas
                        .retain(|l| l.apertura != apertura || l.pieza.pagina != pieza.pagina);
                    match mapa {
                        Some(mapa) => self.laminas.push(Lamina { apertura, pieza, mapa }),
                        None => _ = d.malas.insert(pieza.pagina),
                    }
                    if self.lista() {
                        if self.esperando {
                            self.mostrar();
                        }
                        if self.falta_alrededor {
                            self.completar();
                        }
                    }
                    self.repintar_hojas();
                }
                return !self.esperando;
            }
            Respuesta::Indice { turno, marcadores } if turno >= self.apertura => {
                indice::poner(self.hwnd, marcadores);
                self.seguir_indice();
                if self.se_ve_el_indice() && self.barra.is_none() {
                    let r = self.lugar_del_indice();
                    unsafe { _ = InvalidateRect(Some(self.hwnd), Some(&r), false) };
                }
            }
            Respuesta::Texto { turno, pagina, texto } if turno >= self.apertura => {
                self.llego_texto(pagina, texto)
            }
            Respuesta::Hallado { turno, busqueda, pagina, letras, fin }
                if turno >= self.apertura =>
            {
                self.hallar(busqueda, pagina, letras, fin)
            }
            Respuesta::Fallo { turno, fallo: Fallo::Protegido } if turno >= self.apertura => {
                self.pedir_clave();
                return true;
            }
            Respuesta::Fallo { turno, fallo: fallo @ Fallo::Pagina(_) } if turno == self.turno => {
                self.fallar(&fallo);
                return true;
            }
            Respuesta::Fallo { turno, fallo }
                if turno >= self.apertura && !matches!(fallo, Fallo::Pagina(_)) =>
            {
                self.fallar(&fallo);
                self.doc = None;
                self.decir_firma(None);
                self.poner_indice(false);
                self.actualizar();
                return true;
            }
            _ => {}
        }
        false
    }

    /// PDFium ya midió la página pedida y dice dónde va.
    fn ubicar(&mut self, e: Encuadre) {
        let posicion = Posicion::En(e.x as f32, e.y as f32);
        let Some(d) = &self.doc else { return };
        let mut ajuste = d.ajuste;
        if ajuste == Ajuste::Legible {
            // Desde ahora queda fijo: al achicar la ventana no salta de uno a otro.
            let entera = self.disponer(d, Ajuste::Pagina, posicion, self.area);
            let es_entera = entera.is_some_and(|l| l.encuadre.escala == e.escala);
            ajuste = if es_entera { Ajuste::Pagina } else { Ajuste::Ancho };
        }
        let lugar = self.disponer(d, ajuste, posicion, self.area);
        if let Some(d) = &mut self.doc {
            (d.ajuste, d.lugar) = (ajuste, lugar);
        }
        if !self.esperando || self.lista() {
            self.mostrar();
        }
        self.actualizar();
    }

    /// Pide lo que rodea a lo visible.
    fn completar(&mut self) {
        self.falta_alrededor = false;
        let lugar = self.doc.as_ref().and_then(|d| d.lugar.as_ref());
        if let Some(e) = lugar.map(|l| l.encuadre) {
            self.pedir(Posicion::En(e.x as f32, e.y as f32));
        }
    }

    fn pedir_clave(&mut self) {
        let Some(Abierto { apertura, .. }) = self.doc.take() else { return };
        self.cerrado = Some(apertura.ruta);
        self.decir_firma(None);
        self.poner_indice(false);
        self.mostrar();
        barra::pedir_clave(self.hwnd, true);
        self.avisar(Some(textos::pedir_clave(apertura.clave.is_some())));
        self.actualizar();
    }

    fn fallar(&mut self, f: &Fallo) {
        barra::pedir_clave(self.hwnd, false);
        let nombre = self.doc.as_ref().map_or(textos::el_archivo(), |d| &d.nombre);
        let (titulo, detalle) = textos::fallo(f, nombre);
        if let Some(d) = &mut self.doc {
            d.lugar = None;
        }
        self.mostrar();
        self.avisar(Some((&titulo, &detalle)));
    }

    fn avisar(&mut self, aviso: Option<(&str, &str)>) {
        (self.bienvenida, self.llegando) = (None, false);
        self.decir(aviso);
    }

    fn decir(&mut self, aviso: Option<(&str, &str)>) {
        barra::avisar(self.hwnd, aviso);
        if aviso.is_some() {
            self.acomodar();
            self.repintar();
        } else {
            barra::pedir_clave(self.hwnd, false);
        }
    }

    fn estado(&self) -> Estado {
        match &self.doc {
            Some(d) if d.paginas > 0 => Estado {
                pagina: d.pagina + 1,
                paginas: d.paginas,
                hay_mas: self.gustos.presentacion.fila(d.pagina) + self.gustos.presentacion.paso()
                    < d.paginas,
                zoom: d.lugar.as_ref().map(|l| (l.encuadre.zoom(self.area) * 100.0).round() as u32),
                elegido: match d.ajuste {
                    Ajuste::Ancho => barra::ANCHO,
                    Ajuste::Pagina => barra::PAGINA,
                    _ => 0,
                },
                firmando: self.firmando(),
                indice: self.con_indice.then_some(self.gustos.marcadores),
            },
            _ => Estado::default(),
        }
    }

    fn actualizar(&mut self) {
        let estado = self.estado();
        if let Some(b) = &mut self.barra {
            b.mostrar(estado);
        }
    }

    /// Todo menos la barra, que no cambió.
    fn repintar_hojas(&self) {
        let (ancho, alto) = (self.libre.ancho as i32, self.libre.alto as i32);
        let y = self.arriba();
        let r = RECT { left: 0, top: y, right: ancho, bottom: alto + barra::alto(self.libre.ppp) };
        unsafe { _ = InvalidateRect(Some(self.hwnd), Some(&r), false) };
    }

    fn repintar(&self) {
        unsafe { _ = InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// No durante una firma: se quedaría a medias.
    fn alternar_firma_digital(&mut self) {
        if self.firmando() {
            return;
        }
        preferencias::guardar_firma_digital(!preferencias::firma_digital());
        if let Some(b) = &self.barra {
            b.revisar_firmar();
        }
    }

    pub fn hacer(&mut self, a: Accion) {
        match a {
            Accion::Presentar(p) => return self.presentar(p),
            Accion::AlternarSuave => {
                self.frenar();
                self.gustos.suave ^= true;
                return preferencias::guardar(&self.gustos);
            }
            Accion::AlternarEfecto => {
                self.gustos.efecto ^= true;
                return preferencias::guardar(&self.gustos);
            }
            Accion::AlternarFirmaDigital => return self.alternar_firma_digital(),
            Accion::EmpujarAviso(dx, dy, estirar) => return self.empujar_aviso(dx, dy, estirar),
            Accion::SeleccionarTodo => return self.seleccionar_todo(),
            Accion::HallazgoSiguiente => return self.otro_hallazgo(true),
            Accion::HallazgoAnterior => return self.otro_hallazgo(false),
            _ => {}
        }
        let Some(d) = &self.doc else { return };
        let paso = self.gustos.presentacion.paso();
        let siguiente = (self.fila_actual(d) + paso).min(d.paginas);
        let linea = LINEA * self.area.ppp as i32 / 96;
        let pantalla = self.area.alto as i32 * 9 / 10;
        let encuadre = d.lugar.as_ref().map(|l| l.encuadre);
        let sobra = encuadre.is_some_and(|e| e.ancho > self.area.ancho as i32);
        match a {
            Accion::Anterior => self.anterior(Posicion::Inicio),
            Accion::Siguiente => self.siguiente(siguiente),
            Accion::Primera => self.ir_a(0, Posicion::Inicio),
            Accion::Ultima => self.ir_a(usize::MAX, Posicion::Inicio),
            Accion::Subir => self.bajar(-linea),
            Accion::Bajar => self.bajar(linea),
            Accion::PantallaArriba => self.bajar(-pantalla),
            Accion::PantallaAbajo => self.bajar(pantalla),
            Accion::Izquierda if sobra => _ = self.mover(linea, 0),
            Accion::Derecha if sobra => _ = self.mover(-linea, 0),
            Accion::Izquierda => self.anterior(Posicion::Inicio),
            Accion::Derecha => self.siguiente(siguiente),
            Accion::Acercar | Accion::Alejar => {
                if let Some(e) = encuadre {
                    let z = vista::escalon(e.zoom(self.area), a == Accion::Acercar);
                    self.ampliar(z, None);
                }
            }
            Accion::TamanoReal => self.ampliar(1.0, None),
            Accion::Ancho => self.ajustar(Ajuste::Ancho),
            Accion::Pagina => self.ajustar(Ajuste::Pagina),
            // Lo demás ya se atendió antes, o lo hace la ventana.
            _ => {}
        }
    }

    pub fn gustos(&self) -> Preferencias {
        self.gustos
    }

    fn presentar(&mut self, p: Presentacion) {
        if p != self.gustos.presentacion {
            self.frenar();
            self.gustos.presentacion = p;
            preferencias::guardar(&self.gustos);
            if self.doc.as_ref().is_some_and(|d| d.paginas > 0) {
                self.esperar();
                self.mirar(Posicion::Inicio);
            }
        }
    }

    fn siguiente(&mut self, pagina: usize) {
        if self.doc.as_ref().is_some_and(|d| pagina < d.paginas) && !self.deslizar_hasta(pagina) {
            self.ir_a(pagina, Posicion::Inicio);
        }
    }

    fn anterior(&mut self, posicion: Posicion) {
        let Some(d) = &self.doc else { return };
        let fila = self.fila_actual(d);
        if let Some(p) = fila.checked_sub(self.gustos.presentacion.paso())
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

    /// Cambia el zoom alrededor de un punto de la ventana; sin punto, del centro.
    fn ampliar(&mut self, zoom: f32, punto: Option<(f32, f32)>) {
        self.frenar();
        let area = self.area;
        let Some(d) = &mut self.doc else { return };
        let Some(l) = &d.lugar else { return };
        let zoom = zoom.clamp(vista::ZOOM_MINIMO, vista::ZOOM_MAXIMO);
        let punto = punto.unwrap_or((area.ancho as f32 / 2.0, area.alto as f32 / 2.0));
        let (fila, e) = l.fila_en(punto.1 as i32);
        if fila != l.fila {
            d.pagina = fila;
        }
        d.ajuste = Ajuste::Zoom(zoom);
        self.mirar(e.acercar(punto, zoom, area));
    }

    /// Mueve la página dentro de la ventana. Devuelve si había lugar.
    pub fn mover(&mut self, dx: i32, dy: i32) -> bool {
        let Some(d) = &self.doc else { return false };
        let Some(e) = d.lugar.as_ref().map(|l| l.encuadre) else { return false };
        let Some(nuevo) = self.disponer(d, d.ajuste, e.mover(dx, dy), self.area) else {
            return false;
        };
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

    /// Hacia dónde se está yendo, o dónde se está.
    fn fila_actual(&self, d: &Abierto) -> usize {
        self.destino.unwrap_or(self.gustos.presentacion.fila(d.pagina))
    }

    /// Como `mover`, pero deslizándose si así se prefiere.
    fn rodar(&mut self, dy: i32) -> bool {
        if !self.gustos.suave {
            return self.mover(0, dy);
        }
        let Some(d) = &self.doc else { return false };
        let Some(e) = d.lugar.as_ref().map(|l| l.encuadre) else { return false };
        let llega = |falta: f32| {
            let lugar = self.disponer(d, d.ajuste, e.mover(0, falta.round() as i32), self.area);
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
        self.empuje = 0;
        self.deslizar((fin.y - y) as f32, Some(hasta));
        true
    }

    pub fn en_movimiento(&self) -> bool {
        self.pendiente != 0.0 || self.llegando
    }

    pub fn frenar(&mut self) {
        (self.pendiente, self.destino) = (0.0, None);
    }

    /// Un cuadro más de lo que se esté moviendo.
    pub fn avanzar(&mut self) {
        if let Some((r, _)) = self.lugar_del_logo().filter(|_| self.llegando) {
            let desde = self.bienvenida.map_or(f64::MAX, |d| d.elapsed().as_secs_f64());
            self.llegando = marca::pose(desde).is_some();
            unsafe { _ = InvalidateRect(Some(self.hwnd), Some(&r), false) };
        }
        if self.pendiente != 0.0 {
            self.avanzar_pagina();
        }
    }

    /// Rápido al principio y suave al llegar.
    fn avanzar_pagina(&mut self) {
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

    /// El lugar que ocupan en la ventana las hojas que se ven.
    pub fn hojas_visibles(&self) -> Option<RECT> {
        let m = self.mostrado.as_ref()?;
        let (w, h) = (self.area.ancho as i32, self.area.alto as i32);
        let mut r = RECT { left: w, top: h, right: 0, bottom: 0 };
        for l in m.lugar.puestos.iter().map(|p| p.lugar).filter(|l| l.y < h && l.y + l.alto > 0) {
            r.left = r.left.min(l.x.max(0));
            r.top = r.top.min(l.y.max(0));
            r.right = r.right.max((l.x + l.ancho).min(w));
            r.bottom = r.bottom.max((l.y + l.alto).min(h));
        }
        let (x, y) = (self.izquierda(), self.arriba());
        (r.right > r.left && r.bottom > r.top).then_some(RECT {
            left: r.left + x,
            top: r.top + y,
            right: r.right + x,
            bottom: r.bottom + y,
        })
    }

    /// Si hay algo fuera de la ventana y se puede arrastrar.
    pub fn se_mueve(&self) -> bool {
        self.mostrado.as_ref().is_some_and(|m| m.lugar.se_mueve(self.area))
    }

    /// Si ese punto de la ventana está debajo de la barra y de la franja.
    pub fn en_la_pagina(&self, y: i32) -> bool {
        y >= self.arriba()
    }

    /// Baja por la página y, al llegar al final, sigue con la próxima.
    fn bajar(&mut self, pixeles: i32) {
        if self.rodar(-pixeles) || self.gustos.presentacion.continua {
            return;
        }
        // Sin lugar, la página actual todavía está en camino.
        let Some(d) = self.doc.as_ref().filter(|d| d.lugar.is_some()) else { return };
        if pixeles > 0 {
            self.siguiente(
                self.gustos.presentacion.fila(d.pagina) + self.gustos.presentacion.paso(),
            );
        } else {
            self.anterior(Posicion::Final);
        }
    }

    /// `x` cuenta desde donde empieza la página. `delta` es 120 por cada paso de una rueda común; un panel táctil manda valores menores.
    pub fn rueda(&mut self, delta: i32, zoom: bool, x: i32, y: i32) {
        if zoom {
            let y = y - self.arriba();
            let lugar = self.doc.as_ref().and_then(|d| d.lugar.as_ref());
            let Some((_, e)) = lugar.map(|l| l.fila_en(y)) else { return };
            let z = e.zoom(self.area) * 1.2f32.powf(delta as f32 / 120.0);
            return self.ampliar(z, Some((x as f32, y as f32)));
        }
        let paso = PASO_RUEDA * self.area.ppp as i32 / 96;
        // Un panel táctil ya manda pasos chicos y seguidos: suavizarlos solo lo atrasaría.
        let y = delta * paso / 120;
        if if delta % 120 == 0 { self.rodar(y) } else { self.mover(0, y) } {
            (self.empuje, self.ultimo_paso) = (0, Instant::now());
            return;
        }
        self.empuje += delta;
        if self.empuje.abs() >= 120 && self.ultimo_paso.elapsed() >= PAUSA_RUEDA {
            let hacia = -self.empuje.signum();
            (self.empuje, self.ultimo_paso) = (0, Instant::now());
            self.bajar(hacia);
        }
    }

    /// Lo que mide la página completa en pantalla.
    pub fn medidas(&self) -> Option<((i32, i32), u32)> {
        let m = self.mostrado.as_ref()?;
        let p = m.lugar.puestos.iter().find(|p| p.pagina == m.lugar.fila)?;
        Some(((p.lugar.ancho, p.lugar.alto), self.area.ppp))
    }

    pub fn hay_pagina(&self) -> bool {
        self.mostrado.is_some()
    }

    /// Qué se imprimiría: el nombre, cuántas páginas tiene y cuál se está viendo. `Err` si el autor
    /// no lo permite.
    pub fn para_imprimir(&self) -> Option<Result<(String, usize, usize), ()>> {
        let d = self.doc.as_ref().filter(|d| d.paginas > 0)?;
        Some(if d.imprimible { Ok((d.nombre.clone(), d.paginas, d.pagina)) } else { Err(()) })
    }

    /// Lo que se está leyendo, para copiarlo en otro lado.
    pub fn para_guardar(&self) -> Option<Origen> {
        let d = self.doc.as_ref().filter(|d| d.paginas > 0)?;
        let archivo = d.archivo.as_ref()?.try_clone().ok()?;
        Some(Origen { ruta: d.apertura.ruta.clone(), archivo, edicion: d.edicion })
    }

    pub fn imprimir(&self, paginas: Vec<usize>, impresora: Box<dyn Impresora>) {
        match &self.doc {
            Some(d) => {
                let (documento, edicion) = (d.apertura.clone(), d.edicion);
                self.trabajador.imprimir(Impresion { documento, edicion, paginas, impresora })
            }
            None => impresora.cerrar(false),
        }
    }

    pub fn esperar_impresiones(&self) {
        self.trabajador.esperar_impresiones();
    }

    /// Dibuja la barra en ningún lado, para que la primera vez de verdad salga rápido.
    pub fn ensayar_barra(&self, dc: HDC) {
        let (ancho, ppp) = (self.libre.ancho as i32, self.libre.ppp);
        barra::ensayar(dc, self.hwnd, ancho, ppp);
    }

    /// Pinta la ventana, o solo lo que está de `desde` para abajo.
    pub fn pintar(&self, dc: HDC, desde: i32) {
        let t = tema::actual();
        let (ancho, arriba) = (self.area.ancho as i32, self.arriba());
        if desde < arriba {
            barra::pintar(dc, self.hwnd, self.libre.ancho as i32, self.area.ppp, &self.estado());
        }
        if self.se_ve_el_indice() {
            indice::pintar(dc, self.hwnd, self.lugar_del_indice(), self.area.ppp);
        }
        // Cada cosa se pinta una sola vez, de adelante hacia atrás: así nada parpadea.
        unsafe {
            // Desde acá, lo ancho se cuenta desde donde empieza la página.
            _ = OffsetViewportOrgEx(dc, self.izquierda(), 0, None);
            IntersectClipRect(dc, 0, arriba, ancho, arriba + self.area.alto as i32);
            self.pintar_aviso(dc);
            self.pintar_hojas(dc, arriba);
            if let Some(r) = barra::pintar_marco_clave(dc, self.hwnd, self.area.ppp) {
                ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
            }
            if let Some(r) = self.pintar_logo(dc) {
                ExcludeClipRect(dc, r.left, r.top, r.right, r.bottom);
            }
            let todo =
                RECT { left: 0, top: arriba, right: ancho, bottom: arriba + self.area.alto as i32 };
            FillRect(dc, &todo, t.pincel_fondo);
            _ = OffsetViewportOrgEx(dc, -self.izquierda(), 0, None);
        }
    }

    /// Las páginas que se ven. Cada una deja recortado su lugar.
    fn pintar_hojas(&self, dc: HDC, arriba: i32) {
        unsafe {
            if let Some(m) = &self.mostrado {
                let papel = CreateSolidBrush(PAPEL);
                for p in &m.lugar.puestos {
                    let suya = |l: &&Lamina| l.apertura == m.apertura && l.pieza.pagina == p.pagina;
                    if let Some(l) = self.laminas.iter().find(suya) {
                        // El documento anterior se sigue viendo hasta que llega el nuevo.
                        if m.apertura == self.apertura {
                            for l in self.resaltados(l, &p.lugar) {
                                let (x, y, w, h) = pintar_mapa(dc, &l, &p.lugar, arriba);
                                ExcludeClipRect(dc, x, y, x + w, y + h);
                            }
                        }
                        let (x, y, w, h) = pintar_mapa(dc, l, &p.lugar, arriba);
                        ExcludeClipRect(dc, x, y, x + w, y + h);
                    }
                    let (x, y) = (p.lugar.x, p.lugar.y + arriba);
                    let hoja = RECT {
                        left: x,
                        top: y,
                        right: x + p.lugar.ancho,
                        bottom: y + p.lugar.alto,
                    };
                    FillRect(dc, &hoja, papel);
                    let mala = |d: &&Abierto| d.malas.contains(&p.pagina);
                    if m.apertura == self.apertura && self.doc.as_ref().filter(mala).is_some() {
                        barra::pintar_mala(dc, hoja, p.pagina);
                    }
                    ExcludeClipRect(dc, hoja.left, hoja.top, hoja.right, hoja.bottom);
                }
                _ = DeleteObject(papel.into());
            }
        }
    }
}

/// Pinta un pedazo donde va con el encuadre `e` de su página. Devuelve el rectángulo que ocupa.
fn pintar_mapa(dc: HDC, l: &Lamina, e: &Encuadre, arriba: i32) -> (i32, i32, i32, i32) {
    let m = &l.mapa;
    let info = informar(m.ancho, m.alto);
    let puntos = m.pixeles.as_ptr().cast();
    let (dx, dy) = (l.pieza.x, l.pieza.y);
    let (w, h) = (m.ancho as i32, m.alto as i32);
    unsafe {
        if e.escala == l.pieza.escala {
            let (x, y) = (e.x + dx, e.y + dy + arriba);
            SetDIBitsToDevice(
                dc,
                x,
                y,
                m.ancho as u32,
                m.alto as u32,
                0,
                0,
                0,
                m.alto as u32,
                puntos,
                &info,
                DIB_RGB_COLORS,
            );
            (x, y, w, h)
        } else {
            // Un adelanto estirado, hasta que llegue el dibujo con el nuevo zoom.
            let k = e.escala / l.pieza.escala;
            let a = |v: i32| (v as f32 * k).round() as i32;
            let r = (e.x + a(dx), e.y + a(dy) + arriba, a(w), a(h));
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchDIBits(
                dc,
                r.0,
                r.1,
                r.2,
                r.3,
                0,
                0,
                w,
                h,
                Some(puntos),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            r
        }
    }
}
