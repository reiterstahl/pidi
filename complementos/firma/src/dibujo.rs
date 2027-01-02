//! El aviso de la firma, como imagen: lo que Pidi muestra mientras se elige dónde va.

use crate::disenos::{self, FORMATO};
use crate::firma::{Documento, Leida, huella};
use esign_motor::aviso::{Datos, Diseno, Momento, dibujar};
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
/// Para elegir entre todos se ven chicos.
const DE_MUESTRA: f32 = 1.5;

/// Un PDF de una página con solo el aviso, que ocupa todo el recuadro. La hoja es blanca o negra.
fn pagina_suelta(diseno: &Diseno, datos: &Datos, blanca: bool) -> R<Vec<u8>> {
    let (ancho, alto) = diseno.formato.medidas();
    let hoja = if blanca { String::new() } else { format!("q 0 g 0 0 {ancho} {alto} re f Q ") };
    let mut objetos = dibujar(diseno, datos, 0).objetos(5)?;
    let nombre = |n: &str| Object::Name(n.as_bytes().to_vec());
    let objeto = |n: u32| Object::Reference((n, 0));
    let catalogo = [("Type", nombre("Catalog")), ("Pages", objeto(2))];
    let paginas =
        [("Type", nombre("Pages")), ("Kids", vec![objeto(3)].into()), ("Count", 1.into())];
    let aviso = Dictionary::from_iter([("Aviso", objeto(5))]);
    let pagina = [
        ("Type", nombre("Page")),
        ("Parent", objeto(2)),
        ("MediaBox", [0.0, 0.0, ancho, alto].map(Object::Real).to_vec().into()),
        ("Contents", objeto(4)),
        ("Resources", Dictionary::from_iter([("XObject", Object::Dictionary(aviso))]).into()),
    ];
    for (numero, cuerpo) in [
        (1, Dictionary::from_iter(catalogo).into()),
        (2, Dictionary::from_iter(paginas).into()),
        (3, Dictionary::from_iter(pagina).into()),
        (4, flujo(Dictionary::new(), hoja + "/Aviso Do")),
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

fn pixeles(motor: &Motor, pdf: &[u8], escala: f32) -> Result<Dibujo, Fallo> {
    let f = sin_nombre(pdf).map_err(|e| Fallo::Lectura(e.to_string()))?;
    let mut d = motor.abrir_archivo(f, None)?;
    let (w, h) = d.hoja(0)?;
    let medida = |v: f32| (v * escala).round() as i32;
    let (ancho, alto) = (medida(w), medida(h));
    let puesto = Puesto { pagina: 0, lugar: Encuadre { escala, x: 0, y: 0, ancho, alto } };
    let pieza = Pieza { pagina: 0, escala, x: 0, y: 0, ancho, alto };
    let m = d.dibujar(&puesto, &pieza, &|| false)?.ok_or(Fallo::Pagina(0))?;
    Ok(Dibujo { ancho: m.ancho, alto: m.alto, pixeles: m.pixeles })
}

/// Lo que el aviso dice, y con eso se lo puede dibujar en cualquier diseño.
#[derive(Clone)]
pub struct Aviso(Datos);

impl Aviso {
    /// Con los datos de la tarjeta y la hora de ahora. La definitiva la pone la firma.
    pub fn con_tarjeta(d: &Documento, leida: &Leida) -> Self {
        Self::nuevo(d, &leida.persona, Momento::Firma(ahora()), leida.cadena.clone())
    }

    /// Lo mismo, para firmar con el teléfono: con lo que escribió la persona.
    pub fn con_telefono(d: &Documento, p: &Persona) -> Self {
        // La misma cadena que pone el motor al preparar la copia.
        let cadena = ["Raíz nacional de Costa Rica", "Política persona física", "CA SINPE"];
        Self::nuevo(d, p, Momento::Solicitud(ahora()), cadena.map(String::from).to_vec())
    }

    fn nuevo(d: &Documento, p: &Persona, momento: Momento, cadena: Vec<String>) -> Self {
        Self(Datos {
            nombre: p.nombre.clone(),
            identificacion: p.identificacion.clone(),
            tipo: p.tipo.clone(),
            huella: huella(d),
            momento,
            razon: String::new(),
            cadena,
            muestra: false,
        })
    }

    /// Una hoja del tamaño del aviso, con el aviso y nada detrás: para quien lo dibuja con otra cosa.
    pub fn suelto(&self, diseno: usize) -> R<Vec<u8>> {
        pagina_suelta(&disenos::cual(diseno), &self.0, true)
    }

    /// Como se va a ver sobre la página, con lo que mide en puntos.
    pub fn dibujar(&self, pdfium: &Path, diseno: usize) -> R<((f32, f32), Dibujo)> {
        let (ancho, alto) = FORMATO.medidas();
        let d = self.a_escala(pdfium, &disenos::cual(diseno), PIXELES_POR_PUNTO)?;
        Ok(((ancho as f32, alto as f32), d))
    }

    /// En chico, para elegirlo.
    pub fn muestra(&self, pdfium: &Path, diseno: usize) -> R<Dibujo> {
        self.a_escala(pdfium, &disenos::cual(diseno), DE_MUESTRA)
    }

    /// Con un diseño que todavía no es de los que se pueden elegir, a tantos píxeles por punto.
    pub fn a_escala(&self, pdfium: &Path, diseno: &Diseno, escala: f32) -> R<Dibujo> {
        let [blanca, negra] = [true, false].map(|b| pagina_suelta(diseno, &self.0, b));
        // Uno a la vez: quien necesite otro espera solo por este.
        let motor = Motor::cargar(pdfium).map_err(|e| format!("{e:?}"))?;
        let en = |pdf: &[u8]| pixeles(&motor, pdf, escala).map_err(|e| format!("{e:?}"));
        let (mut d, oscuro) = (en(&blanca?)?, en(&negra?)?);
        // Donde el aviso no tapa, una hoja sale blanca y la otra negra.
        let (puntos, oscuros) =
            (d.pixeles.as_chunks_mut::<4>().0, oscuro.pixeles.as_chunks::<4>().0);
        for (p, o) in puntos.iter_mut().zip(oscuros) {
            p[3] = 255 - p[1].saturating_sub(o[1]);
        }
        Ok(d)
    }
}
