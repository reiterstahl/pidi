//! La clave de un PDF con contraseña, para leer lo que PDFium no muestra: qué se le agregó después de
//! firmarlo. Acá está solo el esquema del formato (ISO 32000-2, 7.6); el cifrado es de bibliotecas.

use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes256};
use md5::Md5;
use sha2::{Digest, Sha256, Sha384, Sha512};

/// Con lo que se completa una contraseña corta.
const RELLENO: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08,
    0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE, 0x64, 0x53, 0x69, 0x7A,
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Metodo {
    Nada,
    Rc4,
    /// Con una clave por objeto.
    Aes,
    /// Con la misma clave para todo.
    Aes256,
}

/// Lo que dice el diccionario /Encrypt, con los nombres de la norma.
pub struct Datos<'a> {
    pub r: usize,
    /// En bytes.
    pub largo: usize,
    pub o: &'a [u8],
    pub u: &'a [u8],
    pub oe: &'a [u8],
    pub ue: &'a [u8],
    pub p: u32,
    pub id: &'a [u8],
    pub metadatos: bool,
}

impl Datos<'_> {
    /// La clave del archivo, si la contraseña es la de abrirlo o la de permisos.
    pub fn clave(&self, contrasena: &str) -> Option<Vec<u8>> {
        // Cada programa la pasa a bytes a su manera. Sin ninguna, es la vacía.
        let latina: Option<Vec<u8>> =
            contrasena.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect();
        let formas = [Some(contrasena.as_bytes().to_vec()), latina, Some(vec![])];
        formas.into_iter().flatten().find_map(|c| match self.r {
            2..=4 => self.anterior(&c).or_else(|| self.anterior(&self.del_duenio(&c)?)),
            5 | 6 => self.actual(&c[..c.len().min(127)]),
            _ => None,
        })
    }

    /// Hasta la revisión 4: MD5 y RC4.
    fn anterior(&self, contrasena: &[u8]) -> Option<Vec<u8>> {
        let n = self.largo_anterior()?;
        let mut h = Md5::new();
        h.update(completa(contrasena));
        h.update(self.o.get(..32)?);
        h.update(self.p.to_le_bytes());
        h.update(self.id);
        if self.r >= 4 && !self.metadatos {
            h.update([0xFF; 4]);
        }
        let mut clave = h.finalize().to_vec();
        if self.r >= 3 {
            (0..50).for_each(|_| clave = Md5::digest(&clave[..n]).to_vec());
        }
        clave.truncate(n);
        let bien = if self.r == 2 {
            rc4(&clave, &RELLENO) == self.u.get(..32)?
        } else {
            let mut u = Md5::new().chain_update(RELLENO).chain_update(self.id).finalize().to_vec();
            (0..20).for_each(|i| u = rc4(&con(&clave, i), &u));
            u == self.u.get(..16)?
        };
        bien.then_some(clave)
    }

    /// La contraseña de abrirlo, guardada con la de permisos.
    fn del_duenio(&self, contrasena: &[u8]) -> Option<Vec<u8>> {
        let n = self.largo_anterior()?;
        let mut clave = Md5::digest(completa(contrasena)).to_vec();
        if self.r >= 3 {
            (0..50).for_each(|_| clave = Md5::digest(&clave).to_vec());
        }
        clave.truncate(n);
        let mut c = self.o.get(..32)?.to_vec();
        let vueltas = if self.r == 2 { 1 } else { 20 };
        (0..vueltas).rev().for_each(|i| c = rc4(&con(&clave, i), &c));
        Some(c)
    }

    fn largo_anterior(&self) -> Option<usize> {
        let n = if self.r == 2 { 5 } else { self.largo };
        (5..=16).contains(&n).then_some(n)
    }

    /// Desde la revisión 5: SHA-2 y AES de 256 bits.
    fn actual(&self, contrasena: &[u8]) -> Option<Vec<u8>> {
        let (o, u) = (self.o.get(..48)?, self.u.get(..48)?);
        for (dicho, guardada, de) in [(u, self.ue, &[][..]), (o, self.oe, u)] {
            if self.huella(contrasena, &dicho[32..40], de) == dicho[..32] {
                let clave = self.huella(contrasena, &dicho[40..], de);
                return cbc(&clave, &[0; 16], guardada.get(..32)?, false);
            }
        }
        None
    }

    /// Algoritmo 2.B: a propósito lento, para que probar contraseñas cueste.
    fn huella(&self, contrasena: &[u8], sal: &[u8], de: &[u8]) -> [u8; 32] {
        let mut k = Sha256::digest([contrasena, sal, de].concat()).to_vec();
        let mut i = 0;
        let mut ultimo = 0;
        while self.r == 6 && (i < 64 || ultimo > i - 32) {
            let e = [contrasena, &k, de].concat().repeat(64);
            let e = cbc(&k[..16], &k[16..32], &e, true).expect("siempre son 64 repeticiones");
            k = match e[..16].iter().map(|&b| usize::from(b)).sum::<usize>() % 3 {
                0 => Sha256::digest(&e).to_vec(),
                1 => Sha384::digest(&e).to_vec(),
                _ => Sha512::digest(&e).to_vec(),
            };
            ultimo = usize::from(e[e.len() - 1]);
            i += 1;
        }
        k[..32].try_into().expect("ninguna mide menos")
    }
}

/// Lo que un objeto tiene cifrado. `None` si no pudo salir de ahí.
pub fn abrir(m: Metodo, clave: &[u8], (n, g): (u32, u32), datos: &[u8]) -> Option<Vec<u8>> {
    let del_objeto = || {
        let mut h = Md5::new().chain_update(clave).chain_update(&n.to_le_bytes()[..3]);
        h.update(&g.to_le_bytes()[..2]);
        if m == Metodo::Aes {
            h.update(b"sAlT");
        }
        h.finalize()[..(clave.len() + 5).min(16)].to_vec()
    };
    let clave = match m {
        Metodo::Nada => return Some(datos.to_vec()),
        Metodo::Rc4 => return Some(rc4(&del_objeto(), datos)),
        Metodo::Aes => del_objeto(),
        Metodo::Aes256 => clave.to_vec(),
    };
    if datos.is_empty() {
        return Some(vec![]);
    }
    let (inicio, resto) = datos.split_at_checked(16)?;
    let mut claro = cbc(&clave, inicio, resto, false)?;
    // El último bloque se completa con tantos bytes iguales como hagan falta.
    let sobran = usize::from(*claro.last()?);
    let relleno = claro.len().checked_sub(sobran).filter(|_| (1..=16).contains(&sobran))?;
    claro[relleno..].iter().all(|&b| usize::from(b) == sobran).then_some(())?;
    claro.truncate(relleno);
    Some(claro)
}

fn completa(contrasena: &[u8]) -> [u8; 32] {
    let mut c = [0; 32];
    c.iter_mut().zip(contrasena.iter().chain(&RELLENO)).for_each(|(c, &b)| *c = b);
    c
}

fn con(clave: &[u8], i: u8) -> Vec<u8> {
    clave.iter().map(|b| b ^ i).collect()
}

fn rc4(clave: &[u8], datos: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(clave[i % clave.len()]);
        s.swap(i, usize::from(j));
    }
    let (mut i, mut j) = (0u8, 0u8);
    let uno = |d: &u8| {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[usize::from(i)]);
        s.swap(usize::from(i), usize::from(j));
        d ^ s[usize::from(s[usize::from(i)].wrapping_add(s[usize::from(j)]))]
    };
    datos.iter().map(uno).collect()
}

/// AES encadenado, sin completar el final. `None` si no son bloques enteros.
fn cbc(clave: &[u8], inicio: &[u8], datos: &[u8], cifrar: bool) -> Option<Vec<u8>> {
    enum Aes {
        Corta(Aes128),
        Larga(Aes256),
    }
    let aes = match clave.len() {
        16 => Aes::Corta(Aes128::new_from_slice(clave).ok()?),
        32 => Aes::Larga(Aes256::new_from_slice(clave).ok()?),
        _ => return None,
    };
    let (bloques, resto) = datos.as_chunks::<16>();
    resto.is_empty().then_some(())?;
    let mut previo: [u8; 16] = inicio.try_into().ok()?;
    let mezclar = |a: &mut [u8; 16], b: &[u8; 16]| a.iter_mut().zip(b).for_each(|(a, b)| *a ^= b);
    let mut salida = Vec::with_capacity(datos.len());
    for bloque in bloques {
        let mut b = *bloque;
        if cifrar {
            mezclar(&mut b, &previo);
            match &aes {
                Aes::Corta(a) => a.encrypt_block((&mut b).into()),
                Aes::Larga(a) => a.encrypt_block((&mut b).into()),
            }
            previo = b;
        } else {
            match &aes {
                Aes::Corta(a) => a.decrypt_block((&mut b).into()),
                Aes::Larga(a) => a.decrypt_block((&mut b).into()),
            }
            mezclar(&mut b, &previo);
            previo = *bloque;
        }
        salida.extend(b);
    }
    Some(salida)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn rc4_y_aes_dan_lo_de_la_norma() {
        assert_eq!(rc4(b"Key", b"Plaintext")[..4], [0xBB, 0xF3, 0x16, 0xE8]);
        // FIPS 197, apéndice C.3.
        let clave: Vec<u8> = (0..32).collect();
        let claro: Vec<u8> = (0..16).map(|i| i * 0x11).collect();
        let cifrado = cbc(&clave, &[0; 16], &claro, true).unwrap();
        assert_eq!(cifrado[..4], [0x8E, 0xA2, 0xB7, 0xCA]);
        assert_eq!(cbc(&clave, &[0; 16], &cifrado, false).unwrap(), claro);
        // Encadenado: dos bloques iguales no salen iguales.
        let dos = cbc(&clave[..16], &[7; 16], &claro.repeat(2), true).unwrap();
        assert_ne!(dos[..16], dos[16..]);
        assert_eq!(cbc(&clave[..16], &[7; 16], &dos, false).unwrap(), claro.repeat(2));
    }

    #[test]
    fn lo_mal_cifrado_no_se_abre() {
        let clave = [1; 32];
        let abre = |d: &[u8]| abrir(Metodo::Aes256, &clave, (1, 0), d);
        assert_eq!(abre(b""), Some(vec![]));
        assert_eq!(abre(&[0; 8]), None);
        assert_eq!(abre(&[0; 16]), None);
        assert_eq!(abre(&[0; 40]), None);
        // El relleno tiene que ser entero.
        let con_final = |fin: &[u8]| {
            let mut d = vec![b'a'; 16 - fin.len()];
            d.extend(fin);
            abre(&[&[0; 16][..], &cbc(&clave, &[0; 16], &d, true).unwrap()].concat())
        };
        assert_eq!(con_final(&[2, 2]), Some(vec![b'a'; 14]));
        for malo in [&[3, 2][..], &[0], &[17], &[1, 2]] {
            assert_eq!(con_final(malo), None, "{malo:?}");
        }
    }
}
