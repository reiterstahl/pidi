//! El proceso donde trabaja PDFium, encerrado en un AppContainer de Windows sin ningún permiso: no lee
//! los archivos de la persona, no escribe, no sale a la red y no abre programas. Lo único que recibe es
//! el documento abierto, y termina con la ventana.
//!
//! Lo que se dicen está en `pidi_nucleo::aislado`.

use crate::dinamico::{Funcion, funcion};
use pidi_nucleo::aislado::{Encierro, Pizarra, Proceso, servir};
use pidi_nucleo::tiempos;
use std::ffi::c_void;
use std::fs::File;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Diagnostics::Debug::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;
use windows::core::{HRESULT, HSTRING, PCWSTR, PWSTR, s, w};

/// Con este argumento, Pidi no es una ventana sino un motor.
const ARGUMENTO: &str = "--motor";
/// Una pantalla grande con lo que la rodea pasa en dos o tres veces.
const PIZARRA: usize = 16 << 20;
/// Un documento que pida más que esto se queda sin motor, no la computadora sin memoria.
const MEMORIA: usize = 3 << 30;

const NOMBRE: PCWSTR = w!("Pidi.Motor");

/// Un identificador de Windows (SID), como lo escribe en memoria.
#[repr(C)]
struct Sid<const N: usize> {
    version: u8,
    partes: u8,
    autoridad: [u8; 6],
    resto: [u32; N],
}

/// El del encierro. Sale de su nombre: son los primeros bytes del SHA-256 de `pidi.motor`. Así no hace
/// falta cargar `userenv.dll` cada vez que se abre un documento.
static SUYO: Sid<8> = Sid {
    version: 1,
    partes: 8,
    autoridad: [0, 0, 0, 0, 0, 15],
    resto: [2, 2227317923, 106007825, 635340636, 1952068164, 446366507, 3935627965, 2177668903],
};

impl<const N: usize> Sid<N> {
    fn puntero(&'static self) -> PSID {
        PSID((&raw const *self).cast_mut().cast())
    }
}

/// Se cierra solo.
struct Manija(HANDLE);
// SAFETY: un identificador de Windows vale en cualquier hilo.
unsafe impl Send for Manija {}
unsafe impl Sync for Manija {}
impl Manija {
    fn cual(&self) -> HANDLE {
        self.0
    }
}
impl Drop for Manija {
    fn drop(&mut self) {
        unsafe { _ = CloseHandle(self.0) };
    }
}

struct Vista(*mut c_void);
// SAFETY: igual que arriba; lo que hay en esa memoria lo cuida `Pizarra`.
unsafe impl Send for Vista {}
impl Drop for Vista {
    fn drop(&mut self) {
        unsafe { _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.0 }) };
    }
}

fn pizarra(region: HANDLE) -> windows::core::Result<Pizarra> {
    unsafe {
        let vista = MapViewOfFile(region, FILE_MAP_WRITE, 0, 0, PIZARRA).Value;
        if vista.is_null() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(Pizarra::nueva(vista.cast(), PIZARRA, Box::new(Vista(vista))))
    }
}

/// Si a Pidi lo llamaron para ser un motor. En ese caso no vuelve.
pub fn ser_motor() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(ARGUMENTO) {
        return;
    }
    let numeros: Vec<usize> = args.map_while(|a| a.parse().ok()).collect();
    if let [ordenes, dichos, region, con_tiempos] = numeros[..] {
        if con_tiempos != 0 {
            tiempos::encender();
        }
        crate::ventana::a_toda_velocidad(true);
        // SAFETY: los tres los heredó este proceso, para él solo.
        let (ordenes, dichos, region) = unsafe {
            // Si se cae, que sea ya: sin el aviso de Windows.
            SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
            (archivo(ordenes), archivo(dichos), pizarra(HANDLE(region as _)))
        };
        if let Ok(p) = region {
            servir(ordenes, dichos, p, pdfium(), |n| unsafe { archivo(n as usize) });
        }
    }
    unsafe { _ = TerminateProcess(GetCurrentProcess(), 0) };
}

/// # Safety
/// Tiene que ser de este proceso, y de nadie más.
unsafe fn archivo(numero: usize) -> File {
    unsafe { File::from_raw_handle(numero as _) }
}

pub fn pdfium() -> PathBuf {
    std::env::current_exe().unwrap_or_default().with_file_name("pdfium.dll")
}

pub fn crear(encierro: Encierro) -> io::Result<Proceso> {
    if encierro == Encierro::Parcial {
        return Ok(lanzar(encierro)?);
    }
    dejar_leer(&pdfium())?;
    let primero = lanzar(encierro);
    if primero.is_ok() || registrar().is_err() {
        return Ok(primero?);
    }
    Ok(lanzar(encierro)?)
}

fn lanzar(encierro: Encierro) -> windows::core::Result<Proceso> {
    let completo = encierro == Encierro::Completo;
    unsafe {
        let heredable = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            bInheritHandle: true.into(),
            ..Default::default()
        };
        let tubo = || {
            let (mut lee, mut escribe) = (HANDLE::default(), HANDLE::default());
            CreatePipe(&mut lee, &mut escribe, Some(&heredable), 1 << 16)?;
            windows::core::Result::Ok((Manija(lee), Manija(escribe)))
        };
        let ((lee_el, escribo), (leo, escribe_el)) = (tubo()?, tubo()?);
        for mia in [&escribo, &leo] {
            SetHandleInformation(mia.0, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0))?;
        }
        let nada = PCWSTR::null();
        let largo = PIZARRA as u32;
        let protegida = PAGE_READWRITE;
        let region =
            CreateFileMappingW(INVALID_HANDLE_VALUE, Some(&heredable), protegida, 0, largo, nada)?;
        let region = Manija(region);

        // Termina con Pidi, no puede crear otros procesos y tiene un tope de memoria.
        let trabajo = Manija(CreateJobObjectW(None, None)?);
        let mut topes = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        topes.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_JOB_MEMORY;
        topes.BasicLimitInformation.ActiveProcessLimit = 1;
        topes.JobMemoryLimit = MEMORIA;
        let (dato, largo) = ((&raw const topes).cast(), size_of_val(&topes) as u32);
        SetInformationJobObject(trabajo.0, JobObjectExtendedLimitInformation, dato, largo)?;

        let hereda = [lee_el.0, escribe_el.0, region.0];
        let trabajos = [trabajo.0];
        let permisos =
            SECURITY_CAPABILITIES { AppContainerSid: SUYO.puntero(), ..Default::default() };
        // Nada que se cuelgue de cada ventana, ni código escrito en el momento, ni identificadores
        // inventados.
        const DEFENSAS: u64 = 1 << 32 | 1 << 36 | 1 << 24;
        let mut lista = Lista::nueva(if completo { 4 } else { 2 })?;
        lista.agregar(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &hereda)?;
        lista.agregar(PROC_THREAD_ATTRIBUTE_JOB_LIST, &trabajos)?;
        if completo {
            lista.agregar(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &permisos)?;
            lista.agregar(PROC_THREAD_ATTRIBUTE_MITIGATION_POLICY, &DEFENSAS)?;
        }
        let datos = STARTUPINFOEXW {
            StartupInfo: STARTUPINFOW {
                cb: size_of::<STARTUPINFOEXW>() as u32,
                // Sin el relojito en el puntero.
                dwFlags: STARTF_FORCEOFFFEEDBACK,
                ..Default::default()
            },
            lpAttributeList: lista.puntero(),
        };
        let yo = std::env::current_exe().unwrap_or_default();
        let numeros = hereda.map(|h| (h.0 as usize).to_string()).join(" ");
        let con_tiempos = tiempos::encendido() as u8;
        let mut orden: Vec<u16> = [b'"' as u16]
            .into_iter()
            .chain(yo.as_os_str().encode_wide())
            .chain(format!("\" {ARGUMENTO} {numeros} {con_tiempos}\0").encode_utf16())
            .collect();
        // La carpeta actual queda tomada mientras el proceso exista: que no sea la del documento.
        let carpeta = HSTRING::from(yo.parent().unwrap_or(Path::new("C:\\")).as_os_str());
        let mut p = PROCESS_INFORMATION::default();
        CreateProcessW(
            &HSTRING::from(yo.as_os_str()),
            Some(PWSTR(orden.as_mut_ptr())),
            None,
            None,
            true,
            EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW,
            None,
            &carpeta,
            &datos.StartupInfo,
            &mut p,
        )?;
        _ = CloseHandle(p.hThread);
        let proceso = Manija(p.hProcess);
        // Si algo falla de acá en más, al cerrar `trabajo` termina también el proceso.
        let pizarra = pizarra(region.0)?;
        let prestar = move |f: &File| {
            let (este, mut suyo) = (GetCurrentProcess(), HANDLE::default());
            let mio = HANDLE(f.as_raw_handle());
            DuplicateHandle(este, mio, proceso.cual(), &mut suyo, 0, false, DUPLICATE_SAME_ACCESS)?;
            Ok(suyo.0 as u64)
        };
        let mio = |m: Manija| {
            let m = std::mem::ManuallyDrop::new(m);
            File::from_raw_handle(m.0.0)
        };
        Ok(Proceso {
            ordenes: Box::new(mio(escribo)),
            dichos: Box::new(mio(leo)),
            pizarra,
            prestar: Box::new(prestar),
            terminar: Box::new(move || _ = TerminateJobObject(trabajo.cual(), 1)),
        })
    }
}

/// Lo que se le agrega a un proceso al crearlo. Guarda punteros: lo agregado tiene que vivir más.
struct Lista<'a> {
    memoria: Vec<usize>,
    _de: std::marker::PhantomData<&'a ()>,
}

impl<'a> Lista<'a> {
    fn nueva(cuantos: u32) -> windows::core::Result<Self> {
        let mut largo = 0;
        unsafe {
            _ = InitializeProcThreadAttributeList(None, cuantos, None, &mut largo);
            let memoria = vec![0usize; largo.div_ceil(size_of::<usize>())];
            let mut l = Self { memoria, _de: std::marker::PhantomData };
            InitializeProcThreadAttributeList(Some(l.puntero()), cuantos, None, &mut largo)?;
            Ok(l)
        }
    }

    fn puntero(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.memoria.as_mut_ptr().cast())
    }

    fn agregar<T>(&mut self, cual: u32, que: &'a T) -> windows::core::Result<()> {
        let (dato, largo) = ((&raw const *que).cast(), size_of::<T>());
        unsafe {
            UpdateProcThreadAttribute(
                self.puntero(),
                0,
                cual as usize,
                Some(dato),
                largo,
                None,
                None,
            )
        }
    }
}

impl Drop for Lista<'_> {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.puntero()) };
    }
}

/// En una carpeta de la persona, nadie encerrado puede leer. PDFium es público: se le permite leer ese
/// archivo, y ningún otro. Queda hecho para siempre.
fn dejar_leer(ruta: &Path) -> windows::core::Result<()> {
    let ruta = HSTRING::from(ruta.as_os_str());
    let que = DACL_SECURITY_INFORMATION;
    unsafe {
        let mut largo = 0;
        _ = GetFileSecurityW(&ruta, que.0, None, 0, &mut largo);
        let mut datos = vec![0usize; (largo as usize).div_ceil(size_of::<usize>())];
        let datos = PSECURITY_DESCRIPTOR(datos.as_mut_ptr().cast());
        GetFileSecurityW(&ruta, que.0, Some(datos), largo, &mut largo).ok()?;
        let (mut hay, mut lista, mut heredada) = (false.into(), std::ptr::null_mut(), false.into());
        GetSecurityDescriptorDacl(datos, &mut hay, &mut lista, &mut heredada)?;
        // Sin lista, puede cualquiera.
        if !hay.as_bool() || lista.is_null() || puede_leer(lista) {
            return Ok(());
        }
        let nuevo = EXPLICIT_ACCESS_W {
            grfAccessPermissions: LEER_Y_CARGAR,
            grfAccessMode: GRANT_ACCESS,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                ptstrName: PWSTR(SUYO.puntero().0.cast()),
                ..Default::default()
            },
        };
        let mut otra = std::ptr::null_mut();
        SetEntriesInAclW(Some(&[nuevo]), Some(lista), &mut otra).ok()?;
        let r = SetNamedSecurityInfoW(&ruta, SE_FILE_OBJECT, que, None, None, Some(otra), None);
        LocalFree(Some(HLOCAL(otra.cast())));
        r.ok()
    }
}

const LEER_Y_CARGAR: u32 = FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0;

/// Si la lista ya nombra al encierro de Pidi, o a todos, como en «Archivos de programa».
unsafe fn puede_leer(lista: *const ACL) -> bool {
    static TODOS: Sid<2> =
        Sid { version: 1, partes: 2, autoridad: [0, 0, 0, 0, 0, 15], resto: [2, 1] };
    const PERMITE: u8 = 0;
    unsafe {
        (0..(*lista).AceCount as u32).any(|i| {
            let mut uno = std::ptr::null_mut();
            if GetAce(lista, i, &mut uno).is_err() {
                return false;
            }
            let uno = uno.cast::<ACCESS_ALLOWED_ACE>();
            if (*uno).Header.AceType != PERMITE || (*uno).Mask & LEER_Y_CARGAR != LEER_Y_CARGAR {
                return false;
            }
            let quien = PSID((&raw mut (*uno).SidStart).cast());
            [SUYO.puntero(), TODOS.puntero()].into_iter().any(|s| EqualSid(quien, s).is_ok())
        })
    }
}

/// Anota el encierro en Windows, si hace falta. Lo borra el desinstalador.
fn registrar() -> windows::core::Result<()> {
    type F = unsafe extern "system" fn(
        PCWSTR,
        PCWSTR,
        PCWSTR,
        *const SID_AND_ATTRIBUTES,
        u32,
        *mut PSID,
    ) -> HRESULT;
    unsafe {
        let f = funcion(w!("userenv.dll"), s!("CreateAppContainerProfile"))?;
        let mut sid = PSID::default();
        let r = std::mem::transmute::<Funcion, F>(f)(
            NOMBRE,
            w!("Pidi"),
            w!("Pidi"),
            std::ptr::null(),
            0,
            &mut sid,
        );
        if !sid.0.is_null() {
            FreeSid(sid);
        }
        r.ok()
    }
}
