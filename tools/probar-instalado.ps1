# Instala Pidi en un equipo descartable y comprueba que Windows lo ofrezca y lo use para abrir los PDF.
# Lo llama probar-windows.ps1 -Entero.
Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
[ComImport, Guid("F04061AC-1659-4a3f-A954-775AA57FC083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAssocHandler { [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string n);
  [PreserveSig] int GetUIName([MarshalAs(UnmanagedType.LPWStr)] out string n); }
[ComImport, Guid("973810ae-9599-4b88-9e4d-6ee98c9552da"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IEnumAssocHandlers { [PreserveSig] int Next(uint c, out IAssocHandler h, out uint n); }
public static class Asociados {
  [DllImport("shell32.dll", CharSet=CharSet.Unicode)] static extern int SHAssocEnumHandlers(string e, int f, out IEnumAssocHandlers l);
  [DllImport("shlwapi.dll", CharSet=CharSet.Unicode)] static extern int AssocQueryString(int f, int q, string a, string x, StringBuilder s, ref uint n);
  [DllImport("shell32.dll")] public static extern void SHChangeNotify(int e, int f, IntPtr a, IntPtr b);
  public static string[] De(string e) { var v = new List<string>(); IEnumAssocHandlers l; Marshal.ThrowExceptionForHR(SHAssocEnumHandlers(e, 0, out l));
    IAssocHandler h; uint n; while (l.Next(1, out h, out n) == 0 && n == 1) { string s; h.GetUIName(out s); v.Add(s); } return v.ToArray(); }
  public static string Lector(string e) { var s = new StringBuilder(260); uint n = 260; AssocQueryString(0, 20, e, null, s, ref n); return s.ToString(); }
}
'@
$instalador = Start-Process "$Carpeta\Instalar-Pidi-$Version.exe" -ArgumentList '/S' -PassThru -Wait
Exige ($instalador.ExitCode -eq 0) 'el instalador termina bien'
Anota "abren un PDF: $([Asociados]::De('.pdf') -join ', '); el de siempre: $([Asociados]::Lector('.pdf'))"
Exige ([Asociados]::De('.pdf') -contains 'Pidi') 'sale en «Abrir con»'
Exige ((Get-ItemProperty 'HKCU:\Software\RegisteredApplications').Pidi -eq 'Software\Pidi\Capabilities') 'está en la lista de aplicaciones predeterminadas'
$pidi = "$env:LOCALAPPDATA\Programs\Pidi\pidi.exe"
Abre "$muestras\factura.pdf"; Tecla 0x5D; Start-Sleep -Milliseconds 300; Foto 18-menu-instalado; Tecla 0x1B; Cierra
# Quien ya tiene un lector lo cambia en la Configuración: Windows no le deja hacerlo a un programa. En
# este equipo descartable se borra la elección, y queda como uno donde nadie eligió.
$eleccion = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf\UserChoice'
Anota "elección previa: $((Get-ItemProperty $eleccion -ErrorAction SilentlyContinue).ProgId)"
[Microsoft.Win32.Registry]::CurrentUser.DeleteSubKeyTree('Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.pdf', $false)
if (-not (Test-Path 'HKCU:\Software\Classes\.pdf')) { New-Item 'HKCU:\Software\Classes\.pdf' | Out-Null }; Set-Item 'HKCU:\Software\Classes\.pdf' 'Pidi.PDF'
[Asociados]::SHChangeNotify(0x08000000, 0, 0, 0); Start-Sleep 1
Exige ([Asociados]::Lector('.pdf') -eq 'Pidi.PDF') "ahora se abren con $([Asociados]::Lector('.pdf'))"
Copy-Item "$muestras\factura.pdf" "$salida\Con doble clic, ñandú 東京.pdf"
# Lo mismo que el doble clic del Explorador.
Invoke-Item "$salida\Con doble clic, ñandú 東京.pdf"
foreach ($i in 1..100) { $h = Ventana; if ($h -ne 0 -and [W]::IsWindowVisible($h)) { break }; Start-Sleep -Milliseconds 50 }
$script:h = $h; Start-Sleep -Milliseconds 700
Exige ([W]::Titulo($h) -eq 'Con doble clic, ñandú 東京.pdf - Pidi') 'el doble clic abre Pidi'
Exige ((Magenta) -gt 50) 'y se ve la página'; Foto 19-doble-clic
Tecla 0x5D; Start-Sleep -Milliseconds 300; Foto 20-menu-predeterminado; Tecla 0x1B
# Actualizar con Pidi abierto, y desinstalar.
$otra = Start-Process "$Carpeta\Instalar-Pidi-$Version.exe" -ArgumentList '/S' -PassThru -Wait
Exige ($otra.ExitCode -eq 0 -and (Ventana) -eq 0) 'actualizar cierra Pidi y termina bien'
Start-Process "$env:LOCALAPPDATA\Programs\Pidi\Desinstalar.exe" -ArgumentList '/S' -Wait; Start-Sleep 3
Exige (-not (Test-Path $pidi)) 'se desinstala'
Exige (-not ([Asociados]::De('.pdf') -contains 'Pidi')) 'y ya no sale en «Abrir con»'
