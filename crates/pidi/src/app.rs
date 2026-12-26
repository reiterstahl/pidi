//! Lo que se está viendo y cómo responde a cada acción. No espera nunca a PDFium.

use crate::barra::{self, Barra, Estado};
use crate::firmas::Firmante;
use crate::tema::{self, PAPEL, Tono};
use crate::textos;
use crate::ventana::T_ESPERA;
use pidi_nucleo::firmas::{Dictamen, Estado as Firma};
use pidi_nucleo::vista::{self, Ajuste, Area, Encuadre, Posicion, encuadrar};
use pidi_nucleo::{Fallo, Mapa, Pedido, Respuesta, Trabajador};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

/// Después de este rato sin respuesta, la página anterior deja de mostrarse.
const ESPERA_MS: u32 = 150;
/// Cuánto baja una flecha o un paso de la rueda, en píxeles a 96 ppp.
const LINEA: i32 = 48;
const PASO_RUEDA: i32 = 100;
/// Al llegar al borde con la rueda, pausa mínima entre páginas.
const PAUSA_RUEDA: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accion {
    Abrir,
    Cerrar,
    IrAPagina,
    Certificado,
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
    nombre: String,
    /// Cero mientras no se sepa.
    paginas: usize,
    pagina: usize,
    ajuste: Ajuste,
    /// Tamaño de la página actual, cuando se conoce.
    hoja: Option<(f32, f32)>,
    encuadre: Option<Encuadre>,
}

/// Lo último que dibujó PDFium, y dónde estaba la página en ese momento.
struct Lamina {
    pagina: usize,
    encuadre: Encuadre,
    mapa: Mapa,
}

pub struct App {
    hwnd: HWND,
    trabajador: Trabajador,
    /// Lo que hay debajo de la barra.
    libre: Area,
    /// Lo que queda para la página: lo mismo, menos la franja de la firma.
    area: Area,
    /// Lo que dice la franja, si el documento trae una firma.
    firma: Option<barra::Firma>,
    doc: Option<Abierto>,
    lamina: Option<Lamina>,
    barra: Option<Barra>,
    /// Turno del último pedido y de la última apertura.
    turno: u64,
    apertura: u64,
    empuje: i32,
    ultimo_paso: Instant,
}

/// El mapa va de la barra para abajo.
pub fn area_de(ancho: i32, alto: i32, ppp: u32) -> Area {
    Area { ancho: ancho.max(0) as u32, alto: (alto - barra::alto(ppp)).max(0) as u32, ppp }
}

fn nombre_de(ruta: &std::path::Path) -> String {
    ruta.file_name().unwrap_or(ruta.as_os_str()).to_string_lossy().into_owned()
}

fn pedido(area: Area, pagina: usize, ajuste: Ajuste, posicion: Posicion) -> Pedido {
    Pedido { pagina, ajuste, posicion, area, franja: barra::alto_franja(area.ppp) as u32 }
}

pub fn primer_pedido(area: Area) -> Pedido {
    pedido(area, 0, Ajuste::Legible, Posicion::Inicio)
}

impl App {
    /// `abierto` es lo que ya se pidió antes de crear la ventana.
    pub fn nueva(
        hwnd: HWND,
        trabajador: Trabajador,
        area: Area,
        abierto: Option<(PathBuf, u64)>,
    ) -> Self {
        let mut app = Self {
            hwnd,
            trabajador,
            libre: area,
            area,
            firma: None,
            doc: None,
            lamina: None,
            barra: None,
            turno: 0,
            apertura: 0,
            empuje: 0,
            ultimo_paso: Instant::now(),
        };
        if let Some((ruta, turno)) = abierto {
            app.empezar(nombre_de(&ruta), turno);
        }
        app
    }

    fn empezar(&mut self, nombre: String, turno: u64) {
        (self.turno, self.apertura) = (turno, turno);
        self.decir_firma(None);
        self.titular(&nombre);
        self.doc = Some(Abierto {
            nombre,
            paginas: 0,
            pagina: 0,
            ajuste: Ajuste::Legible,
            hoja: None,
            encuadre: None,
        });
        self.esperar();
    }

    pub fn abrir(&mut self, ruta: PathBuf) {
        let nombre = nombre_de(&ruta);
        // Absoluta: la carpeta de trabajo puede cambiar.
        let ruta = std::path::absolute(&ruta).unwrap_or(ruta);
        let turno = self.trabajador.abrir(ruta, primer_pedido(self.libre));
        self.empezar(nombre, turno);
        self.actualizar();
    }

    /// Cambia la franja de la firma y le hace lugar.
    fn decir_firma(&mut self, firma: Option<barra::Firma>) {
        let cambia = self.firma.is_some() != firma.is_some();
        self.firma = firma;
        self.area = self.area_libre();
        if self.barra.is_some() {
            barra::mostrar_franja(self.hwnd, self.firma.clone());
            barra::colocar_franja(self.hwnd, self.area.ancho as i32, self.area.ppp);
        }
        if cambia || self.firma.is_some() {
            self.repintar();
        }
    }

    fn area_libre(&self) -> Area {
        let franja = self.firma.as_ref().map_or(0, |_| barra::alto_franja(self.libre.ppp));
        self.libre.sin_franja(franja as u32)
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
        self.decir_firma(Some(barra::Firma { tono, texto, detalle, firmantes }));
    }

    pub fn firmantes(&self) -> Option<Rc<[Firmante]>> {
        self.firma.as_ref().map(|f| f.firmantes.clone())
    }

    pub fn dar_bienvenida(&mut self) {
        self.avisar(Some(textos::BIENVENIDA));
    }

    fn titular(&self, nombre: &str) {
        unsafe { _ = SetWindowTextW(self.hwnd, &HSTRING::from(format!("{nombre} - Pidi"))) };
    }

    fn esperar(&self) {
        unsafe { SetTimer(Some(self.hwnd), T_ESPERA, ESPERA_MS, None) };
    }

    /// Pasó el rato: mejor nada que una página que ya no corresponde.
    pub fn espera_cumplida(&mut self) {
        let actual = self.doc.as_ref().filter(|d| d.paginas > 0).map(|d| d.pagina);
        if self.lamina.as_ref().is_some_and(|l| Some(l.pagina) != actual) {
            self.lamina = None;
            self.repintar();
        }
    }

    pub fn poner_barra(&mut self) {
        if self.barra.is_none() {
            self.barra = Some(Barra::nueva(self.hwnd));
            let firma = self.firma.take();
            self.decir_firma(firma);
            self.acomodar();
            self.actualizar();
            self.repintar(); // el marco del campo lo pinta la ventana
        }
    }

    fn acomodar(&self) {
        let (ancho, ppp) = (self.area.ancho as i32, self.area.ppp);
        if let Some(b) = &self.barra {
            b.colocar(ancho, ppp);
            barra::colocar_franja(self.hwnd, ancho, ppp);
        }
        barra::colocar_aviso(self.hwnd, ancho, self.libre.alto as i32 + barra::alto(ppp), ppp);
    }

    /// La ventana cambió de tamaño o de pantalla.
    pub fn medir(&mut self, area: Area) {
        if area == self.libre || area.ancho == 0 || area.alto == 0 {
            return;
        }
        self.libre = area;
        self.area = self.area_libre();
        let area = self.area;
        self.acomodar();
        let Some(d) = &self.doc else { return self.repintar() };
        // Se conserva la parte de la página que se estaba leyendo.
        let posicion = match (d.hoja, d.encuadre) {
            (Some(hoja), Some(e)) => {
                let k = encuadrar(hoja, d.ajuste, Posicion::Inicio, area).escala / e.escala;
                Posicion::En(e.x as f32 * k, e.y as f32 * k)
            }
            _ => Posicion::Inicio,
        };
        self.mirar(posicion);
    }

    /// Pide la página actual en esa posición. Mientras llega, se acomoda lo que ya hay.
    fn mirar(&mut self, posicion: Posicion) {
        let Some(d) = &mut self.doc else { return };
        d.encuadre = d.hoja.map(|h| encuadrar(h, d.ajuste, posicion, self.area));
        self.turno = self.trabajador.pedir(pedido(self.libre, d.pagina, d.ajuste, posicion));
        self.repintar();
        self.actualizar();
    }

    fn ir_a(&mut self, pagina: usize, posicion: Posicion) {
        let Some(d) = &mut self.doc else { return };
        let pagina = pagina.min(d.paginas.saturating_sub(1));
        if d.paginas == 0 || pagina == d.pagina {
            return;
        }
        (d.pagina, d.hoja) = (pagina, None);
        self.empuje = 0;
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

    pub fn recibir(&mut self, r: Respuesta) {
        // Lo que se pidió antes de lo último ya no interesa, salvo saber que el documento abrió.
        match r {
            Respuesta::Abierto { turno, paginas, firmado } if turno >= self.apertura => {
                self.decir_firma(firmado.then(|| barra::Firma {
                    tono: Tono::Neutro,
                    texto: textos::COMPROBANDO.into(),
                    detalle: String::new(),
                    firmantes: Rc::default(),
                }));
                if let Some(d) = &mut self.doc {
                    d.paginas = paginas;
                }
                self.avisar(None);
                self.actualizar();
            }
            Respuesta::Pagina { turno, pagina, hoja, encuadre, mapa } if turno == self.turno => {
                if let Some(d) = &mut self.doc {
                    if d.ajuste == Ajuste::Legible {
                        // Desde ahora queda fijo: al achicar la ventana no salta de uno a otro.
                        let entera = encuadrar(hoja, Ajuste::Pagina, Posicion::Inicio, self.area);
                        let es_entera = entera.escala == encuadre.escala;
                        d.ajuste = if es_entera { Ajuste::Pagina } else { Ajuste::Ancho };
                    }
                    (d.hoja, d.encuadre) = (Some(hoja), Some(encuadre));
                }
                unsafe { _ = KillTimer(Some(self.hwnd), T_ESPERA) };
                self.lamina = Some(Lamina { pagina, encuadre, mapa });
                self.repintar();
                self.actualizar();
            }
            Respuesta::Fallo { turno, fallo: fallo @ Fallo::Pagina(_) } if turno == self.turno => {
                self.fallar(&fallo);
            }
            Respuesta::Fallo { turno, fallo }
                if turno >= self.apertura && !matches!(fallo, Fallo::Pagina(_)) =>
            {
                self.fallar(&fallo);
                self.doc = None;
                self.decir_firma(None);
                self.actualizar();
            }
            _ => {}
        }
    }

    fn fallar(&mut self, f: &Fallo) {
        let nombre = self.doc.as_ref().map_or("el archivo", |d| &d.nombre);
        let (titulo, detalle) = textos::fallo(f, nombre);
        self.lamina = None;
        self.avisar(Some((&titulo, &detalle)));
    }

    fn avisar(&mut self, aviso: Option<(&str, &str)>) {
        barra::avisar(self.hwnd, aviso);
        if aviso.is_some() {
            self.acomodar();
            self.repintar();
        }
    }

    fn actualizar(&mut self) {
        let Some(b) = &mut self.barra else { return };
        b.mostrar(match &self.doc {
            Some(d) if d.paginas > 0 => Estado {
                pagina: d.pagina + 1,
                paginas: d.paginas,
                zoom: d.encuadre.map(|e| (e.zoom(self.area) * 100.0).round() as u32),
                elegido: match d.ajuste {
                    Ajuste::Ancho => barra::ANCHO,
                    Ajuste::Pagina => barra::PAGINA,
                    _ => 0,
                },
            },
            _ => Estado::default(),
        });
    }

    fn repintar(&self) {
        unsafe { _ = InvalidateRect(Some(self.hwnd), None, false) };
    }

    pub fn hacer(&mut self, a: Accion) {
        let Some(d) = &self.doc else { return };
        let (pagina, encuadre) = (d.pagina, d.encuadre);
        let linea = LINEA * self.area.ppp as i32 / 96;
        let pantalla = self.area.alto as i32 * 9 / 10;
        let sobra = encuadre.is_some_and(|e| e.ancho > self.area.ancho as i32);
        match a {
            Accion::Anterior => self.anterior(Posicion::Inicio),
            Accion::Siguiente => self.ir_a(pagina + 1, Posicion::Inicio),
            Accion::Primera => self.ir_a(0, Posicion::Inicio),
            Accion::Ultima => self.ir_a(usize::MAX, Posicion::Inicio),
            Accion::Subir => self.bajar(-linea),
            Accion::Bajar => self.bajar(linea),
            Accion::PantallaArriba => self.bajar(-pantalla),
            Accion::PantallaAbajo => self.bajar(pantalla),
            Accion::Izquierda if sobra => _ = self.mover(linea, 0),
            Accion::Derecha if sobra => _ = self.mover(-linea, 0),
            Accion::Izquierda => self.anterior(Posicion::Inicio),
            Accion::Derecha => self.ir_a(pagina + 1, Posicion::Inicio),
            Accion::Acercar | Accion::Alejar => {
                if let Some(e) = encuadre {
                    let z = vista::escalon(e.zoom(self.area), a == Accion::Acercar);
                    self.ampliar(z, None);
                }
            }
            Accion::TamanoReal => self.ampliar(1.0, None),
            Accion::Ancho => self.ajustar(Ajuste::Ancho),
            Accion::Pagina => self.ajustar(Ajuste::Pagina),
            Accion::Abrir | Accion::Cerrar | Accion::IrAPagina | Accion::Certificado => {}
        }
    }

    fn anterior(&mut self, posicion: Posicion) {
        if let Some(p) = self.doc.as_ref().and_then(|d| d.pagina.checked_sub(1)) {
            self.ir_a(p, posicion);
        }
    }

    fn ajustar(&mut self, ajuste: Ajuste) {
        if let Some(d) = &mut self.doc {
            d.ajuste = ajuste;
            self.mirar(Posicion::Inicio);
        }
    }

    /// Cambia el zoom alrededor de un punto de la ventana; sin punto, del centro.
    fn ampliar(&mut self, zoom: f32, punto: Option<(f32, f32)>) {
        let area = self.area;
        let Some(d) = &mut self.doc else { return };
        let Some(e) = d.encuadre else { return };
        let zoom = zoom.clamp(vista::ZOOM_MINIMO, vista::ZOOM_MAXIMO);
        let punto = punto.unwrap_or((area.ancho as f32 / 2.0, area.alto as f32 / 2.0));
        d.ajuste = Ajuste::Zoom(zoom);
        self.mirar(e.acercar(punto, zoom, area));
    }

    /// Mueve la página dentro de la ventana. Devuelve si había lugar.
    pub fn mover(&mut self, dx: i32, dy: i32) -> bool {
        let Some(d) = &self.doc else { return false };
        let (Some(hoja), Some(e)) = (d.hoja, d.encuadre) else { return false };
        let nuevo = encuadrar(hoja, d.ajuste, e.mover(dx, dy), self.area);
        let cambia = (nuevo.x, nuevo.y) != (e.x, e.y);
        if cambia {
            self.mirar(Posicion::En(nuevo.x as f32, nuevo.y as f32));
        }
        cambia
    }

    /// Baja por la página y, al llegar al final, sigue con la próxima.
    fn bajar(&mut self, pixeles: i32) {
        if self.mover(0, -pixeles) {
            return;
        }
        // Sin encuadre, la página actual todavía está en camino.
        let Some(d) = self.doc.as_ref().filter(|d| d.encuadre.is_some()) else { return };
        if pixeles > 0 {
            self.ir_a(d.pagina + 1, Posicion::Inicio);
        } else {
            self.anterior(Posicion::Final);
        }
    }

    /// `delta` es 120 por cada paso de una rueda común; un panel táctil manda valores menores.
    pub fn rueda(&mut self, delta: i32, zoom: bool, x: i32, y: i32) {
        if zoom {
            let Some(e) = self.doc.as_ref().and_then(|d| d.encuadre) else { return };
            let z = e.zoom(self.area) * 1.2f32.powf(delta as f32 / 120.0);
            let y = y - self.arriba();
            return self.ampliar(z, Some((x as f32, y as f32)));
        }
        let paso = PASO_RUEDA * self.area.ppp as i32 / 96;
        if self.mover(0, delta * paso / 120) {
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
        self.lamina.as_ref().map(|l| ((l.encuadre.ancho, l.encuadre.alto), self.area.ppp))
    }

    pub fn hay_pagina(&self) -> bool {
        self.lamina.is_some()
    }

    pub fn pintar(&self, dc: HDC) {
        let t = tema::actual();
        let (ancho, arriba) = (self.area.ancho as i32, self.arriba());
        barra::pintar_fondo(dc, self.hwnd, ancho, self.area.ppp, self.firma.is_some());
        // Cada cosa se pinta una sola vez, de adelante hacia atrás: así nada parpadea.
        unsafe {
            IntersectClipRect(dc, 0, arriba, ancho, arriba + self.area.alto as i32);
            if let Some(l) = &self.lamina {
                let actual = self.doc.as_ref().filter(|d| d.pagina == l.pagina);
                let e = actual.and_then(|d| d.encuadre).unwrap_or(l.encuadre);
                let (x, y, w, h) = pintar_mapa(dc, l, &e, arriba);
                ExcludeClipRect(dc, x, y, x + w, y + h);
                let (x, y) = (e.x, e.y + arriba);
                let papel = CreateSolidBrush(PAPEL);
                let hoja = RECT { left: x, top: y, right: x + e.ancho, bottom: y + e.alto };
                FillRect(dc, &hoja, papel);
                _ = DeleteObject(papel.into());
                ExcludeClipRect(dc, hoja.left, hoja.top, hoja.right, hoja.bottom);
            }
            let todo =
                RECT { left: 0, top: arriba, right: ancho, bottom: arriba + self.area.alto as i32 };
            FillRect(dc, &todo, t.pincel_fondo);
        }
    }
}

/// Pinta lo último que hay, llevado al encuadre `e`. Devuelve el rectángulo que ocupa.
fn pintar_mapa(dc: HDC, l: &Lamina, e: &Encuadre, arriba: i32) -> (i32, i32, i32, i32) {
    let m = &l.mapa;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: m.ancho as i32,
            biHeight: -(m.alto as i32), // negativo: la primera fila es la de arriba
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let puntos = m.pixeles.as_ptr().cast();
    let (dx, dy) = (m.x - l.encuadre.x, m.y - l.encuadre.y);
    let (w, h) = (m.ancho as i32, m.alto as i32);
    unsafe {
        if e.escala == l.encuadre.escala {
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
            let k = e.escala / l.encuadre.escala;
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
