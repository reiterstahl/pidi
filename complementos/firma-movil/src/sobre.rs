//! El sobre de una firma (CMS): de quién es, si firmó de verdad lo que dice y a qué hora, si la sella un tercero.
//! Nada de acá decide si se confía en esa persona.

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerIdentifier, SignerInfo};
use const_oid::ObjectIdentifier;
use const_oid::db::{rfc5911, rfc5912};
use der::asn1::Int;
use der::{Any, Decode, Encode, Header, Reader, SliceReader, Tag, Tagged};
use esign_motor::pki::{Cert, octetos, sella_tiempo, verificar};
use sha2::{Digest, Sha256, Sha384, Sha512};
use x509_tsp::MessageImprint;

const SELLO: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.14");
const HORA_SELLADA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.1.4");

/// Lo que se firmó, para resumirlo sin tenerlo repetido en la memoria.
pub type Partes<'a> = &'a dyn Fn(&mut dyn FnMut(&[u8])) -> Option<()>;

#[derive(Debug, PartialEq)]
pub enum Mal {
    /// Lo firmado es otra cosa, o no lo firmó la clave de ese certificado.
    Alterada,
    /// Usa algo que Pidi no conoce, o métodos con los que se puede fabricar otro documento con la misma firma.
    NoSeSabe,
}

pub struct Sobre {
    pub firmante: Cert,
    /// Los que venían con el suyo.
    pub otros: Vec<Cert>,
    tipo: ObjectIdentifier,
    contenido: Option<Any>,
    quien: SignerInfo,
}

/// La hora de un sello, en segundos, y quién la certifica.
pub struct Sello {
    pub hora: u64,
    pub autoridad: Cert,
    pub otros: Vec<Cert>,
}

impl Sobre {
    pub fn abrir(der: &[u8]) -> Option<Self> {
        let sobre = ContentInfo::from_der(der).ok()?;
        let datos: SignedData = (sobre.content_type == rfc5911::ID_SIGNED_DATA)
            .then(|| sobre.content.decode_as().ok())??;
        let mut otros = vec![];
        for c in datos.certificates.iter().flat_map(|c| c.0.iter()) {
            if let CertificateChoices::Certificate(c) = c {
                otros.push(Cert { der: c.to_der().ok()?, c: c.clone() });
            }
        }
        let [quien] = datos.signer_infos.0.as_slice() else { return None };
        let SignerIdentifier::IssuerAndSerialNumber(id) = &quien.sid else { return None };
        let suyo = |c: &Cert| {
            let t = &c.c.tbs_certificate;
            t.serial_number == id.serial_number && t.issuer == id.issuer
        };
        let firmante = otros.swap_remove(otros.iter().position(suyo)?);
        let quien = quien.clone();
        let c = datos.encap_content_info;
        Some(Self { firmante, otros, tipo: c.econtent_type, contenido: c.econtent, quien })
    }

    /// Si esa persona firmó un documento, que va aparte del sobre.
    pub fn firma(&self, documento: Partes) -> Result<(), Mal> {
        if self.tipo != rfc5911::ID_DATA || self.contenido.is_some() {
            return Err(Mal::NoSeSabe);
        }
        self.comprobar(documento)
    }

    /// El valor de un dato firmado. `None` si no está, o si se repite y no se sabría cuál vale.
    fn dato(&self, cual: ObjectIdentifier) -> Option<&Any> {
        let mut iguales =
            self.quien.signed_attrs.iter().flat_map(|a| a.iter()).filter(|a| a.oid == cual);
        let uno = iguales.next().filter(|a| a.values.len() == 1)?;
        iguales.next().is_none().then(|| uno.values.get(0)).flatten()
    }

    /// Lo que se firma no es el contenido, sino una lista que incluye su resumen: van las dos cosas.
    fn comprobar(&self, contenido: Partes) -> Result<(), Mal> {
        let previo = || {
            let lista = self.quien.signed_attrs.as_ref()?.to_der().ok()?;
            let declarado = octetos(self.dato(rfc5911::ID_MESSAGE_DIGEST)?).ok()?;
            let tipo: ObjectIdentifier = self.dato(rfc5911::ID_CONTENT_TYPE)?.decode_as().ok()?;
            if tipo != self.tipo {
                return None;
            }
            let real = resumir(self.quien.digest_alg.oid, contenido)?;
            Some((lista, declarado == real, self.firmante.clave().ok()?))
        };
        let (lista, igual, clave) = previo().ok_or(Mal::NoSeSabe)?;
        if !igual {
            return Err(Mal::Alterada);
        }
        let q = &self.quien;
        let resumen = Some(q.digest_alg.oid);
        verificar(&clave, q.signature_algorithm.oid, resumen, &lista, q.signature.as_bytes())
            .map_err(|e| {
                let suya = !e.to_string().contains("no coincide");
                if suya { Mal::NoSeSabe } else { Mal::Alterada }
            })
    }

    /// El sello de tiempo que trae la firma, si es de ella.
    pub fn sello(&self) -> Option<Sello> {
        let mut todos =
            self.quien.unsigned_attrs.iter().flat_map(|a| a.iter()).filter(|a| a.oid == SELLO);
        let uno = todos.next().filter(|a| a.values.len() == 1 && todos.next().is_none())?;
        let firma = self.quien.signature.as_bytes();
        leer_sello(&uno.values.get(0)?.to_der().ok()?, &|cada| {
            cada(firma);
            Some(())
        })
    }
}

/// El sello de tiempo de esos datos. `None` si es de otros o no lo hizo quien dice.
pub fn leer_sello(der: &[u8], datos: Partes) -> Option<Sello> {
    let s = Sobre::abrir(der).filter(|s| s.tipo == HORA_SELLADA && sella_tiempo(&s.firmante))?;
    let info = octetos(s.contenido.as_ref()?).ok()?;
    let (marca, hora) = hora_sellada(info)?;
    let igual = resumir(marca.hash_algorithm.oid, datos)? == marca.hashed_message.as_bytes();
    let firmado = |cada: &mut dyn FnMut(&[u8])| {
        cada(info);
        Some(())
    };
    s.comprobar(&firmado).ok()?;
    igual.then_some(Sello { hora, autoridad: s.firmante, otros: s.otros })
}

/// Lo que se selló y cuándo, de un `TSTInfo` (RFC 3161). La hora va sin interpretar, porque puede traer
/// fracciones de segundo; lo que sigue a la hora no importa.
fn hora_sellada(info: &[u8]) -> Option<(MessageImprint, u64)> {
    let mut r = SliceReader::new(info).ok()?;
    Header::decode(&mut r).ok().filter(|h| h.tag == Tag::Sequence)?;
    let (_version, _politica) = (r.decode::<u8>().ok()?, r.decode::<ObjectIdentifier>().ok()?);
    let marca = r.decode().ok()?;
    let _serie: Int = r.decode().ok()?;
    Some((marca, instante(&r.decode().ok()?)?))
}

/// Una hora en UTC, con o sin fracción de segundo.
fn instante(hora: &Any) -> Option<u64> {
    let t = std::str::from_utf8(hora.value()).ok()?.strip_suffix('Z')?;
    let (entero, fraccion) = t.split_at_checked(14)?;
    let cifras = |t: &str| t.bytes().all(|b| b.is_ascii_digit());
    let bien = fraccion.is_empty() || fraccion.strip_prefix('.').is_some_and(cifras);
    if hora.tag() != Tag::GeneralizedTime || !cifras(entero) || !bien {
        return None;
    }
    let n = |r: std::ops::Range<usize>| entero[r].parse::<u8>().ok();
    let ano = entero[..4].parse().ok()?;
    let f = der::DateTime::new(ano, n(4..6)?, n(6..8)?, n(8..10)?, n(10..12)?, n(12..14)?).ok()?;
    Some(f.unix_duration().as_secs())
}

/// `None` si es un resumen débil o desconocido.
fn resumir(algoritmo: ObjectIdentifier, partes: Partes) -> Option<Vec<u8>> {
    fn con<D: Digest>(partes: Partes) -> Option<Vec<u8>> {
        let mut d = D::new();
        partes(&mut |b| d.update(b))?;
        Some(d.finalize().to_vec())
    }
    match algoritmo {
        rfc5912::ID_SHA_256 => con::<Sha256>(partes),
        rfc5912::ID_SHA_384 => con::<Sha384>(partes),
        rfc5912::ID_SHA_512 => con::<Sha512>(partes),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entiende_la_hora() {
        let hora = |t: &str| instante(&Any::new(Tag::GeneralizedTime, t.as_bytes()).unwrap());
        assert_eq!(hora("20260101000000Z"), Some(1_767_225_600));
        assert_eq!(hora("20260101000000.25Z"), Some(1_767_225_600));
        for mala in ["20260101000000", "20261301000000Z", "202601010000Z", "2026010100000aZ", ""] {
            assert_eq!(hora(mala), None, "{mala}");
        }
        assert!(Sobre::abrir(b"").is_none());
        assert_eq!(resumir(rfc5912::ID_SHA_1, &|_| Some(())), None);
    }
}
