//! Copia la pantalla cada vez que cambia y anota en qué momento cambió.

use medidor::patron::{Captura, Patron};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HMODULE, HWND, RECT};
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dxgi::Common::*, Dxgi::*, Gdi::*};
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result};

pub struct Cuadro {
    pub patron: Option<Patron>,
    pub momento: i64,
    /// La zona del patrón, para saber si después sigue cambiando.
    pub recorte: Vec<u8>,
}

pub fn reloj() -> i64 {
    let mut t = 0;
    unsafe { _ = QueryPerformanceCounter(&mut t) };
    t
}

pub enum Vigia {
    /// Desktop Duplication: Windows informa el instante en que presentó cada cuadro.
    Duplicacion(Option<Duplicacion>),
    /// Respaldo si no hay duplicación: el instante es el de la copia, algo menos preciso.
    Gdi(CopiaGdi),
}

impl Vigia {
    pub fn nuevo() -> Self {
        match Duplicacion::nueva() {
            Ok(d) => Vigia::Duplicacion(Some(d)),
            Err(_) => Vigia::Gdi(CopiaGdi::nueva()),
        }
    }

    pub fn metodo(&self) -> &'static str {
        match self {
            Vigia::Duplicacion(_) => "Desktop Duplication",
            Vigia::Gdi(_) => "copia GDI",
        }
    }

    /// `None` si la pantalla no cambió.
    pub fn mirar(&mut self) -> Option<Cuadro> {
        match self {
            Vigia::Gdi(g) => Some(g.mirar()),
            Vigia::Duplicacion(d) => {
                // Los cambios de modo de pantalla invalidan la duplicación: se rehace.
                if d.is_none() {
                    *d = Duplicacion::nueva().ok();
                }
                match d.as_mut()?.mirar() {
                    Ok(c) => c,
                    Err(_) => {
                        *d = None;
                        None
                    }
                }
            }
        }
    }
}

fn analizar(c: &Captura, momento: i64) -> Cuadro {
    let patron = c.buscar();
    let mut recorte = Vec::new();
    if let Some(p) = patron {
        let (w, h) = ((220.0 * p.escala) as usize, (80.0 * p.escala) as usize);
        let hasta = (p.x + w).min(c.ancho);
        for y in p.y..(p.y + h).min(c.alto) {
            recorte.extend(&c.datos[y * c.paso + p.x * 4..y * c.paso + hasta * 4]);
        }
    }
    Cuadro { patron, momento, recorte }
}

pub struct Duplicacion {
    contexto: ID3D11DeviceContext,
    salida: IDXGIOutputDuplication,
    copia: ID3D11Texture2D,
    ancho: usize,
    alto: usize,
    primera: bool,
}

impl Duplicacion {
    fn nueva() -> Result<Self> {
        unsafe {
            let fabrica: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut fallo = windows::core::Error::from(DXGI_ERROR_NOT_FOUND);
            // En portátiles con dos GPU hay que dar con la que maneja la pantalla principal.
            for i in 0.. {
                let Ok(adaptador) = fabrica.EnumAdapters1(i) else { break };
                for j in 0.. {
                    let Ok(salida) = adaptador.EnumOutputs(j) else { break };
                    let r = salida.GetDesc()?.DesktopCoordinates;
                    if (r.left, r.top) != (0, 0) {
                        continue;
                    }
                    match Self::de(&adaptador, &salida) {
                        Ok(d) => return Ok(d),
                        Err(e) => fallo = e,
                    }
                }
            }
            Err(fallo)
        }
    }

    unsafe fn de(adaptador: &IDXGIAdapter1, salida: &IDXGIOutput) -> Result<Self> {
        unsafe {
            let (mut dispositivo, mut contexto) = (None, None);
            D3D11CreateDevice(
                adaptador,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dispositivo),
                None,
                Some(&mut contexto),
            )?;
            let dispositivo: ID3D11Device = dispositivo.unwrap();
            let dup = salida.cast::<IDXGIOutput1>()?.DuplicateOutput(&dispositivo)?;
            let modo = dup.GetDesc().ModeDesc;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: modo.Width,
                Height: modo.Height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut copia = None;
            dispositivo.CreateTexture2D(&desc, None, Some(&mut copia))?;
            Ok(Self {
                contexto: contexto.unwrap(),
                salida: dup,
                copia: copia.unwrap(),
                ancho: modo.Width as usize,
                alto: modo.Height as usize,
                primera: true,
            })
        }
    }

    fn mirar(&mut self) -> Result<Option<Cuadro>> {
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut recurso = None;
            match self.salida.AcquireNextFrame(5, &mut info, &mut recurso) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(None),
                r => r?,
            }
            // Sin hora de presentación solo se movió el cursor, salvo en el cuadro inicial.
            let momento = match info.LastPresentTime {
                0 if self.primera => Some(reloj()),
                0 => None,
                t => Some(t),
            };
            self.primera = false;
            if momento.is_some() {
                let textura: ID3D11Texture2D = recurso.unwrap().cast()?;
                self.contexto.CopyResource(&self.copia, &textura);
            }
            self.salida.ReleaseFrame()?;
            momento.map(|m| self.leer(m)).transpose()
        }
    }

    fn leer(&self, momento: i64) -> Result<Cuadro> {
        // SAFETY: la copia mide `paso` × `alto` bytes mientras está mapeada.
        unsafe {
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.contexto.Map(&self.copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let paso = m.RowPitch as usize;
            let datos = std::slice::from_raw_parts(m.pData as *const u8, paso * self.alto);
            let c = analizar(&Captura { datos, paso, ancho: self.ancho, alto: self.alto }, momento);
            self.contexto.Unmap(&self.copia, 0);
            Ok(c)
        }
    }
}

/// Todos los cuadros de un rato, en BGRA y sin relleno. El primero es el de antes de empezar.
pub struct Grabacion {
    pub cuadros: Vec<(i64, Vec<u8>)>,
    pub ancho: usize,
    pub alto: usize,
    pub inicio: i64,
    /// Los que Windows juntó en uno porque no se llegó a mirarlos.
    pub perdidos: u32,
    pub metodo: &'static str,
}

/// Cuántos cuadros se guardan. Van en la memoria de video: copiarlos ahí no hace perder ninguno.
const MAXIMO: usize = 24;

pub fn grabar(rato: Duration, empezar: impl FnOnce()) -> Grabacion {
    match Duplicacion::nueva() {
        Ok(mut d) => d.grabar(rato, empezar).expect("se interrumpió la grabación de la pantalla"),
        Err(_) => CopiaGdi::nueva().grabar(rato, empezar),
    }
}

/// Cada cuánto cambió esa parte de la pantalla, en milisegundos. Hace falta Desktop Duplication.
pub fn ritmo(rato: Duration, parte: RECT, empezar: impl FnOnce()) -> Option<Vec<f64>> {
    let mut d = Duplicacion::nueva().ok()?;
    let mut frecuencia = 0;
    unsafe { _ = QueryPerformanceFrequency(&mut frecuencia) };
    let momentos = d.momentos(rato, parte, empezar).ok()?;
    Some(momentos.windows(2).map(|p| (p[1] - p[0]) as f64 * 1e3 / frecuencia as f64).collect())
}

impl Duplicacion {
    /// Si el cuadro que se tiene cambió algo en esa parte.
    fn toca(&self, parte: &RECT) -> Result<bool> {
        let mut cambios = [RECT::default(); 64];
        let (mut usado, largo) = (0, size_of_val(&cambios) as u32);
        // Si son demasiados para la lista, algo habrá tocado.
        let r = unsafe { self.salida.GetFrameDirtyRects(largo, cambios.as_mut_ptr(), &mut usado) };
        if r.as_ref().is_err_and(|e| e.code() == DXGI_ERROR_MORE_DATA) {
            return Ok(true);
        }
        r?;
        let suyos = &cambios[..usado as usize / size_of::<RECT>()];
        Ok(suyos.iter().any(|c| {
            c.left < parte.right
                && c.right > parte.left
                && c.top < parte.bottom
                && c.bottom > parte.top
        }))
    }

    fn momentos(
        &mut self,
        rato: Duration,
        parte: RECT,
        empezar: impl FnOnce(),
    ) -> Result<Vec<i64>> {
        let mut momentos = Vec::new();
        let (comienzo, desde) = (reloj(), Instant::now());
        empezar();
        while desde.elapsed() < rato {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut recurso = None;
            match unsafe { self.salida.AcquireNextFrame(5, &mut info, &mut recurso) } {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => continue,
                r => r?,
            }
            if info.LastPresentTime > comienzo && self.toca(&parte)? {
                momentos.push(info.LastPresentTime);
            }
            unsafe { self.salida.ReleaseFrame()? };
        }
        Ok(momentos)
    }

    fn grabar(&mut self, rato: Duration, empezar: impl FnOnce()) -> Result<Grabacion> {
        unsafe {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            self.copia.GetDesc(&mut desc);
            (desc.Usage, desc.CPUAccessFlags) = (D3D11_USAGE_DEFAULT, 0);
            let dispositivo = self.contexto.GetDevice()?;
            let texturas = (0..MAXIMO)
                .map(|_| {
                    let mut t = None;
                    dispositivo.CreateTexture2D(&desc, None, Some(&mut t))?;
                    Ok(t.unwrap())
                })
                .collect::<Result<Vec<_>>>()?;
            let (mut momentos, mut perdidos) = (Vec::new(), 0);
            let mut empezar = Some(empezar);
            let (mut inicio, mut desde) = (0, Instant::now());
            // El primer cuadro que da Windows puede ser viejo: vale el último de este rato.
            const CALMA: Duration = Duration::from_millis(100);
            while empezar.is_some() || desde.elapsed() < rato {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut recurso = None;
                match self.salida.AcquireNextFrame(5, &mut info, &mut recurso) {
                    Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
                    r => {
                        r?;
                        if info.LastPresentTime != 0 || momentos.is_empty() {
                            // Si no alcanza el lugar, el último siempre es el más nuevo.
                            let i = if empezar.is_some() { 0 } else { momentos.len() };
                            let i = i.min(MAXIMO - 1);
                            let nuevo: ID3D11Texture2D = recurso.unwrap().cast()?;
                            self.contexto.CopyResource(&texturas[i], &nuevo);
                            perdidos += (empezar.is_none() && momentos.len() > i) as u32;
                            momentos.truncate(i);
                            if i > 0 {
                                perdidos += info.AccumulatedFrames.saturating_sub(1);
                            }
                            momentos.push(info.LastPresentTime);
                        }
                        self.salida.ReleaseFrame()?;
                    }
                }
                if !momentos.is_empty()
                    && desde.elapsed() >= CALMA
                    && let Some(f) = empezar.take()
                {
                    (inicio, desde) = (reloj(), Instant::now());
                    f();
                }
            }
            let mut cuadros = Vec::new();
            for (t, textura) in momentos.into_iter().zip(&texturas) {
                self.contexto.CopyResource(&self.copia, textura);
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                self.contexto.Map(&self.copia, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                let (paso, fila) = (m.RowPitch as usize, self.ancho * 4);
                let datos = std::slice::from_raw_parts(m.pData as *const u8, paso * self.alto);
                let junto = datos.chunks(paso).flat_map(|f| &f[..fila]).copied().collect();
                self.contexto.Unmap(&self.copia, 0);
                cuadros.push((t, junto));
            }
            let (ancho, alto, metodo) = (self.ancho, self.alto, "Desktop Duplication");
            Ok(Grabacion { cuadros, ancho, alto, inicio, perdidos, metodo })
        }
    }
}

pub struct CopiaGdi {
    pantalla: HDC,
    memoria: HDC,
    puntos: *const u8,
    ancho: usize,
    alto: usize,
}

impl CopiaGdi {
    fn nueva() -> Self {
        unsafe {
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let pantalla = GetDC(None::<HWND>);
            let memoria = CreateCompatibleDC(Some(pantalla));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut puntos = std::ptr::null_mut();
            let mapa = CreateDIBSection(Some(memoria), &info, DIB_RGB_COLORS, &mut puntos, None, 0)
                .expect("sin memoria para copiar la pantalla");
            SelectObject(memoria, mapa.into());
            Self { pantalla, memoria, puntos: puntos.cast(), ancho: w as usize, alto: h as usize }
        }
    }

    fn grabar(&mut self, rato: Duration, empezar: impl FnOnce()) -> Grabacion {
        let mut cuadros = vec![(reloj(), self.copiar().to_vec())];
        let (inicio, desde) = (reloj(), Instant::now());
        empezar();
        while desde.elapsed() < rato {
            let nuevo = self.copiar();
            if cuadros.last().is_none_or(|c: &(i64, Vec<u8>)| c.1 != nuevo) {
                if cuadros.len() == MAXIMO {
                    cuadros.pop();
                }
                cuadros.push((reloj(), nuevo.to_vec()));
            }
        }
        let (ancho, alto, metodo) = (self.ancho, self.alto, "copia GDI");
        Grabacion { cuadros, ancho, alto, inicio, perdidos: 0, metodo }
    }

    fn copiar(&mut self) -> &[u8] {
        let (w, h) = (self.ancho as i32, self.alto as i32);
        // SAFETY: `puntos` es el mapa creado en `nueva`, de ancho × alto × 4 bytes.
        unsafe {
            _ = BitBlt(self.memoria, 0, 0, w, h, Some(self.pantalla), 0, 0, SRCCOPY);
            _ = GdiFlush();
            std::slice::from_raw_parts(self.puntos, self.ancho * self.alto * 4)
        }
    }

    fn mirar(&mut self) -> Cuadro {
        let (ancho, alto) = (self.ancho, self.alto);
        let datos = self.copiar();
        let momento = reloj();
        analizar(&Captura { datos, paso: ancho * 4, ancho, alto }, momento)
    }
}
