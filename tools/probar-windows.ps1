# Prueba en un Windows real, con la sesión iniciada: usa Pidi como una persona y luego mide.
# Lo lanza tools/en-windows.sh. Solo captura la ventana de Pidi, nunca el resto del escritorio.
# -Entero prueba también lo que cambia el equipo: el portapapeles, instalar y el lector de siempre.
# Solo para un equipo descartable.
param([string]$Carpeta, [string]$Version, [string]$Medidor = '', [switch]$Entero)
$ErrorActionPreference = 'Stop'
$pidi = "$Carpeta\Pidi-$Version\pidi.exe"; $muestras = "$Carpeta\Pidi-$Version\muestras"
. "$PSScriptRoot\probar-ayudas.ps1"

# Las preferencias son de quien usa el equipo: se guardan y al final se devuelven.
$clave = 'HKCU:\Software\Pidi'; $nombres = 'Presentacion', 'DesplazamientoSuave', 'EfectoApertura', 'Marcadores'
$preferidas = @{}; foreach ($n in $nombres) { $preferidas[$n] = (Get-ItemProperty $clave -Name $n -ErrorAction SilentlyContinue).$n }
function Prefiere($valores) { foreach ($n in $nombres) { $v = $valores[$n]
  if ($null -ne $v) { if (-not (Test-Path $clave)) { New-Item $clave -Force | Out-Null }; Set-ItemProperty $clave $n $v -Type DWord }
  elseif (Test-Path $clave) { Remove-ItemProperty $clave $n -ErrorAction SilentlyContinue } } }

$escritorio = New-Object -ComObject Shell.Application
$escritorio.MinimizeAll(); Start-Sleep -Milliseconds 700
try {
  Prefiere @{ Presentacion = 0; EfectoApertura = 0 }
  # Sin documento llega el logo. Las fotos se guardan al final, para no perderse el movimiento.
  # Un servidor trae apagados los «Efectos de animación», y ahí Pidi lo muestra quieto.
  $animado = [W]::Animaciones; if ($Entero) { [W]::Animaciones = $true }
  $script:p = Start-Process $pidi -PassThru; Aparece; $reloj = [Diagnostics.Stopwatch]::StartNew(); $cuadros = @()
  while ($reloj.ElapsedMilliseconds -lt 1300) { $cuadros += , @($reloj.ElapsedMilliseconds, [W]::Captura($h)) }
  foreach ($c in $cuadros) { $c[1].Save(('{0}\0-logo-{1:d4}ms.png' -f $salida, $c[0])); $c[1].Dispose() }
  Foto 0-bienvenida; Exige ((Pixeles 255 79 46) -gt 40) 'el logo de la bienvenida'; Cierra
  $distintas = @(Get-ChildItem "$salida\0-logo-*.png" | Get-FileHash | Select-Object -ExpandProperty Hash -Unique).Count
  if ([W]::Animaciones) { Exige ($distintas -gt 10) "el logo se mueve ($distintas fotos distintas de $($cuadros.Count))" }
  if ($Entero) { [W]::Animaciones = $animado }
  $raro = "$salida\carpeta con espacios ñandú 東京"; New-Item -ItemType Directory -Force $raro | Out-Null
  Copy-Item "$muestras\factura.pdf" "$raro\Factura №1 año 2026.pdf"
  Abre "$raro\Factura №1 año 2026.pdf"; Foto 1-factura
  Exige ([W]::Titulo($h) -eq 'Factura №1 año 2026.pdf - Pidi') 'ruta con espacios y Unicode'
  Anota "ppp de la ventana: $([W]::GetDpiForWindow($h))"
  Exige ((Magenta) -gt 50) 'la página se ve'
  # En una pantalla chica abre a todo el ancho.
  Tecla 0x30; $entera = Magenta
  Tecla 0x32; $ancho = Magenta; Foto 2-ancho; Exige ($ancho -gt $entera) "a todo el ancho ($ancho)"
  Tecla 0x30; Exige ([Math]::Abs((Magenta) - $entera) -lt 8) 'vuelve a la página entera'
  [void][W]::ShowWindow($h, 3); Start-Sleep -Milliseconds 500; Foto 3-maximizada; Exige ((Magenta) -gt 20) 'maximizada'
  Cierra
  Abre "$muestras\largo.pdf"; Tecla 0x27; Exige ((Magenta) -eq 0) 'página siguiente'
  Tecla 0x47 -Ctrl
  foreach ($k in 0x38, 0x30, 0x30) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0) }
  Tecla 0x0D; Foto 4-pagina-800; Tecla 0x24; Exige ((Magenta) -gt 50) 'Ctrl+G y de vuelta al inicio'; Cierra
  Abre "$muestras\factura-sin-fuentes.pdf"; Foto 5-sin-fuentes; Exige ((Magenta) -gt 50) 'fuentes del sistema'; Cierra
  Abre "$muestras\protegido.pdf"; Foto 6-protegido; Escribe 'mala'; Tecla 0x0D; Start-Sleep -Milliseconds 300
  Exige ((Pixeles 255 255 255) -lt 5000) 'otra contraseña no lo abre'; Escribe 'pidi'; Tecla 0x0D; Start-Sleep -Milliseconds 500
  Exige ((Pixeles 255 255 255) -gt 20000) 'la contraseña lo abre'; Foto 6-abierto; Cierra
  Abre "$muestras\largo.pdf"; Tecla 0x46 -Ctrl; Escribe 'pagina 7'; Start-Sleep -Milliseconds 600; Foto 15-buscar
  Exige ((Magenta) -eq 0 -and (Pixeles 255 163 92) -gt 20) 'busca y va al primer resultado'
  Tecla 0x0D; Foto 16-siguiente; Exige ((Pixeles 255 163 92) -gt 20) 'el resultado siguiente'
  Tecla 0x1B; Exige ((Pixeles 255 163 92) -eq 0) 'Escape cierra la búsqueda'
  Tecla 0x41 -Ctrl; Exige ((Pixeles 168 206 255) -gt 3000) 'Ctrl+A elige todo'; Foto 17-todo
  if ($Entero) { Set-Clipboard 'nada'; Tecla 0x43 -Ctrl
    foreach ($i in 1..60) { Start-Sleep -Milliseconds 500; $t = Get-Clipboard -Raw; if ($t -ne 'nada') { break } }
    Exige ($t -like 'Página 1 de 800*Página 800 de 800*') "Ctrl+C copia todo ($($t.Length) letras)" }
  Cierra
  if ($Entero) { Abre "$muestras\factura.pdf"; Tecla 0x41 -Ctrl; Tecla 0x43 -Ctrl; Start-Sleep 1
    $t = (Get-Clipboard -TextFormatType Html) -join "`n"; Set-Content "$salida\18-copiado.txt" $t -Encoding utf8
    Exige ($t -like '*StartFragment*font-weight:*FACTURA*TOTAL*EndFragment*') "y lo copiado lleva su formato ($($t.Length) letras)"; Cierra }
  Abre "$muestras\formulario.pdf"; Foto 7-formulario; Cierra
  Abre "$Carpeta\firmas\valida.pdf"; ClicFranja; Foto 8-franja; Certificado 9-certificado
  Tecla 0x32; Foto 10-despues; Cierra
  Abre "$Carpeta\firmas\dos-firmas.pdf"; ClicFranja; Start-Sleep -Milliseconds 300; Foto 11-menu
  foreach ($k in 0x28, 0x28, 0x0D) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 80 }
  Certificado 12-segundo; Cierra
  Abre "$Carpeta\firmas\falta-costa-rica.pdf"; ClicFranja; Start-Sleep -Milliseconds 300; Foto 12-faltan
  foreach ($k in 0x28, 0x28, 0x0D) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 80 }
  Certificado 12-faltan-certificado; Cierra
  # Con el teclado: menú, siete renglones abajo, Hojas continuas. Con el complemento hay uno más, «Firmar…».
  $bajar = if (Test-Path "$Carpeta\Pidi-$Version\firma\pidi-firma.exe") { 8 } else { 7 }
  Abre "$muestras\largo.pdf"; Tecla 0x5D; foreach ($k in @(0x28) * $bajar + 0x0D) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 80 }
  Start-Sleep -Milliseconds 300; Exige ((Get-ItemProperty $clave).Presentacion -eq 1) 'recuerda las hojas continuas'
  foreach ($i in 1..12) { Tecla 0x28 }; Foto 13-continuas; Cierra
  Prefiere @{ Presentacion = 1; EfectoApertura = 1 }
  Abre "$muestras\largo.pdf"; Start-Sleep -Milliseconds 400; Foto 14-efecto; Exige ((Magenta) -gt 50) 'con el efecto de apertura'; Cierra
  Prefiere @{ Presentacion = 0; EfectoApertura = 0 }
  # Los marcadores: se abren, llevan, siguen a la página y quedan para la próxima.
  Abre "$muestras\marcadores.pdf"; Start-Sleep -Milliseconds 400; Foto 19-solos; $con = (Get-FileHash "$salida\19-solos.png").Hash
  Tecla $letras.Marcadores; Start-Sleep -Milliseconds 400; Foto 19-cerrados
  Exige ((Get-ItemProperty $clave).Marcadores -eq 0 -and (Get-FileHash "$salida\19-cerrados.png").Hash -ne $con) 'aparecen solos, y su letra los cierra'
  if ($env:PIDI_GRABADOR) {
    $g = Start-Process $env:PIDI_GRABADOR -ArgumentList '--mirar', "`"$salida\20-abrir`"" -PassThru -NoNewWindow -RedirectStandardOutput "$salida\20-abrir.txt"
    foreach ($i in 1..80) { if (Test-Path "$salida\20-abrir\grabando") { break }; Start-Sleep -Milliseconds 100 } }
  Tecla $letras.Marcadores; Start-Sleep -Milliseconds 900
  if ($env:PIDI_GRABADOR) { [void][W]::ShowWindow($h, 3); [void]$g.WaitForExit(30000); Get-Content "$salida\20-abrir.txt" -Encoding utf8 | ForEach-Object { Anota "  $_" }
    Foto 20-maximizada; [void][W]::ShowWindow($h, 9); Start-Sleep -Milliseconds 500 }
  Foto 20-marcadores; Exige ((Get-ItemProperty $clave).Marcadores -eq 1 -and (Magenta) -gt 20) 'y los vuelve a mostrar'
  foreach ($i in 1..6) { Tecla 0x28 }; Tecla 0x0D; Start-Sleep -Milliseconds 300; Foto 21-productores; Exige ((Magenta) -eq 0) 'Enter lleva a esa parte'
  Tecla 0x25; Foto 22-plegado; Tecla 0x27; Tecla 0x24; Tecla 0x0D; Start-Sleep -Milliseconds 300; Exige ((Magenta) -gt 20) 'y de vuelta a la primera'; Cierra
  $temas = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
  if ($Entero) { $claro = (Get-ItemProperty $temas -ErrorAction SilentlyContinue).AppsUseLightTheme
    if (-not (Test-Path $temas)) { New-Item $temas -Force | Out-Null }; Set-ItemProperty $temas AppsUseLightTheme 0 -Type DWord }
  # En una ventana baja, la lista se desplaza.
  Abre "$muestras\marcadores.pdf"; [void][W]::MoveWindow($h, 20, 20, 900, 420, $true); Start-Sleep -Milliseconds 500; Foto 23-recordado
  foreach ($i in 1..9) { Tecla 0x22 }; Foto 24-sigue; Cierra
  if ($Entero) { if ($null -ne $claro) { Set-ItemProperty $temas AppsUseLightTheme $claro -Type DWord } else { Remove-ItemProperty $temas AppsUseLightTheme } }
  Prefiere @{ Presentacion = 0; EfectoApertura = 0 }
  if (Test-Path "$Carpeta\Pidi-$Version\firma") { . "$PSScriptRoot\probar-firma-windows.ps1" }
  if ($Entero) { . "$PSScriptRoot\probar-instalado.ps1" }
  Anota "Fallas: $script:fallas"
  if ($Medidor) {
    $m = Start-Process "$Carpeta\Pidi-$Version\medidor.exe" -ArgumentList $Medidor -WindowStyle Hidden -PassThru `
      -RedirectStandardOutput "$salida\medidor.txt" -RedirectStandardError "$salida\medidor-errores.txt"
    if (-not $m.WaitForExit(420000)) { $m.Kill(); Anota 'FALLA: el medidor no terminó a tiempo' }
  }
} catch { Anota "FALLA: $_" } finally {
  if ($script:p -and -not $script:p.HasExited) { $script:p.Kill() }
  Prefiere $preferidas
  $escritorio.UndoMinimizeAll()
  Set-Content "$salida\termino.txt" 'listo'
}
