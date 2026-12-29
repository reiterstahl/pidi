//! Lo que dice Pidi está en el núcleo. Acá, solo lo que es de la versión para Mac.

pub use pidi_nucleo::textos::*;

macro_rules! frases {
    ($($nombre:ident: $es:literal, $en:literal;)*) => {
        $(pub fn $nombre() -> &'static str { segun($es, $en) })*
    };
}

frases! {
    archivo: "Archivo", "File";
    edicion: "Edición", "Edit";
    ver: "Ver", "View";
    ir: "Ir", "Go";
    ventana: "Ventana", "Window";
    acerca: "Acerca de Pidi", "About Pidi";
    servicios: "Servicios", "Services";
    mostrar_todo: "Mostrar todo", "Show All";
    recientes: "Abrir recientes", "Open Recent";
    borrar_recientes: "Borrar menú", "Clear Menu";
    todo_al_frente: "Traer todo al frente", "Bring All to Front";
    ayuda: "Ayuda", "Help";
    la_web: "Pidi en la web", "Pidi on the Web";
    pagina_web: "https://pidi.centeran.com/es/", "https://pidi.centeran.com/";
    ocultar: "Ocultar Pidi", "Hide Pidi";
    ocultar_los_demas: "Ocultar los demás", "Hide Others";
    salir: "Salir de Pidi", "Quit Pidi";
    cortar: "Cortar", "Cut";
    pegar: "Pegar", "Paste";
    siguiente_resultado: "Resultado siguiente", "Next Result";
    resultado_anterior: "Resultado anterior", "Previous Result";
    minimizar: "Minimizar", "Minimize";
    pantalla_completa: "Pantalla completa", "Full Screen";
    tamano_real: "Tamaño real", "Actual Size";
    primera: "Primera página", "First Page";
    ultima: "Última página", "Last Page";
    ir_a: "Ir a la página…", "Go to Page…";
    pagina_actual: "Página", "Page";
    firmado: "Este documento tiene una firma digital", "This document has a digital signature";
    sin_comprobar: "Pidi para Mac todavía no puede comprobarla.",
        "Pidi for Mac cannot check it yet.";
    entendido: "Entendido", "OK";
}

/// El nombre de un renglón del menú, sin el atajo que lleva en Windows.
pub fn sin_atajo(renglon: &str) -> &str {
    renglon.split('\t').next().unwrap_or(renglon)
}
