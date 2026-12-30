//! Lo que Pidi recuerda entre una vez y otra, en `HKCU\\Software\\Pidi`.

use pidi_nucleo::complemento::Medio;
use pidi_nucleo::vista::Presentacion;
use windows::Win32::Globalization::GetUserDefaultGeoName;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

const CLAVE: PCWSTR = w!("Software\\Pidi");
const PRESENTACION: PCWSTR = w!("Presentacion");
const SUAVE: PCWSTR = w!("DesplazamientoSuave");
const MARCADORES: PCWSTR = w!("Marcadores");
const EFECTO: PCWSTR = w!("EfectoApertura");
const FIRMA_DIGITAL: PCWSTR = w!("FirmaDigital");

#[derive(Clone, Copy)]
pub struct Preferencias {
    pub presentacion: Presentacion,
    /// Moverse por el documento deslizándose, en vez de a saltos.
    pub suave: bool,
    /// Al abrir, la página crece desde el doble clic.
    pub efecto: bool,
    /// Si el documento trae un índice, se ve al lado de la página.
    pub marcadores: bool,
}

/// De fábrica, nada puede demorar la primera página.
impl Default for Preferencias {
    fn default() -> Self {
        Self { presentacion: Presentacion::default(), suave: true, efecto: false, marcadores: true }
    }
}

pub fn leer() -> Preferencias {
    let p = numero(PRESENTACION).unwrap_or(0);
    let d = Preferencias::default();
    Preferencias {
        presentacion: Presentacion { continua: p & 1 != 0, doble: p & 2 != 0 },
        suave: numero(SUAVE).map_or_else(con_animaciones, |v| v != 0),
        efecto: numero(EFECTO).map_or(d.efecto, |v| v != 0),
        marcadores: numero(MARCADORES).map_or(d.marcadores, |v| v != 0),
    }
}

pub fn guardar(p: &Preferencias) {
    let s = p.presentacion;
    anotar(PRESENTACION, s.continua as u32 | (s.doble as u32) << 1);
    anotar(SUAVE, p.suave as u32);
    anotar(EFECTO, p.efecto as u32);
    anotar(MARCADORES, p.marcadores as u32);
}

/// Si se ofrece firmar, cuando Pidi vino de la Store: ahí el complemento está siempre, y solo les sirve
/// a quienes tienen la firma digital de Costa Rica. De fábrica, según la región que diga Windows.
pub fn firma_digital() -> bool {
    numero(FIRMA_DIGITAL).map_or_else(en_costa_rica, |v| v != 0)
}

pub fn guardar_firma_digital(si: bool) {
    anotar(FIRMA_DIGITAL, si as u32);
}

fn en_costa_rica() -> bool {
    let mut b = [0u16; 8];
    let n = unsafe { GetUserDefaultGeoName(&mut b) };
    n == 3 && b[..2] == [b'C' as u16, b'R' as u16]
}

/// Con qué se firmó la última vez. Lo recuerda el complemento, que igual es quien decide: acá solo
/// evita mostrar uno y cambiarlo enseguida por el otro.
pub fn medio_de_firma() -> Medio {
    let (mut b, mut largo) = ([0u16; 16], 32u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Pidi\\Firma"),
            w!("Medio"),
            RRF_RT_REG_SZ,
            None,
            Some(b.as_mut_ptr().cast()),
            Some(&mut largo),
        )
    };
    let n = b.iter().position(|&c| c == 0).unwrap_or(0);
    let medio = String::from_utf16_lossy(&b[..n]).parse().ok();
    medio.filter(|_| r.is_ok()).unwrap_or_default()
}

/// «Efectos de animación», en la configuración de Windows.
pub fn con_animaciones() -> bool {
    let mut si = BOOL::from(true);
    unsafe {
        let valor = Some((&raw mut si).cast());
        _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, valor, Default::default());
    }
    si.as_bool()
}

fn numero(nombre: PCWSTR) -> Option<u32> {
    let (mut v, mut largo) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            CLAVE,
            nombre,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut largo),
        )
    };
    r.is_ok().then_some(v)
}

fn anotar(nombre: PCWSTR, v: u32) {
    let dato = Some((&raw const v).cast());
    unsafe { _ = RegSetKeyValueW(HKEY_CURRENT_USER, CLAVE, nombre, REG_DWORD.0, dato, 4) };
}
