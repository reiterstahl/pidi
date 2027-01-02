//! Guardar en otro lado una copia exacta del documento que se está leyendo.

use crate::archivo::leer_en;
use crate::complemento::Edicion;
use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const TRAMO: usize = 1 << 20;

/// Un documento abierto, listo para copiarlo. Se lee por el mismo acceso con el que se abrió: aunque
/// lo borren, como hacen los correos con sus adjuntos, se puede seguir guardando.
pub struct Origen {
    pub ruta: PathBuf,
    pub archivo: File,
    pub edicion: Edicion,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NoSeGuardo {
    /// Alguien escribió en el original después de abrirlo.
    Cambio,
    YaExiste,
    /// No hay espacio, la carpeta no lo permite o se desconectó el disco.
    Disco,
}

impl From<io::Error> for NoSeGuardo {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::AlreadyExists { Self::YaExiste } else { Self::Disco }
    }
}

impl Origen {
    /// Entera o nada, y sin reemplazar nunca lo que ya exista.
    pub fn guardar(&self, destino: &Path) -> Result<(), NoSeGuardo> {
        if destino.symlink_metadata().is_ok() {
            return Err(NoSeGuardo::YaExiste);
        }
        self.sin_cambios()?;
        static NUMERO: AtomicU32 = AtomicU32::new(0);
        let n = NUMERO.fetch_add(1, Ordering::Relaxed);
        // Hasta que esté completa tiene otro nombre.
        let parcial = destino.with_file_name(format!(".pidi-{}-{n}.tmp", std::process::id()));
        let f = File::options().write(true).create_new(true).open(&parcial);
        f.map_err(|_| NoSeGuardo::Disco).and_then(|f| {
            self.escribir(f, &parcial)
                .and_then(|()| ponerle_nombre(&parcial, destino).map_err(Into::into))
                .inspect_err(|_| _ = std::fs::remove_file(&parcial))
        })
    }

    fn sin_cambios(&self) -> Result<(), NoSeGuardo> {
        let igual = Edicion::del_archivo(&self.archivo).is_ok_and(|e| e == self.edicion);
        if igual { Ok(()) } else { Err(NoSeGuardo::Cambio) }
    }

    fn escribir(&self, mut f: File, parcial: &Path) -> Result<(), NoSeGuardo> {
        let (mut b, mut desde) = (vec![0; TRAMO], 0);
        while desde < self.edicion.largo() {
            let n = (self.edicion.largo() - desde).min(TRAMO as u64) as usize;
            leer_en(&self.archivo, desde, &mut b[..n])?;
            f.write_all(&b[..n])?;
            desde += n as u64;
        }
        // Lo que se leyó podía ser de uno y de otro.
        self.sin_cambios()?;
        self.copiar_origen(parcial);
        // Con la fecha del original, como al copiarlo en el Explorador.
        if let Ok(cuando) = self.archivo.metadata().and_then(|m| m.modified()) {
            _ = f.set_modified(cuando);
        }
        Ok(f.sync_all()?)
    }

    /// Windows anota al lado de lo descargado que vino de Internet, y otros programas lo abren con más
    /// cuidado: la copia no puede perderlo. En los discos que no lo admiten, no se guarda.
    #[cfg(windows)]
    fn copiar_origen(&self, parcial: &Path) {
        use std::io::Read;
        let nota = |de: &Path| {
            let mut r = de.as_os_str().to_owned();
            r.push(":Zone.Identifier");
            r
        };
        let mut b = vec![];
        let leida =
            File::open(nota(&self.ruta)).and_then(|f| f.take(64 * 1024).read_to_end(&mut b));
        if leida.is_ok() {
            _ = std::fs::write(nota(parcial), b);
        }
    }

    #[cfg(not(windows))]
    fn copiar_origen(&self, _: &Path) {}
}

/// Falla si ya hay algo con ese nombre, aunque haya aparecido recién.
#[cfg(windows)]
fn ponerle_nombre(parcial: &Path, destino: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn MoveFileExW(de: *const u16, a: *const u16, modo: u32) -> i32;
    }
    const ESPERAR_AL_DISCO: u32 = 8; // MOVEFILE_WRITE_THROUGH
    let ancho = |r: &Path| -> Vec<u16> { r.as_os_str().encode_wide().chain([0]).collect() };
    let (de, a) = (ancho(parcial), ancho(destino));
    // SAFETY: las dos terminan en cero y viven hasta que vuelve.
    match unsafe { MoveFileExW(de.as_ptr(), a.as_ptr(), ESPERAR_AL_DISCO) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

#[cfg(not(windows))]
fn ponerle_nombre(parcial: &Path, destino: &Path) -> io::Result<()> {
    std::fs::hard_link(parcial, destino)?;
    std::fs::remove_file(parcial)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    struct Carpeta(PathBuf);

    impl Carpeta {
        fn nueva(nombre: &str) -> Self {
            let c =
                std::env::temp_dir().join(format!("pidi-copia-{nombre}-{}", std::process::id()));
            _ = std::fs::remove_dir_all(&c);
            std::fs::create_dir(&c).unwrap();
            Self(c)
        }

        fn origen(&self, contenido: &[u8]) -> Origen {
            let ruta = self.0.join("año №1.pdf");
            std::fs::write(&ruta, contenido).unwrap();
            let archivo = File::open(&ruta).unwrap();
            let edicion = Edicion::del_archivo(&archivo).unwrap();
            Origen { ruta, archivo, edicion }
        }

        fn nombres(&self) -> Vec<String> {
            let d = std::fs::read_dir(&self.0).unwrap();
            let mut n: Vec<_> = d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            n.sort();
            n
        }
    }

    impl Drop for Carpeta {
        fn drop(&mut self) {
            _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn la_copia_es_identica_y_conserva_la_fecha() {
        let c = Carpeta::nueva("igual");
        // Más de un tramo, y sin terminar justo en uno.
        let datos: Vec<u8> = (0..TRAMO * 2 + 777).map(|i| ((i * 31) >> 3) as u8).collect();
        let (o, destino) = (c.origen(&datos), c.0.join("copia ñandú.pdf"));
        assert_eq!(o.guardar(&destino), Ok(()));
        assert!(std::fs::read(&destino).unwrap() == datos);
        let fecha = |r: &Path| r.metadata().unwrap().modified().unwrap();
        assert_eq!(fecha(&destino), fecha(&o.ruta));
        assert_eq!(c.nombres(), ["año №1.pdf", "copia ñandú.pdf"]);
    }

    #[test]
    fn nunca_reemplaza() {
        let c = Carpeta::nueva("existe");
        let o = c.origen(b"nuevo");
        let otro = c.0.join("otro.pdf");
        std::fs::write(&otro, b"viejo").unwrap();
        assert_eq!(o.guardar(&otro), Err(NoSeGuardo::YaExiste));
        assert_eq!(o.guardar(&o.ruta), Err(NoSeGuardo::YaExiste));
        // Ni aunque aparezca mientras se copia.
        let parcial = c.0.join("parcial");
        std::fs::write(&parcial, b"nuevo").unwrap();
        let e = ponerle_nombre(&parcial, &otro).unwrap_err();
        assert_eq!(NoSeGuardo::from(e), NoSeGuardo::YaExiste);
        assert_eq!(std::fs::read(&otro).unwrap(), b"viejo");
    }

    #[test]
    fn aunque_borren_el_original() {
        let c = Carpeta::nueva("borrado");
        let (o, destino) = (c.origen(b"adjunto"), c.0.join("a salvo.pdf"));
        std::fs::remove_file(&o.ruta).unwrap();
        assert_eq!(o.guardar(&destino), Ok(()));
        assert_eq!(std::fs::read(&destino).unwrap(), b"adjunto");
    }

    #[test]
    fn si_cambio_o_no_se_puede_no_queda_nada() {
        let c = Carpeta::nueva("cambio");
        let o = c.origen(b"uno");
        assert_eq!(o.guardar(&c.0.join("no hay/copia.pdf")), Err(NoSeGuardo::Disco));
        std::fs::write(&o.ruta, b"otro contenido").unwrap();
        assert_eq!(o.guardar(&c.0.join("copia.pdf")), Err(NoSeGuardo::Cambio));
        assert_eq!(c.nombres(), ["año №1.pdf"]);
    }

    #[test]
    #[cfg(windows)]
    fn conserva_que_vino_de_internet() {
        let c = Carpeta::nueva("internet");
        let (o, destino) = (c.origen(b"bajado"), c.0.join("copia.pdf"));
        let nota = |r: &Path| format!("{}:Zone.Identifier", r.display());
        let r = std::fs::write(nota(&o.ruta), "[ZoneTransfer]\r\nZoneId=3\r\n");
        // Wine no las tiene: falla, o la deja como un archivo más.
        if r.is_err() || c.nombres().len() > 1 {
            return;
        }
        let edicion = Edicion::del_archivo(&o.archivo).unwrap();
        assert_eq!(Origen { edicion, ..o }.guardar(&destino), Ok(()));
        assert!(std::fs::read_to_string(nota(&destino)).unwrap().contains("ZoneId=3"));
    }
}
