//! Lanza un lector y lo cierra con todo lo que haya abierto.

use crate::lectores::Lector;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::{JobObjects::*, Threading::*};
use windows::core::{HSTRING, PWSTR};

/// Dentro de un grupo que Windows cierra completo al soltarlo, con sus hijos.
pub struct Proceso {
    grupo: HANDLE,
    proceso: HANDLE,
}

impl Proceso {
    pub fn abrir(lector: &Lector, documento: &Path) -> windows::core::Result<Self> {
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
            let este = Self { grupo, proceso: p.hProcess };
            unido.map(|_| este)
        }
    }

    /// El máximo de memoria privada que llegaron a pedir él y sus hijos, en MB.
    pub fn memoria(&self) -> Option<f64> {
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
        unsafe {
            _ = TerminateProcess(self.proceso, 0);
            _ = CloseHandle(self.grupo);
            WaitForSingleObject(self.proceso, 3000);
            _ = CloseHandle(self.proceso);
        }
    }
}
