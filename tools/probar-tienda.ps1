# Usa Pidi instalado desde su paquete de la Microsoft Store, como una persona. Solo para un equipo descartable.
# Antes corre tools\autoridad.py en -Autoridad, con su carpeta «gaudi» llevada a la de Pidi en el paquete.
# Uso: probar-tienda.ps1 -Paquete Pidi.msix -Carpeta u -Autoridad u\autoridad
param([string]$Paquete, [string]$Carpeta, [string]$Autoridad)
$ErrorActionPreference = 'Stop'
$nombre = (Get-Content "$PSScriptRoot\..\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json).nombre
$familia = (Get-AppxPackage $nombre).PackageFamilyName; $datos = "$env:LOCALAPPDATA\Packages\$familia"
$pidi = "$((Get-AppxPackage $nombre).InstallLocation)\pidi.exe"; $muestras = "$PSScriptRoot\..\muestras"; $gaudi = "$datos\LocalState\GAUDI"
. "$PSScriptRoot\probar-ayudas.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Paquete {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetPackageFamilyName(IntPtr p, ref uint n, StringBuilder s);
  public static string De(IntPtr p) { uint n = 100; var s = new StringBuilder(100); return GetPackageFamilyName(p, ref n, s) == 0 ? s.ToString() : ""; }
}
'@
# Con el teclado: el menú, y tantos renglones abajo.
function Menu($n, $bajar) {
  Tecla 0x5D; Start-Sleep -Milliseconds 300; foreach ($i in 1..$bajar) { [W]::keybd_event(0x28, 0, 0, 0); [W]::keybd_event(0x28, 0, 2, 0); Start-Sleep -Milliseconds 60 }
  Foto $n; [W]::keybd_event(0x0D, 0, 0, 0); [W]::keybd_event(0x0D, 0, 2, 0); Start-Sleep -Milliseconds 500 }
function Boton { [W]::GetDlgItem($script:h, 32) -ne 0 }
$cifras = 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D
try {
  Exige (-not (Test-Path HKCU:\Software\Pidi)) 'antes no hay nada de Pidi en el registro'
  Abre "$muestras\factura.pdf"; Foto 1-factura; Exige ((Magenta) -gt 50) 'la página se ve'
  Exige ([Paquete]::De($p.Handle) -eq $familia) "corre dentro del paquete ($([Paquete]::De($p.Handle)))"
  Exige (-not (Boton)) 'fuera de Costa Rica no ofrece firmar'
  Menu 2-elegir-firma 13; Exige (Boton) 'se activa en el menú, y aparece el botón'; Foto 3-con-firma; Cierra
  Abre "$muestras\factura.pdf"; Exige (Boton) 'y queda para la próxima'; Cierra
  Exige (-not (Test-Path HKCU:\Software\Pidi)) 'lo que anota no sale del paquete'

  # Con tarjeta.
  $propio = "$salida\contrato ñandú.pdf"; Copy-Item "$muestras\factura.pdf" $propio
  Abre $propio; PideFirmar 10-tarjeta; AbrePin 10-tarjeta; EnPin $cifras; Firmada 11-tarjeta 'contrato ñandú-firmado'; Cierra
  Exige (Test-Path "$salida\contrato ñandú-firmado.pdf") 'la copia firmada queda al lado, a la vista de todos'

  # Con el teléfono: un Agente GAUDI de mentira en el menú contextual, que es otro programa y vive fuera del paquete.
  $llego = "$env:LOCALAPPDATA\AgenteFalso\llego.txt"; Remove-Item (Split-Path $llego) -Recurse -ErrorAction Ignore
  Set-Content "$Carpeta\agente.ps1" -Encoding utf8 @'
param([string]$Copia)
Add-Type 'using System; using System.Runtime.InteropServices; using System.Text; public static class P {
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetCurrentPackageFamilyName(ref uint n, StringBuilder s);
  public static string Mio() { uint n = 100; var s = new StringBuilder(100); return GetCurrentPackageFamilyName(ref n, s) == 0 ? s.ToString() : ""; } }'
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\AgenteFalso" | Out-Null
Set-Content "$env:LOCALAPPDATA\AgenteFalso\llego.txt" @($Copia, (Test-Path -LiteralPath $Copia), "paquete: $([P]::Mio())") -Encoding utf8
'@
  $verbo = 'HKCU:\Software\Classes\SystemFileAssociations\.pdf\shell\AgenteFalso'
  New-Item "$verbo\command" -Force | Out-Null; Set-Item $verbo 'Agente GAUDI Firmar'
  Set-Item "$verbo\command" "powershell.exe -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$Carpeta\agente.ps1`" `"%1`""
  $suyo = Import-Certificate "$env:PIDI_PRUEBA_TARJETA\firma.crt" -CertStoreLocation Cert:\CurrentUser\My
  Set-Content "$Autoridad\modo" 'gaudi espera' -NoNewline
  $propio = "$salida\acta teléfono.pdf"; Copy-Item "$muestras\factura.pdf" $propio
  Abre $propio; PideFirmar 20-telefono; Clic 23 25
  Exige (Espera 80 { (VentanaPin) -ne 0 }) 'pregunta quién firma'; Start-Sleep -Milliseconds 300; $pin = VentanaPin
  EnPin (0x31, 0x30, 0x31, 0x32, 0x33, 0x30, 0x34, 0x35, 0x36, 0x0D)
  Exige (Espera 80 { (Pixeles 242 247 245) -gt 300 }) 'con la cédula alcanza'; Foto 20-telefono-colocando
  Envia 21-telefono; Exige (Espera 150 { Test-Path $llego }) 'el agente recibe la copia'; Start-Sleep -Milliseconds 300
  if (Test-Path $llego) { $l = Get-Content $llego -Encoding utf8; $l | ForEach-Object { Anota "  $_" }
    Exige ($l[0] -like "$gaudi\firma-*" -and $l[1] -eq 'True') 'y la encuentra donde le dicen'
    Exige ($l[2] -eq 'paquete: ') 'el agente corre fuera del paquete de Pidi' }
  Set-Content "$Autoridad\modo" '' -NoNewline; Firmada 22-telefono 'acta teléfono-firmado'; Cierra
  Remove-Item "Cert:\CurrentUser\My\$($suyo.Thumbprint)"; Remove-Item $verbo -Recurse
  Exige (-not (Test-Path "$env:LOCALAPPDATA\Pidi")) 'no deja nada suyo fuera del paquete'
  Exige (Espera 30 { -not (Get-Process pidi-firma -ErrorAction Ignore) }) 'el complemento no queda abierto'

  # Al desinstalarlo se va todo, también quién firmó.
  Get-AppxPackage $nombre | Remove-AppxPackage; Start-Sleep 2
  Exige (-not (Test-Path $datos)) 'al desinstalarlo no queda nada'
  Add-AppxPackage $Paquete; $pidi = "$((Get-AppxPackage $nombre).InstallLocation)\pidi.exe"
  Abre "$muestras\factura.pdf"; Exige (-not (Boton)) 'y al volver a instalarlo empieza de cero'
  # La Configuración de Windows, en la página de Pidi. Se mira en la foto: es la pantalla entera de un equipo descartable.
  Menu 30-predeterminado 14; Start-Sleep 6
  $b = New-Object Drawing.Bitmap 1920, 1080; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  $b.Save("$salida\31-configuracion.png"); $b.Dispose(); [void][W]::PostMessage($h, 0x10, 0, 0)
  Anota "Fallas: $script:fallas"
} catch { Anota "FALLA: $_ $($_.ScriptStackTrace)" } finally { if ($script:p -and -not $script:p.HasExited) { $script:p.Kill() } }
