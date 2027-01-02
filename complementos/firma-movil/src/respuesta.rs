//! Qué se puede decir de un PDF firmado, con lo que trae adentro y la raíz nacional que va en el motor. Qué cambió
//! en el documento lo decide el núcleo de Pidi, con las mismas reglas que en Windows.
//!
//! Lo único que se consulta en línea es si un certificado fue anulado, y solo cuando ya se sabe que llega a la raíz
//! nacional. Si no, un PDF cualquiera podría avisarle a su autor que lo abrieron.

use crate::sobre::{Mal, Partes, Sello, Sobre, leer_sello};
use const_oid::db::rfc5280::ID_KP_SERVER_AUTH;
use der::{Decode, Encode};
use esign_motor::ahora;
use esign_motor::persona::Persona;
use esign_motor::pki::{Cert, Evidencia, Validador, verificar};
use esign_motor::red::Red;
use lopdf::{Dictionary, Document, Object};
use pidi_firma::firma::Fallo;
use pidi_firma::mundo;
use pidi_nucleo::firmas::{
    Comprobada, Dictamen, Estado, Firma, Vigencia, certificados, dictaminar,
};
use std::cell::Cell;
use std::fs::File;
use std::panic::{AssertUnwindSafe, catch_unwind};
use x509_cert::crl::{CertificateList, RevokedCert};
use x509_cert::ext::pkix::name::{DistributionPointName, GeneralName};
use x509_cert::ext::pkix::{CrlDistributionPoints, ExtendedKeyUsage};

/// Tope al descomprimir un dato de validación, para que un archivo mal hecho no agote la memoria.
const DATO_MAXIMO: usize = 20 << 20;
/// Diferencia de reloj que se perdona, en segundos.
const TOLERANCIA: u64 = 300;

/// Las autoridades que hay entre una firma y la raíz nacional: ver `certificados/LEEME.md`.
const INTERMEDIAS: &[&[u8]] = &[
    include_bytes!("../certificados/politica-fisica-2015.cer"),
    include_bytes!("../certificados/politica-fisica-2026.cer"),
    include_bytes!("../certificados/politica-juridica-2015.cer"),
    include_bytes!("../certificados/politica-juridica-2026.cer"),
    include_bytes!("../certificados/politica-sellado-2015.cer"),
    include_bytes!("../certificados/politica-sellado-2026.cer"),
    include_bytes!("../certificados/sinpe-fisica-2016.cer"),
    include_bytes!("../certificados/sinpe-fisica-2019.cer"),
    include_bytes!("../certificados/sinpe-fisica-2023.cer"),
    include_bytes!("../certificados/sinpe-fisica-2026.cer"),
    include_bytes!("../certificados/sinpe-juridica-2015.cer"),
    include_bytes!("../certificados/sinpe-juridica-2019.cer"),
    include_bytes!("../certificados/sinpe-juridica-2023.cer"),
    include_bytes!("../certificados/sinpe-juridica-2026.cer"),
];

/// Quien firmó, a qué hora y quién emitió su certificado.
#[derive(Clone, Debug, PartialEq)]
pub struct Firmante {
    /// Sin identificación si el certificado no la trae como los de Costa Rica.
    pub persona: Persona,
    /// La que certifica un tercero. La que dice quien firma no se muestra: puede poner cualquiera.
    pub hora: Option<u64>,
    pub emisor: String,
}

/// Lo que se sabe de un documento firmado.
#[derive(Debug, PartialEq)]
pub struct Respuesta {
    pub estado: Estado,
    pub vigencia: Vigencia,
    /// Se puede saber más si se le pregunta a quien emitió el certificado.
    pub falta: bool,
    /// Todos, en orden. Si hay un problema, solo aquellos a quienes les toca.
    pub firmantes: Vec<Firmante>,
}

/// Comprueba todas las firmas de un documento cualquiera. Con `en_linea` puede tardar lo que tarde el emisor.
pub fn firmado_por(contenido: &[u8], archivo: &File, en_linea: bool) -> Result<Respuesta, Fallo> {
    let raices = mundo::raices().map_err(|e| Fallo::Otro(e.to_string()))?;
    let red = en_linea.then(mundo::red);
    let hacer = || con_raices(contenido, archivo, &raices, red.as_ref());
    catch_unwind(AssertUnwindSafe(hacer)).unwrap_or_else(|_| Err(Fallo::NoVale(String::new())))
}

fn con_raices(
    contenido: &[u8],
    archivo: &File,
    raices: &[Cert],
    red: Option<&Red>,
) -> Result<Respuesta, Fallo> {
    let doc = Document::load_mem(contenido).map_err(|_| Fallo::NoVale(String::new()))?;
    let firmas = firmas(&doc);
    if firmas.iter().all(es_sello) {
        return Err(Fallo::SinFirma);
    }
    let evidencia = evidencia(&doc, archivo);
    let conocidas =
        INTERMEDIAS.iter().copied().chain(evidencia.certificados.iter().map(|c| &c[..]));
    let conocidas = conocidas.filter_map(|c| Cert::leer(c).ok()).collect();
    let c = Comprobador { archivo, evidencia, conocidas, raices, red, falta: Cell::new(false) };
    let sellos: Vec<_> =
        firmas.iter().filter(|f| es_sello(f)).filter_map(|f| c.sellado(f)).collect();
    let mut firmantes: Vec<(Firmante, String)> = vec![];
    let Dictamen { estado, vigencia, quienes } = dictaminar(&firmas, archivo, "", |f| {
        let Some(sobre) = Sobre::abrir(f.der()) else {
            return Comprobada::imposible(String::new());
        };
        // El sello del documento prueba que todo lo anterior a él ya existía.
        let propia = sobre.sello().and_then(|s| c.hora(&s));
        let posteriores = sellos.iter().filter(|(fin, _)| *fin > final_de(f)).map(|(_, h)| *h);
        let hora = propia.or(posteriores.min_by_key(|h| h.0));
        let (estado, vigencia) = c.estado(f, &sobre, hora);
        // Distingue a dos personas que se llamen igual.
        let quien = Persona::del_certificado(&sobre.firmante).unwrap_or_else(|_| Persona {
            nombre: sobre.firmante.comun(),
            identificacion: String::new(),
            tipo: String::new(),
        });
        let clave = format!("{} {}", quien.nombre, quien.identificacion);
        let emisor = sobre.firmante.emisor().unwrap_or_default();
        firmantes
            .push((Firmante { persona: quien, hora: hora.map(|h| h.0), emisor }, clave.clone()));
        Comprobada { estado, vigencia, quien: clave }
    });
    // En el orden que da el dictamen, y cada persona una vez: con la última de sus firmas.
    let suyo = |q: &String| firmantes.iter().rfind(|f| f.1 == *q).map(|f| f.0.clone());
    let firmantes = quienes.iter().filter_map(suyo).collect();
    // Lo que ya está mal no lo mejora nadie: no hace falta preguntar.
    let falta = c.falta.get() && matches!(estado, Estado::Valida | Estado::Agregados);
    Ok(Respuesta { estado, vigencia, falta, firmantes })
}

fn es_sello(f: &Firma) -> bool {
    f.formato == "ETSI.RFC3161"
}

/// Hasta dónde llega lo que cubre. Que cubra lo que tiene que cubrir lo revisa el núcleo.
fn final_de(f: &Firma) -> i64 {
    f.rango.iter().skip(2).map(|n| i64::from(*n)).sum()
}

fn siguiendo<'a>(doc: &'a Document, o: &'a Object) -> Option<&'a Object> {
    doc.dereference(o).ok().map(|(_, o)| o)
}

fn firmas(doc: &Document) -> Vec<Firma> {
    let una = |d: &Dictionary| {
        let rango = siguiendo(doc, d.get(b"ByteRange").ok()?)?.as_array().ok()?;
        let numero = |n| siguiendo(doc, n)?.as_i64().ok()?.try_into().ok();
        Some(Firma {
            contenido: siguiendo(doc, d.get(b"Contents").ok()?)?.as_str().ok()?.to_vec(),
            // Un rango que no se entiende queda vacío, y el núcleo lo rechaza.
            rango: rango.iter().map(numero).collect::<Option<_>>().unwrap_or_default(),
            formato: String::from_utf8_lossy(d.get(b"SubFilter").ok()?.as_name().ok()?).into(),
        })
    };
    let mut todas: Vec<Firma> = vec![];
    for o in doc.objects.values() {
        // Puede estar suelta o adentro de su campo.
        let d = o.as_dict().ok();
        let v = d.and_then(|d| d.get(b"V").ok()?.as_dict().ok());
        todas.extend(d.into_iter().chain(v).filter_map(una));
    }
    todas
}

/// Los certificados y las listas de anulados que alguien dejó en el documento.
fn evidencia(doc: &Document, archivo: &File) -> Evidencia {
    let datos = |clave: &[u8]| {
        let dss = siguiendo(doc, doc.catalog().ok()?.get(b"DSS").ok()?)?.as_dict().ok()?;
        let lista = siguiendo(doc, dss.get(clave).ok()?)?.as_array().ok()?;
        let uno = |o| {
            let flujo = siguiendo(doc, o)?.as_stream().ok()?;
            flujo.get_plain_content_with_limit(DATO_MAXIMO).ok()
        };
        Some(lista.iter().filter_map(uno).collect())
    };
    Evidencia {
        certificados: certificados(archivo, "").into_iter().collect(),
        ocsp: datos(b"OCSPs").unwrap_or_default(),
        crl: datos(b"CRLs").unwrap_or_default(),
    }
}

/// Una hora sellada, y si se sabe que nadie había anulado al que la certifica.
type Hora = (u64, bool);

struct Comprobador<'a> {
    archivo: &'a File,
    evidencia: Evidencia,
    /// Las de Costa Rica y las que trae el documento. Ayudan a llegar a la raíz, y no hacen confiable a nadie.
    conocidas: Vec<Cert>,
    raices: &'a [Cert],
    red: Option<&'a Red>,
    falta: Cell<bool>,
}

impl Comprobador<'_> {
    fn partes(&self, f: &Firma, cada: &mut dyn FnMut(&[u8])) -> Option<()> {
        f.leer(self.archivo, |b, _| cada(b)).ok()
    }

    /// Un sello de tiempo del documento: hasta dónde llega y su hora.
    fn sellado(&self, f: &Firma) -> Option<(i64, Hora)> {
        let partes: Partes = &|cada| self.partes(f, cada);
        Some((final_de(f), self.hora(&leer_sello(f.der(), partes)?)?))
    }

    /// La hora de un sello, si la certifica alguien en quien se confía.
    fn hora(&self, s: &Sello) -> Option<Hora> {
        let (estado, vigencia) = self.confianza(&s.autoridad, &s.otros, Some(s.hora));
        let bien = estado == Estado::Valida && s.hora <= ahora() + TOLERANCIA;
        bien.then_some((s.hora, vigencia != Vigencia::SinConfirmar))
    }

    fn estado(&self, f: &Firma, s: &Sobre, hora: Option<Hora>) -> (Estado, Vigencia) {
        let sin_mas = |e| (e, Vigencia::SinConfirmar);
        if !matches!(f.formato.as_str(), "adbe.pkcs7.detached" | "ETSI.CAdES.detached") {
            return sin_mas(Estado::NoComprobable);
        }
        match s.firma(&|cada| self.partes(f, cada)) {
            Err(Mal::Alterada) => return sin_mas(Estado::Alterada),
            Err(Mal::NoSeSabe) => return sin_mas(Estado::NoComprobable),
            Ok(()) => {}
        }
        if !sirve_para_firmar(&s.firmante) {
            return sin_mas(Estado::SinConfianza);
        }
        // Con una hora certificada importa si el certificado valía entonces; sin ella, si vale ahora.
        let (estado, vigencia) = self.confianza(&s.firmante, &s.otros, hora.map(|h| h.0));
        match (vigencia, hora) {
            (Vigencia::Confirmada, Some((_, true))) => (estado, Vigencia::AlFirmar),
            // La hora no es segura, pero si el certificado vale hoy no hace falta.
            (_, Some(_)) if estado == Estado::Valida => {
                let hoy = self.confianza(&s.firmante, &s.otros, None);
                let vale = (Estado::Valida, Vigencia::Confirmada);
                if hoy == vale { vale } else { sin_mas(estado) }
            }
            _ => (estado, vigencia),
        }
    }

    fn conocidas(&self, otros: &[Cert]) -> Vec<Cert> {
        otros.iter().chain(&self.conocidas).cloned().collect()
    }

    /// Si el certificado llega a la raíz nacional y no lo habían anulado a esa hora, o ahora.
    fn confianza(&self, c: &Cert, otros: &[Cert], hora: Option<u64>) -> (Estado, Vigencia) {
        let local = self.sin_salir(c, otros, hora.unwrap_or_else(ahora));
        // Para una hora certificada alcanza con lo que trae el documento. Si no, importa lo que se sepa hoy.
        let basta = hora.is_some() && local.1 == Vigencia::Confirmada;
        if local.0 != Estado::Valida || basta {
            return local;
        }
        let Some(red) = self.red else {
            self.falta.set(true);
            return local;
        };
        let mut v = Validador::en_linea(red, self.raices);
        v.conocidos = self.conocidas(otros);
        match v.validar(c).map_err(|e| e.to_string()) {
            Ok(_) => (Estado::Valida, Vigencia::Confirmada),
            Err(e) if e.contains("está REVOCADO") => match hora.zip(self.anulada(c, otros, red)) {
                // Lo que ya estaba sellado cuando lo anularon sigue valiendo.
                Some((sellada, desde)) if sellada < desde => (Estado::Valida, Vigencia::Confirmada),
                _ => (Estado::Revocada, Vigencia::SinConfirmar),
            },
            Err(_) => local,
        }
    }

    /// Desde cuándo está anulado, según la lista de quien lo emitió.
    fn anulada(&self, c: &Cert, otros: &[Cert], red: &Red) -> Option<u64> {
        let t = &c.c.tbs_certificate;
        let firmo = |quien: &Cert, que: &[u8], como, firma: &[u8]| {
            quien.clave().is_ok_and(|k| verificar(&k, como, None, que, firma).is_ok())
        };
        let suyo = t.to_der().ok()?;
        let emisor =
            self.conocidas(otros).into_iter().chain(self.raices.iter().cloned()).find(|e| {
                let firma = c.c.signature.raw_bytes();
                e.c.tbs_certificate.subject == t.issuer
                    && firmo(e, &suyo, c.c.signature_algorithm.oid, firma)
            })?;
        let (_, puntos) = t.get::<CrlDistributionPoints>().ok()??;
        let nombres = puntos.0.iter().filter_map(|p| match p.distribution_point.as_ref()? {
            DistributionPointName::FullName(n) => Some(n),
            _ => None,
        });
        nombres.flatten().find_map(|n| {
            let GeneralName::UniformResourceIdentifier(u) = n else { return None };
            let lista = CertificateList::from_der(&red.bajar(u.as_str()).ok()?).ok()?;
            let (l, como) = (&lista.tbs_cert_list, lista.signature_algorithm.oid);
            let suya = l.issuer == t.issuer
                && firmo(&emisor, &l.to_der().ok()?, como, lista.signature.raw_bytes());
            let anulado = |r: &&RevokedCert| suya && r.serial_number == t.serial_number;
            let r = l.revoked_certificates.iter().flatten().find(anulado)?;
            Some(r.revocation_date.to_unix_duration().as_secs())
        })
    }

    /// Lo que se sabe sin preguntarle a nadie. El motor lo explica con palabras.
    fn sin_salir(&self, c: &Cert, otros: &[Cert], hora: u64) -> (Estado, Vigencia) {
        let mut v = Validador::del_documento(&self.evidencia, hora, self.raices);
        v.conocidos = self.conocidas(otros);
        let Err(e) = v.validar(c) else { return (Estado::Valida, Vigencia::Confirmada) };
        let e = e.to_string();
        let estado = if e.contains("está REVOCADO") {
            Estado::Revocada
        } else if e.contains("período de validez") {
            Estado::Vencida
        } else if e.starts_with("No se pudo confirmar que") {
            // Es lo último que mira: la cadena está bien, y solo falta saber si alguien lo anuló.
            Estado::Valida
        } else {
            Estado::SinConfianza
        };
        (estado, Vigencia::SinConfirmar)
    }
}

/// Un certificado de sitio web, o de los que solo identifican, no sirve para firmar un documento.
fn sirve_para_firmar(c: &Cert) -> bool {
    let usos = c.c.tbs_certificate.get::<ExtendedKeyUsage>().ok().flatten();
    let web = usos.is_some_and(|(_, u)| u.0.contains(&ID_KP_SERVER_AUTH));
    c.usos().is_some_and(|u| u.non_repudiation()) && !web
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use Estado::*;
    use Vigencia::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    const MUESTRAS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../muestras/");

    fn dice(nombre: &str, raices: &[Cert]) -> Result<Respuesta, Fallo> {
        dice_con(nombre, raices, None)
    }

    fn dice_con(nombre: &str, raices: &[Cert], red: Option<&Red>) -> Result<Respuesta, Fallo> {
        let ruta = format!("{MUESTRAS}{nombre}.pdf");
        con_raices(&std::fs::read(&ruta).unwrap(), &File::open(ruta).unwrap(), raices, red)
    }

    fn de_prueba() -> Cert {
        Cert::leer(&std::fs::read(format!("{MUESTRAS}firmas/raiz.cer")).unwrap()).unwrap()
    }

    /// Hace de emisor: entrega las listas de anulados y anota lo que le piden. Los certificados de prueba traen
    /// esta dirección, que no sale de la computadora.
    fn emisor() -> Arc<Mutex<Vec<String>>> {
        let pedidos = Arc::new(Mutex::new(vec![]));
        let suyos = pedidos.clone();
        let puerta = TcpListener::bind("127.0.0.1:47611").unwrap();
        std::thread::spawn(move || {
            for c in puerta.incoming() {
                let mut c = c.unwrap();
                let mut lector = BufReader::new(&c);
                let (mut pedido, mut renglon) = (String::new(), String::new());
                _ = lector.read_line(&mut pedido);
                while lector.read_line(&mut renglon).is_ok_and(|n| n > 2) {
                    renglon.clear();
                }
                let nombre = pedido.split([' ', '/']).nth(2).unwrap_or_default().to_string();
                let datos = std::fs::read(format!("{MUESTRAS}firmas/{nombre}")).unwrap_or_default();
                suyos.lock().unwrap().push(nombre);
                let largo = datos.len();
                _ = write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Length: {largo}\r\nConnection: close\r\n\r\n"
                );
                _ = c.write_all(&datos);
            }
        });
        pedidos
    }

    /// Lo que se agrega al preguntar. Es la tabla de Windows, salvo donde se dice.
    #[test]
    fn el_emisor_tiene_la_ultima_palabra() {
        let (raiz, pedidos, red) = ([de_prueba()], emisor(), Red::nueva(true));
        let mut fallas = vec![];
        for (nombre, estado, vigencia) in [
            // Primero lo que no debe preguntarle nada a nadie.
            ("largo-plazo", Valida, AlFirmar),
            ("alterada", Alterada, SinConfirmar),
            ("falsificada", Alterada, SinConfirmar),
            ("desconocida", SinConfianza, SinConfirmar),
            ("sitio-web", SinConfianza, SinConfirmar),
            ("vencida", Vencida, SinConfirmar),
            ("valida", Valida, Confirmada),
            ("sin-respuesta", Valida, SinConfirmar),
            ("agregada", Agregados, Confirmada),
            ("anulada", Revocada, SinConfirmar),
            ("anulada-con-sello", Valida, AlFirmar),
            ("anulada-sello-tardio", Revocada, SinConfirmar),
            ("vencida-sello-tardio", Vencida, SinConfirmar),
            // De un certificado que ya venció, el emisor no tiene por qué recordar si lo anuló.
            ("vencida-con-sello", Valida, SinConfirmar),
        ] {
            if nombre == "valida" {
                assert_eq!(*pedidos.lock().unwrap(), Vec::<String>::new());
            }
            let r = dice_con(&format!("firmas/{nombre}"), &raiz, Some(&red)).unwrap();
            if (r.estado, r.vigencia) != (estado, vigencia) || r.falta {
                fallas.push(format!("{nombre}: {r:?}"));
            }
        }
        assert!(fallas.is_empty(), "{fallas:#?}");
        let pedidos = pedidos.lock().unwrap();
        assert!(pedidos.iter().any(|p| p == "emisor.crl"), "{pedidos:?}");
        assert!(pedidos.iter().all(|p| !p.starts_with("otra")), "visitó a un desconocido");
    }

    /// Los mismos documentos y casi los mismos resultados que en `crates/pidi/src/firmas.rs`, que sabe además
    /// comprobar firmas de curva elíptica.
    #[test]
    fn cada_documento_recibe_lo_suyo() {
        let raiz = de_prueba();
        let mut fallas = vec![];
        for (nombre, estado, vigencia, quienes) in [
            ("valida", Valida, SinConfirmar, "Ana Ejemplo"),
            ("sin-respuesta", Valida, SinConfirmar, "Ana Ejemplo"),
            ("largo-plazo", Valida, AlFirmar, "Ana Ejemplo"),
            ("dos-firmas", NoComprobable, SinConfirmar, "Luis Muestra"),
            ("alterada", Alterada, SinConfirmar, "Ana Ejemplo"),
            ("falsificada", Alterada, SinConfirmar, "Ana Ejemplo"),
            ("desconocida", SinConfianza, SinConfirmar, "Ana Ejemplo"),
            ("sitio-web", SinConfianza, SinConfirmar, "www.ejemplo.test"),
            ("agregada", Agregados, SinConfirmar, "Ana Ejemplo"),
            ("agregada-con-sello", Agregados, SinConfirmar, "Ana Ejemplo"),
            ("vencida", Vencida, SinConfirmar, "Eva Vencida"),
            ("vencida-con-sello", Valida, SinConfirmar, "Eva Vencida"),
            ("vencida-sello-tardio", Vencida, SinConfirmar, "Eva Vencida"),
            // Sin preguntar no se sabe que la anularon: por eso no va en verde.
            ("anulada", Valida, SinConfirmar, "Nora Anulada"),
        ] {
            let r = dice(&format!("firmas/{nombre}"), std::slice::from_ref(&raiz)).unwrap();
            let nombres: Vec<_> = r.firmantes.iter().map(|f| &f.persona.nombre[..]).collect();
            if (r.estado, r.vigencia) != (estado, vigencia) || nombres.join(", ") != quienes {
                fallas.push(format!("{nombre}: {r:?}"));
            }
            // Se pregunta solo por quien llega a la raíz, y no si el documento ya lo dice.
            let falta = matches!(estado, Valida | Agregados) && nombre != "largo-plazo";
            assert_eq!(r.falta, falta, "{nombre}");
            // La hora se dice solo si la certifica un tercero.
            assert_eq!(
                r.firmantes[0].hora.is_some(),
                nombre.contains("sello") || nombre == "largo-plazo",
                "{nombre}"
            );
        }
        assert!(fallas.is_empty(), "{fallas:#?}");
    }

    /// Cada una llega a la raíz nacional en algún momento de su vida, sin nada más que las otras.
    #[test]
    fn las_intermedias_son_de_costa_rica() {
        let nacional = [Cert::leer(esign_motor::RAIZ_NACIONAL).unwrap()];
        let todas: Vec<_> = INTERMEDIAS.iter().map(|c| Cert::leer(c).unwrap()).collect();
        for c in &todas {
            let desde = c.c.tbs_certificate.validity.not_before.to_unix_duration().as_secs();
            let nada = Evidencia::default();
            let mut v = Validador::del_documento(&nada, desde + 365 * 24 * 3600, &nacional);
            v.conocidos.extend(todas.iter().cloned());
            // Lo único que falta es saber si la anularon, que se mira al final.
            let e = v.validar(c).err().map(|e| e.to_string()).unwrap_or_default();
            assert!(e.starts_with("No se pudo confirmar que"), "{}: {e}", c.comun());
        }
    }

    /// Con los servidores de verdad: `cargo test -p pidi-firma-movil --lib costa_rica -- --ignored --nocapture`
    #[test]
    #[ignore = "sale a Internet"]
    fn costa_rica_contesta() {
        let (nacional, red) =
            ([Cert::leer(esign_motor::RAIZ_NACIONAL).unwrap()], Red::nueva(false));
        let todas: Vec<_> = INTERMEDIAS.iter().map(|c| Cert::leer(c).unwrap()).collect();
        let vigente = |c: &&Cert| {
            c.c.tbs_certificate.validity.not_after.to_unix_duration().as_secs() > ahora()
        };
        for c in todas.iter().filter(vigente) {
            let mut v = Validador::en_linea(&red, &nacional);
            v.conocidos = todas.clone();
            let (antes, r) = (std::time::Instant::now(), v.validar(c));
            println!(
                "{} {:?} {:?}",
                c.comun(),
                antes.elapsed(),
                r.as_ref().err().map(|e| e.to_string())
            );
            assert!(r.is_ok());
        }
    }

    #[test]
    fn solo_vale_la_raiz_nacional() {
        let nacional = [Cert::leer(esign_motor::RAIZ_NACIONAL).unwrap()];
        for n in ["valida", "largo-plazo", "vencida", "anulada"] {
            assert_eq!(
                dice(&format!("firmas/{n}"), &nacional).unwrap().estado,
                SinConfianza,
                "{n}"
            );
        }
        assert_eq!(dice("firmas/alterada", &nacional).unwrap().estado, Alterada);
        assert_eq!(dice("factura", &nacional), Err(Fallo::SinFirma));
        assert!(dice("danado", &nacional).is_err());
    }
}
