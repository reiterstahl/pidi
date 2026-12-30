# Las capturas de la ficha de la Store: Pidi a pantalla completa, en español y en inglés, claro y oscuro.
# Va después de probar-tienda.ps1, en el mismo equipo descartable: firma con la tarjeta de mentira.
# Uso: fotos-tienda.ps1 -Carpeta u
param([string]$Carpeta)
$ErrorActionPreference = 'Stop'
$nombre = (Get-Content "$PSScriptRoot\..\tienda\identidad.json" -Raw -Encoding utf8 | ConvertFrom-Json).nombre
$paquete = Get-AppxPackage $nombre; $pidi = "$($paquete.InstallLocation)\pidi.exe"; $gaudi = ''
. "$PSScriptRoot\probar-ayudas.ps1"
$docs = "$Carpeta\documentos"; Copy-Item "$PSScriptRoot\..\tienda\ficha\documentos" $docs -Recurse -Force
$temas = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
function Tema($claro) { if (-not (Test-Path $temas)) { New-Item $temas -Force | Out-Null }; Set-ItemProperty $temas AppsUseLightTheme $claro -Type DWord }
# Lo que se elige acá lo lee Pidi, porque en su paquete todavía no hay nada anotado.
$clave = 'HKCU:\Software\Pidi'; New-Item $clave -Force | Out-Null
function Prefiere($n, $v) { Set-ItemProperty $clave $n $v -Type DWord }
function Muestra($idioma, $archivo) {
  $script:p = Start-Process $pidi -ArgumentList '--idioma', $idioma, "`"$docs\$archivo.pdf`"" -PassThru; Aparece
  [void][W]::ShowWindow($h, 3); [void][W]::SetCursorPos(1919, 700); Start-Sleep -Milliseconds 900 }
# La pantalla justa, sin el borde que Windows esconde al maximizar.
function Captura($n) {
  $b = New-Object Drawing.Bitmap 1920, 1080; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  $r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r); $alto = [Math]::Min(1080, $r.B - 8)
  $c = $b.Clone((New-Object Drawing.Rectangle 0, 0, 1920, $alto), $b.PixelFormat); $c.Save("$salida\$n.png"); $c.Dispose(); $b.Dispose() }
try {
  $escritorio = New-Object -ComObject Shell.Application; $escritorio.MinimizeAll(); Start-Sleep 1
  foreach ($t in @{ i = 'es'; guia = 'Guía del café'; factura = 'Factura 1287'; contrato = 'Contrato de suministro'; firmado = 'Contrato de suministro-firmado'; buscar = 'cafe'; tecla = 0x42; firmar = 0x46 },
                 @{ i = 'en'; guia = 'A guide to coffee'; factura = 'Invoice 1287'; contrato = 'Supply agreement'; firmado = ''; buscar = 'coffee'; tecla = 0x46; firmar = 0x53 }) {
    $i = $t.i; Tema 1; Prefiere FirmaDigital 0; Prefiere Presentacion 2
    Muestra $i $t.guia; Captura "$i-1-leer"; Cierra
    Prefiere Presentacion 0
    Muestra $i $t.factura; Tecla $t.tecla; Escribe $t.buscar; Start-Sleep -Milliseconds 700; Captura "$i-2-buscar"; Cierra
    Prefiere FirmaDigital 1; $letras.Firmar = $t.firmar
    Muestra $i $t.contrato; PideFirmar "$i-colocando"; AbrePin "$i"; EnPin (0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D)
    Exige (Espera 200 { [W]::Titulo($script:h) -notlike "$($t.contrato).pdf*" }) "$i`: firmado ($([W]::Titulo($h)))"
    Exige (Espera 100 { (Pixeles 225 243 232) -gt 300 }) "$i`: en verde"; Start-Sleep 1; Captura "$i-3-firma"; Cierra
    Tema 0; Prefiere FirmaDigital 0; Prefiere Presentacion 2
    Muestra $i $t.guia; Tecla 0x22; Tecla 0x22; Start-Sleep -Milliseconds 700; Captura "$i-4-oscuro"; Cierra
  }
  Anota "Fallas: $script:fallas"
} catch { Anota "FALLA: $_ $($_.ScriptStackTrace)" } finally { if ($script:p -and -not $script:p.HasExited) { $script:p.Kill() } }
