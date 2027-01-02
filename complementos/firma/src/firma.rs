//! Firmar un PDF con la tarjeta. El trabajo lo hace el motor de eSign; acá se decide qué firmar, dónde
//! guardarlo y qué decir cuando algo falla.

use crate::mundo;
use esign_motor::aviso::Diseno;
use esign_motor::firmar::{self, Avance, AvisoEnPagina, Etapas, Opciones};
use esign_motor::pagina::{Pagina, Recuadro, admite_firmas};
use esign_motor::pdf::Pdf;
use esign_motor::persona::{Persona, cadena};
use esign_motor::tarjeta::{Motivo, Problema, Tarjeta};
use esign_motor::{R, sistema};
use pidi_nucleo::complemento::{Edicion, Sitio};
use std::error::Error;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use zeroize::Zeroizing;

/// El controlador de la tarjeta no admite dos usos a la vez.
static LECTOR: Mutex<()> = Mutex::new(());

/// Por qué no se pudo firmar. Cada uno tiene su texto en `textos`.
#[derive(Clone, Debug, PartialEq)]
pub enum Fallo {
    NoSeLee,
    /// El archivo ya no es el que Pidi abrió.
    Cambio,
    /// Con un cifrado que el motor no sabe continuar.
    Protegido,
    /// Quien le puso la contraseña no deja firmarlo.
    NoPermite,
    /// Con el teléfono no se puede si tiene contraseña.
    ConClave,
    /// Quien lo certificó no permite otra firma.
    NoAdmite,
    PdfRaro(String),
    SinControlador,
    SinTarjeta,
    VariasTarjetas,
    /// No se pudo hablar con la tarjeta.
    Lector(String),
    /// Hay otra tarjeta que la que se mostró.
    OtraTarjeta,
    PinMal,
    PinBloqueado,
    PinVencido,
    CertificadoVencido,
    CertificadoAnulado,
    /// No se llegó hasta la raíz nacional: sin conexión, o con un controlador viejo.
    SinCadena,
    /// Los servicios que confirman el certificado o sellan la hora no contestaron.
    SinServicio(String),
    /// Con el teléfono no se puede agregar otra firma.
    YaFirmado,
    /// Aprobó otra persona, o los datos que se escribieron no son los del certificado.
    OtraPersona,
    /// Firmó quien tenía que firmar, y su certificado trae este otro nombre.
    OtroNombre(String),
    /// La copia que devolvió GAUDI no es la que se le dio.
    CopiaCambiada(String),
    /// La copia que devolvió GAUDI está firmada, pero la firma no se puede dar por buena.
    NoVale(String),
    /// El archivo que se eligió no tiene ninguna firma.
    SinFirma,
    /// La carpeta no deja guardar.
    NoSeGuarda,
    YaExiste,
    Otro(String),
}

impl Fallo {
    /// Lo que puede fallar al comprobar lo que devolvió GAUDI. Se hace sin conexión.
    pub(crate) fn de_gaudi(e: &(dyn Error + 'static)) -> Self {
        let s = e.to_string();
        let dice = |t: &str| s.contains(t);
        if dice("difiere del aviso") {
            Self::OtraPersona
        } else if ["cambió el documento", "cambios posteriores", "debe corresponder"]
            .into_iter()
            .any(dice)
        {
            Self::CopiaCambiada(s)
        } else if dice("está REVOCADO") {
            Self::CertificadoAnulado
        } else {
            Self::NoVale(s)
        }
    }

    /// El motor explica casi todo con palabras: acá se reconocen las que piden un texto propio.
    pub(crate) fn de(e: &(dyn Error + 'static)) -> Self {
        let s = e.to_string();
        let dice = |t: &str| s.contains(t);
        match Problema::motivo_de(e) {
            Some(Motivo::Pin) => return Self::PinMal,
            Some(Motivo::PinInutil) if dice("venció") => return Self::PinVencido,
            Some(Motivo::PinInutil) => return Self::PinBloqueado,
            Some(Motivo::SinTarjeta) => {
                return if dice("controlador de la tarjeta") {
                    Self::SinControlador
                } else if dice("más de un certificado") {
                    Self::VariasTarjetas
                } else if dice("No se detectó") {
                    Self::SinTarjeta
                } else if dice("La tarjeta cambió") {
                    Self::OtraTarjeta
                } else {
                    // Entre paréntesis viene lo que dijo el controlador.
                    let detalle = s.rsplit_once('(').map(|p| p.1.trim_end_matches(')'));
                    Self::Lector(detalle.unwrap_or_default().into())
                };
            }
            None => {}
        }
        if dice("PIN de la tarjeta está bloqueado") {
            Self::PinBloqueado
        } else if dice("Quien protegió") {
            Self::NoPermite
        } else if dice("protegido o cifrado")
            || dice("contraseña del PDF")
            || dice("del PDF cifrado")
        {
            Self::Protegido
        } else if dice("quien lo certificó") {
            Self::NoAdmite
        } else if dice("período de validez") {
            Self::CertificadoVencido
        } else if dice("está REVOCADO") {
            Self::CertificadoAnulado
        } else if dice("quién emitió") || dice("no es de confianza") {
            Self::SinCadena
        } else if ["Sin respuesta de", "No se pudo bajar", "siga vigente", "servicio de sellos"]
            .into_iter()
            .any(dice)
        {
            Self::SinServicio(s)
        } else if dice("Ya existe un archivo") {
            Self::YaExiste
        } else {
            Self::Otro(s)
        }
    }

    /// Si puede salir bien con solo probar otra vez, quizá después de tocar algo.
    pub fn insistir(&self) -> bool {
        !matches!(
            self,
            Self::Cambio
                | Self::Protegido
                | Self::NoPermite
                | Self::ConClave
                | Self::NoAdmite
                | Self::PdfRaro(_)
                | Self::NoSeLee
                | Self::YaFirmado
        )
    }
}

/// Si el motor entrara en pánico con un PDF muy roto, es un problema más y no el fin del programa.
pub(crate) fn a_salvo<T>(f: impl FnOnce() -> Result<T, Fallo>) -> Result<T, Fallo> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| Err(Fallo::Otro(String::new())))
}

pub struct Documento {
    pub ruta: PathBuf,
    pub(crate) contenido: Vec<u8>,
    /// Vacía si no hizo falta para abrirlo.
    clave: Zeroizing<String>,
}

impl Documento {
    /// Lo lee una sola vez: se firma exactamente eso, aunque el archivo cambie después. Tiene que ser
    /// lo mismo que Pidi está mostrando. La copia firmada queda con la misma contraseña.
    pub fn leer(ruta: &Path, edicion: Option<Edicion>, clave: &str) -> Result<Self, Fallo> {
        let mut contenido = Vec::new();
        let mut leer = || -> std::io::Result<Edicion> {
            let mut f = File::open(ruta)?;
            let antes = Edicion::del_archivo(&f)?;
            f.read_to_end(&mut contenido)?;
            Ok(antes)
        };
        let leida = leer().map_err(|_| Fallo::NoSeLee)?;
        if contenido.len() as u64 != leida.largo() || edicion.is_some_and(|e| e != leida) {
            return Err(Fallo::Cambio);
        }
        Self::nuevo(ruta, contenido, clave)
    }

    /// Uno que ya está en la memoria. Quien lo leyó responde por que sea el que se está viendo.
    pub fn nuevo(ruta: &Path, contenido: Vec<u8>, clave: &str) -> Result<Self, Fallo> {
        let d = Self { ruta: ruta.into(), contenido, clave: Zeroizing::new(clave.into()) };
        a_salvo(|| {
            let pdf = d.pdf().map_err(|e| match Fallo::de(&*e) {
                Fallo::Otro(s) => Fallo::PdfRaro(s),
                f => f,
            })?;
            admite_firmas(&pdf).map_err(|e| Fallo::de(&*e))
        })?;
        Ok(d)
    }

    pub(crate) fn pdf(&self) -> R<Pdf> {
        Pdf::abrir_con(self.contenido.clone(), Some(&self.clave))
    }
}

/// La tarjeta que se le mostró a la persona.
#[derive(Clone, Debug)]
pub struct Leida {
    pub persona: Persona,
    pub cadena: Vec<String>,
    certificado: Vec<u8>,
    pub pin: Intentos,
}

/// Lo que dice la tarjeta de los intentos de PIN.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intentos {
    Todos,
    /// Ya hubo uno mal.
    Menos,
    /// Otro más y se bloquea.
    Uno,
}

fn detectar() -> R<Tarjeta> {
    Tarjeta::detectar(mundo::modulo()).or_else(|_| {
        // El lector puede tardar un momento en reconocer la tarjeta. Todavía no se usó el PIN.
        std::thread::sleep(Duration::from_millis(350));
        Tarjeta::detectar(mundo::modulo())
    })
}

pub fn leer_tarjeta() -> Result<Leida, Fallo> {
    let _turno = LECTOR.lock().unwrap_or_else(PoisonError::into_inner);
    let leer = || -> R<Leida> {
        let t = detectar()?;
        let pin = match t.aviso_de_pin()? {
            None => Intentos::Todos,
            Some(s) if s.contains("un solo intento") => Intentos::Uno,
            Some(_) => Intentos::Menos,
        };
        Ok(Leida {
            persona: Persona::del_certificado(&t.certificado)?,
            cadena: cadena(&t.certificado),
            certificado: t.certificado.der.clone(),
            pin,
        })
    };
    a_salvo(|| leer().map_err(|e| Fallo::de(&*e)))
}

/// `contrato-firmado.pdf`, o con un número si ya existe.
pub fn destino_para(origen: &Path) -> PathBuf {
    let base = origen.file_stem().unwrap_or_default().to_string_lossy();
    // Al firmar una copia ya firmada no hace falta repetirlo.
    let numero =
        |s: &str| s.is_empty() || s.strip_prefix('-').is_some_and(|n| n.parse::<u32>().is_ok());
    let base = match base.rsplit_once("-firmado") {
        Some((antes, resto)) if numero(resto) => antes,
        _ => &base,
    };
    (1..)
        .map(|n| if n == 1 { String::new() } else { format!("-{n}") })
        .map(|n| origen.with_file_name(format!("{base}-firmado{n}.pdf")))
        .find(|r| !r.exists())
        .expect("siempre hay un nombre libre")
}

/// Mejor saberlo antes de usar el PIN.
pub(crate) fn se_puede_guardar(destino: &Path) -> Result<(), Fallo> {
    if destino.exists() {
        return Err(Fallo::YaExiste);
    }
    let prueba = destino.with_file_name(format!(".pidi-{}.tmp", std::process::id()));
    File::options()
        .write(true)
        .create_new(true)
        .open(&prueba)
        .and_then(|f| {
            drop(f);
            std::fs::remove_file(&prueba)
        })
        .map_err(|_| Fallo::NoSeGuarda)
}

/// Firma y guarda la copia, entera o nada. El original no se toca. El PIN se manda una sola vez.
pub fn firmar(
    d: &Documento,
    leida: &Leida,
    pin: &str,
    diseno: &Diseno,
    sitio: Sitio,
    destino: &Path,
    avance: &dyn Fn(Avance),
) -> Result<(), Fallo> {
    se_puede_guardar(destino)?;
    let _turno = LECTOR.lock().unwrap_or_else(PoisonError::into_inner);
    a_salvo(|| {
        let firmado =
            con_tarjeta(d, leida, pin, diseno, sitio, avance).map_err(|e| Fallo::de(&*e))?;
        sistema::guardar_firmado(&firmado, destino, &d.ruta).map_err(|e| match Fallo::de(&*e) {
            Fallo::YaExiste => Fallo::YaExiste,
            _ => Fallo::NoSeGuarda,
        })
    })
}

fn con_tarjeta(
    d: &Documento,
    leida: &Leida,
    pin: &str,
    diseno: &Diseno,
    s: Sitio,
    avance: &dyn Fn(Avance),
) -> R<Vec<u8>> {
    let tarjeta = detectar()?;
    if tarjeta.certificado.der != leida.certificado {
        return Err(Problema::otra_tarjeta());
    }
    let medidas = Pagina::leer(&d.pdf()?, s.pagina)?.medidas();
    let (x, y, escala) = (s.x.into(), s.y.into(), s.escala.into());
    let recuadro = Recuadro::ubicar(diseno.formato, x, y, escala, medidas);
    let (red, raices, tsa) = (mundo::red(), mundo::raices()?, mundo::tsa());
    let opciones = Opciones {
        red: &red,
        raices: &raices,
        tsa: &tsa,
        clave: Some(&d.clave),
        razon: None,
        aviso: Some(AvisoEnPagina { diseno, pagina: s.pagina, recuadro, mostrar_razon: false }),
        avance: Some(avance),
    };
    let (contenido, pin) = (d.contenido.clone(), firmar::pin(pin));
    firmar::firmar(contenido, &tarjeta, pin, &opciones, &mut Etapas::default())
}

/// La huella que lleva dibujada el aviso.
pub fn huella(d: &Documento) -> [u8; 32] {
    use sha2::Digest;
    sha2::Sha256::digest(&d.contenido).into()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn elige_un_nombre_libre() {
        let carpeta = std::env::temp_dir().join(format!("pidi-destino-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let en = |n: &str| carpeta.join(n);
        assert_eq!(destino_para(&en("a.b.PDF")), en("a.b-firmado.pdf"));
        std::fs::write(en("a.b-firmado.pdf"), b"").unwrap();
        assert_eq!(destino_para(&en("a.b.PDF")), en("a.b-firmado-2.pdf"));
        // Otra firma sobre la copia firmada.
        assert_eq!(destino_para(&en("a.b-firmado.pdf")), en("a.b-firmado-2.pdf"));
        assert_eq!(destino_para(&en("a.b-firmado-2.pdf")), en("a.b-firmado-2.pdf"));
        assert_eq!(destino_para(&en("a-firmado-por-é.pdf")), en("a-firmado-por-é-firmado.pdf"));
        assert_eq!(destino_para(&en("a-firmadoñ.pdf")), en("a-firmadoñ-firmado.pdf"));
        assert_eq!(se_puede_guardar(&en("a.b-firmado.pdf")), Err(Fallo::YaExiste));
        assert_eq!(se_puede_guardar(&en("a.b-firmado-2.pdf")), Ok(()));
        assert_eq!(se_puede_guardar(&en("no/existe.pdf")), Err(Fallo::NoSeGuarda));
        assert_eq!(std::fs::read_dir(&carpeta).unwrap().count(), 1);
        std::fs::remove_dir_all(carpeta).unwrap();
    }

    #[test]
    fn solo_firma_lo_que_pidi_mostro() {
        let muestras = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../muestras"));
        let ruta = muestras.join("factura.pdf");
        let edicion = Edicion::del_archivo(&File::open(&ruta).unwrap()).unwrap();
        assert!(Documento::leer(&ruta, Some(edicion), "").is_ok());
        let otra = "7:7".parse().unwrap();
        assert_eq!(Documento::leer(&ruta, Some(otra), "").err(), Some(Fallo::Cambio));
        let leer = |n: &str, clave| Documento::leer(&muestras.join(n), None, clave);
        assert_eq!(leer("nada.pdf", "").err(), Some(Fallo::NoSeLee));
        // Con contraseña, si es la que corresponde y quien se la puso deja firmarlo.
        assert_eq!(leer("protegido.pdf", "").err(), Some(Fallo::Protegido));
        assert_eq!(leer("protegido.pdf", "otra").err(), Some(Fallo::Protegido));
        assert_eq!(leer("sin-permisos.pdf", "").err(), Some(Fallo::NoPermite));
        for (nombre, clave) in
            [("protegido.pdf", "pidi"), ("protegido.pdf", "dueno"), ("sin-permisos.pdf", "dueno")]
        {
            let d = leer(nombre, clave).unwrap();
            assert_eq!(crate::telefono::admite(&d), Err(Fallo::ConClave), "{nombre}");
        }
        let e = leer("danado.pdf", "").err();
        assert!(matches!(e, Some(Fallo::PdfRaro(_))), "{e:?}");
        // Ya firmados: se puede agregar otra.
        for firmado in ["valida", "dos-firmas", "largo-plazo"] {
            assert!(leer(&format!("firmas/{firmado}.pdf"), "").is_ok());
        }
    }
}
