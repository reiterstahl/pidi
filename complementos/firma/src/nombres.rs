//! De dónde sale el nombre de quien firma con el teléfono, para no tener que preguntarlo: de sus
//! certificados. Cualquiera sirve para escribir el aviso, porque al final se comprueba con el que firmó.

use esign_motor::pdf::Pdf;
use esign_motor::persona::Persona;
use esign_motor::pki::Cert;
use lopdf::Object;

/// Ningún certificado se acerca a esto.
const CERTIFICADO_MAXIMO: usize = 1 << 20;

/// De quién es un certificado, si es de firma y no de los que solo identifican.
fn quien(der: &[u8]) -> Option<Persona> {
    let c = Cert::leer(der).ok()?;
    let firma = c.usos().is_some_and(|u| u.non_repudiation());
    Persona::del_certificado(&c).ok().filter(|_| firma)
}

fn mismo_numero(a: &Persona, b: &Persona) -> bool {
    let digitos = |p: &Persona| {
        let n: String = p.identificacion.chars().filter(char::is_ascii_digit).collect();
        n.trim_start_matches('0').to_string()
    };
    a.tipo == b.tipo && digitos(a) == digitos(b)
}

/// El nombre oficial de esa persona, según los certificados que trae un PDF firmado.
pub fn en_el_pdf(contenido: &[u8], p: &Persona) -> Option<String> {
    let pdf = Pdf::abrir(contenido.to_vec()).ok()?;
    let dss = pdf.resolver(pdf.doc.catalog().ok()?.get(b"DSS").ok()?).ok()?.as_dict().ok()?;
    let lista = pdf.resolver(dss.get(b"Certs").ok()?).ok()?.as_array().ok()?;
    let leer = |o: &Object| {
        let flujo = pdf.resolver(o).ok()?.as_stream().ok()?;
        quien(&flujo.get_plain_content_with_limit(CERTIFICADO_MAXIMO).ok()?)
    };
    lista.iter().filter_map(leer).find(|q| mismo_numero(q, p)).map(|q| q.nombre)
}

/// El nombre que corresponde a una identificación, entre los que se conocen.
pub fn buscar(conocidos: &[Persona], tipo: &str, numero: &str) -> Option<Persona> {
    let p = Persona { nombre: String::new(), identificacion: numero.into(), tipo: tipo.into() };
    let suyo = conocidos.iter().find(|q| mismo_numero(q, &p))?;
    Some(Persona { nombre: suyo.nombre.clone(), ..p })
}

/// Las firmas digitales que Windows conoce: guarda el certificado de cada tarjeta que se conecta. Solo
/// se leen los datos; no hace falta la tarjeta ni se usa la red.
#[cfg(windows)]
pub fn en_windows() -> Vec<Persona> {
    use windows::Win32::Security::Cryptography::*;
    use windows::core::w;
    let mut personas: Vec<Persona> = vec![];
    unsafe {
        let Ok(almacen) = CertOpenSystemStoreW(None, w!("MY")) else { return personas };
        let mut c = CertEnumCertificatesInStore(almacen, None);
        // SAFETY: Windows devuelve un certificado válido hasta que se pide el siguiente.
        while let Some(cert) = c.as_ref() {
            let der = std::slice::from_raw_parts(cert.pbCertEncoded, cert.cbCertEncoded as usize);
            if let Some(p) = quien(der).filter(|p| !personas.iter().any(|q| mismo_numero(p, q))) {
                personas.push(p);
            }
            c = CertEnumCertificatesInStore(almacen, Some(c));
        }
        _ = CertCloseStore(Some(almacen), 0);
    }
    personas
}
