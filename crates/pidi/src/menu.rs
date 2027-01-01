//! El menú del clic derecho: lo poco que se puede elegir, sin ventana de opciones.

use crate::app::Accion;
use crate::preferencias::Preferencias;
use crate::{firmador, predeterminado, textos};
use pidi_nucleo::tienda;
use pidi_nucleo::vista::Presentacion;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result, w};

// En el mismo orden que sus nombres en `textos`.
const PRESENTACIONES: [Presentacion; 4] = [
    Presentacion { continua: false, doble: false },
    Presentacion { continua: true, doble: false },
    Presentacion { continua: false, doble: true },
    Presentacion { continua: true, doble: true },
];

/// Lo que decide qué renglones se pueden elegir.
pub struct Situacion {
    pub hay_documento: bool,
    pub hay_seleccion: bool,
    /// El documento trae un índice.
    pub hay_indice: bool,
    pub gustos: Preferencias,
}

/// Atiende mensajes hasta que se elige algo, así que debe llamarse con `App` libre.
pub fn elegir(hwnd: HWND, donde: POINT, s: &Situacion) -> Option<Accion> {
    let mut acciones = Vec::new();
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let elegido = armar(menu, s, &mut acciones).map(|()| {
            let opciones = TPM_RETURNCMD | TPM_RIGHTBUTTON;
            TrackPopupMenu(menu, opciones, donde.x, donde.y, None, hwnd, None).0 as usize
        });
        _ = DestroyMenu(menu);
        acciones.get(elegido.ok()?.checked_sub(1)?).copied()
    }
}

/// El número de cada renglón es su lugar en `acciones`, contando desde 1.
fn armar(m: HMENU, s: &Situacion, acciones: &mut Vec<Accion>) -> Result<()> {
    let (hay, p) = (s.hay_documento, &s.gustos);
    let mut renglon = |texto: &str, activo: bool, a: Accion| {
        acciones.push(a);
        let modo = if activo { MF_ENABLED } else { MF_GRAYED };
        unsafe { AppendMenuW(m, MF_STRING | modo, acciones.len(), &HSTRING::from(texto))? };
        Result::Ok(acciones.len() as u32)
    };
    let separar = || unsafe { AppendMenuW(m, MF_SEPARATOR, 0, w!("")) };
    renglon(textos::menu_abrir(), true, Accion::Abrir)?;
    renglon(textos::menu_guardar(), hay, Accion::GuardarComo)?;
    renglon(textos::menu_imprimir(), hay, Accion::Imprimir)?;
    renglon(textos::menu_buscar(), hay, Accion::Buscar)?;
    if s.hay_indice {
        let n = renglon(textos::menu_marcadores(), true, Accion::Marcadores)?;
        let modo = if p.marcadores { MF_CHECKED } else { MF_UNCHECKED };
        unsafe { CheckMenuItem(m, n, (MF_BYCOMMAND | modo).0) };
    }
    // Quien solo lee no se entera de que se puede.
    let firma = firmador::ofrecido().is_some();
    if firma {
        renglon(textos::menu_firmar(), hay, Accion::Firmar)?;
    }
    separar()?;
    renglon(textos::menu_copiar(), s.hay_seleccion, Accion::Copiar)?;
    renglon(textos::menu_todo(), hay, Accion::SeleccionarTodo)?;
    separar()?;
    let mut lugares = [0; 4];
    for ((texto, p), n) in
        textos::presentaciones().into_iter().zip(PRESENTACIONES).zip(&mut lugares)
    {
        *n = renglon(texto, true, Accion::Presentar(p))?;
    }
    if let Some(i) = PRESENTACIONES.iter().position(|o| *o == p.presentacion) {
        let marcado = MF_BYCOMMAND.0;
        unsafe { CheckMenuRadioItem(m, lugares[0], lugares[3], lugares[i], marcado)? };
    }
    separar()?;
    // Lo que el instalador pregunta en una casilla, en la Store se elige acá.
    let elegir_firma = tienda::familia().is_some() && firmador::instalado().is_some();
    for (texto, si, a) in [
        (textos::menu_suave(), p.suave, Accion::AlternarSuave),
        (textos::menu_efecto(), p.efecto, Accion::AlternarEfecto),
    ]
    .into_iter()
    .chain(elegir_firma.then_some((
        textos::menu_firma_digital(),
        firma,
        Accion::AlternarFirmaDigital,
    ))) {
        let n = renglon(texto, true, a)?;
        let modo = if si { MF_CHECKED } else { MF_UNCHECKED };
        unsafe { CheckMenuItem(m, n, (MF_BYCOMMAND | modo).0) };
    }
    separar()?;
    if predeterminado::falta() {
        renglon(textos::menu_predeterminado(), true, Accion::Predeterminado)?;
    }
    renglon(textos::menu_cerrar(), true, Accion::Cerrar)?;
    separar()?;
    let version = format!("Pidi {} · {}", env!("CARGO_PKG_VERSION"), textos::ver_si_hay_nueva());
    renglon(&version, true, Accion::VerSiHayNueva)?;
    Ok(())
}
