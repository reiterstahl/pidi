//! El aviso de la firma, como imagen: lo que Pidi muestra mientras se elige dónde va.

use crate::firma::{DISENO, Documento, Leida, huella};
use esign_motor::aviso::{Datos, Momento, dibujar};
use esign_motor::pdf::{Cambio, flujo, nuevo};
use esign_motor::persona::Persona;
use esign_motor::{R, ahora};
use lopdf::{Dictionary, Object};
use pidi_nucleo::complemento::Dibujo;
use pidi_nucleo::vista::{Encuadre, Pieza, Puesto};
use pidi_nucleo::{Fallo, Motor};
use std::fs::File;
use std::io::{Seek, Write};
use std::path::Path;

/// Más grande de lo que casi siempre se ve: achicarlo se nota menos que agrandarlo.
const PIXELES_POR_PUNTO: f32 = 4.0;

/// Un PDF de una página con solo el aviso, que ocupa todo el recuadro.
fn pagina_suelta(datos: &Datos) -> R<Vec<u8>> {
    let (ancho, alto) = DISENO.formato.medidas();
    let mut objetos = dibujar(&DISENO, datos, 0).objetos(5)?;
    let pagina = format!(
        "<</Type /Page /Parent 2 0 R /MediaBox [0 0 {ancho} {alto}] /Contents 4 0 R \
         /Resources <</XObject <</Aviso 5 0 R>>>>>>"
    );
    for (numero, cuerpo) in [
        (1, b"<</Type /Catalog /Pages 2 0 R>>".to_vec()),
        (2, b"<</Type /Pages /Kids [3 0 R] /Count 1>>".to_vec()),
        (3, pagina.into_bytes()),
        (4, flujo(Dictionary::new(), b"/Aviso Do")),
    ] {
        objetos.push(Cambio { numero, generacion: 0, cuerpo });
    }
    nuevo(objetos, Dictionary::from_iter([("Root", Object::Reference((1, 0)))]))
}

/// Un archivo sin nombre. Lleva los datos de quien firma: no tiene que quedar en el disco.
fn sin_nombre(contenido: &[u8]) -> std::io::Result<File> {
    let ruta = std::env::temp_dir().join(format!("pidi-aviso-{}.tmp", std::process::id()));
    let mut f = File::options().read(true).write(true).create_new(true).open(&ruta)?;
    std::fs::remove_file(&ruta)?;
    f.write_all(contenido)?;
    f.rewind()?;
    Ok(f)
}

fn pixeles(motor: &Motor, pdf: &[u8]) -> Result<Dibujo, Fallo> {
    let f = sin_nombre(pdf).map_err(|e| Fallo::Lectura(e.to_string()))?;
    let mut d = motor.abrir_archivo(f, None)?;
    let (w, h) = d.hoja(0)?;
    let medida = |v: f32| (v * PIXELES_POR_PUNTO).round() as i32;
    let (ancho, alto, escala) = (medida(w), medida(h), PIXELES_POR_PUNTO);
    let puesto = Puesto { pagina: 0, lugar: Encuadre { escala, x: 0, y: 0, ancho, alto } };
    let pieza = Pieza { pagina: 0, escala, x: 0, y: 0, ancho, alto };
    let m = d.dibujar(&puesto, &pieza, &|| false)?.ok_or(Fallo::Pagina(0))?;
    Ok(Dibujo { ancho: m.ancho, alto: m.alto, pixeles: m.pixeles })
}

/// Cómo se va a ver, con los datos de la tarjeta y la hora de ahora. La definitiva la pone la firma.
pub fn del_aviso(pdfium: &Path, d: &Documento, leida: &Leida) -> R<((f32, f32), Dibujo)> {
    dibujado(pdfium, d, &leida.persona, Momento::Firma(ahora()), &leida.cadena)
}

/// Lo mismo, para firmar con el teléfono: con lo que escribió la persona.
pub fn para_telefono(pdfium: &Path, d: &Documento, p: &Persona) -> R<((f32, f32), Dibujo)> {
    // La misma cadena que pone el motor al preparar la copia.
    let cadena = ["Raíz nacional de Costa Rica", "Política persona física", "CA SINPE"];
    dibujado(pdfium, d, p, Momento::Solicitud(ahora()), &cadena.map(String::from))
}

fn dibujado(
    pdfium: &Path,
    d: &Documento,
    persona: &Persona,
    momento: Momento,
    cadena: &[String],
) -> R<((f32, f32), Dibujo)> {
    let datos = Datos {
        nombre: persona.nombre.clone(),
        identificacion: persona.identificacion.clone(),
        tipo: persona.tipo.clone(),
        huella: huella(d),
        momento,
        razon: String::new(),
        cadena: cadena.to_vec(),
        muestra: false,
    };
    let motor = Motor::cargar(pdfium).map_err(|e| format!("{e:?}"))?;
    let dibujo = pixeles(&motor, &pagina_suelta(&datos)?).map_err(|e| format!("{e:?}"))?;
    let (ancho, alto) = DISENO.formato.medidas();
    Ok(((ancho as f32, alto as f32), dibujo))
}
