//! Lanza un lector y lo cierra con todo lo que haya abierto.

use crate::lectores::{Lector, procesos};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::{Com::*, JobObjects::*, Threading::*};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

/// Dentro de un grupo que Windows cierra completo al soltarlo, con sus hijos.
pub struct Proceso {
    grupo: HANDLE,
    proceso: HANDLE,
    /// Lo lanzó Windows, como con un doble clic: se lo cierra por su nombre.
    ajeno: Option<PathBuf>,
}

impl Proceso {
    pub fn abrir(lector: &Lector, documento: &Path) -> windows::core::Result<Self> {
        if let Some(clase) = lector.args.strip_prefix('@') {
            return Self::doble_clic(lector, clase, documento);
        }
        let orden =
            format!("\"{}\" {} \"{}\"", lector.exe.display(), lector.args, documento.display());
        let mut orden: Vec<u16> = orden.encode_utf16().chain([0]).collect();
        let carpeta = lector.exe.parent().map(HSTRING::from).unwrap_or_default();
        unsafe {
            let grupo = CreateJobObjectW(None, None)?;
            let mut limites = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limites.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(
                grupo,
                JobObjectExtendedLimitInformation,
                (&raw const limites).cast(),
                size_of_val(&limites) as u32,
            )?;
            let inicio =
                STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
            let mut p = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(lector.exe.as_os_str()),
                Some(PWSTR(orden.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED,
                None,
                &carpeta,
                &inicio,
                &mut p,
            )?;
            let unido = AssignProcessToJobObject(grupo, p.hProcess);
            ResumeThread(p.hThread);
            _ = CloseHandle(p.hThread);
            let este = Self { grupo, proceso: p.hProcess, ajeno: None };
            unido.map(|_| este)
        }
    }

    /// Lo que hace el Explorador: le pide a Windows que abra el documento con quien registró esa clase (un ProgID).
    fn doble_clic(lector: &Lector, clase: &str, documento: &Path) -> windows::core::Result<Self> {
        let (clase, documento) = (HSTRING::from(clase), HSTRING::from(documento.as_os_str()));
        unsafe {
            _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut i = SHELLEXECUTEINFOW {
                cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                fMask: SEE_MASK_CLASSNAME | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                lpVerb: w!("open"),
                lpFile: PCWSTR(documento.as_ptr()),
                lpClass: PCWSTR(clase.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            ShellExecuteExW(&mut i)?;
        }
        let (grupo, proceso) = Default::default();
        Ok(Self { grupo, proceso, ajeno: Some(lector.exe.clone()) })
    }

    /// El máximo de memoria privada que llegaron a pedir él y sus hijos, en MB.
    pub fn memoria(&self) -> Option<f64> {
        if self.ajeno.is_some() {
            return None;
        }
        unsafe {
            let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            let largo = size_of_val(&i) as u32;
            let destino = (&raw mut i).cast();
            let cual = JobObjectExtendedLimitInformation;
            QueryInformationJobObject(Some(self.grupo), cual, destino, largo, None).ok()?;
            Some(i.PeakJobMemoryUsed as f64 / (1024.0 * 1024.0))
        }
    }
}

impl Drop for Proceso {
    fn drop(&mut self) {
        if let Some(exe) = &self.ajeno {
            for id in procesos(exe) {
                unsafe {
                    let que = PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
                    let Ok(p) = OpenProcess(que, false, id) else { continue };
                    _ = TerminateProcess(p, 0);
                    WaitForSingleObject(p, 3000);
                    _ = CloseHandle(p);
                }
            }
            return;
        }
        unsafe {
            _ = TerminateProcess(self.proceso, 0);
            _ = CloseHandle(self.grupo);
            WaitForSingleObject(self.proceso, 3000);
            _ = CloseHandle(self.proceso);
        }
    }
}
