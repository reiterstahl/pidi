# Firma con el complemento, una tarjeta de mentira y la autoridad de tools/autoridad.py. Lo corre probar-windows.ps1 si el
# complemento está al lado de Pidi. Nunca con una tarjeta de verdad: un PIN equivocado gasta un intento.
if (-not $env:PIDI_PRUEBA_TARJETA) { throw 'falta la tarjeta de mentira' }
function VentanaPin { $v = [W]::FindWindow('PidiFirma', [NullString]::Value); if ($v -ne 0 -and [W]::IsWindowVisible($v)) { $v } else { 0 } }
function Espera($cuantas, $que) { foreach ($i in 1..$cuantas) { if (& $que) { return $true }; Start-Sleep -Milliseconds 100 }; $false }
# Solo si la ventana del PIN está adelante.
function EnPin($teclas) {
  foreach ($k in $teclas) { if ([W]::GetForegroundWindow() -ne $script:pin) { throw 'la ventana del PIN no tiene el foco' }
    [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 60 } }
function PideFirmar($n) {
  Tecla $letras.Firmar; Exige (Espera 80 { (Pixeles 242 247 245) -gt 300 }) "$n`: lee la tarjeta y muestra el aviso"; Foto "$n-colocando" }
function AbrePin($n) {
  Tecla 0x0D; $hay = Espera 50 { (VentanaPin) -ne 0 }; Start-Sleep -Milliseconds 300; $script:pin = VentanaPin
  Exige ($hay -and [W]::GetForegroundWindow() -eq $script:pin) "$n`: la ventana del PIN queda adelante"
  Exige (-not [W]::IsWindowEnabled($script:h)) "$n`: Pidi espera"
  $b = [W]::Captura($script:pin); $b.Save("$salida\$n-pin.png"); $b.Dispose() }
# Un clic de verdad en un botón que está adentro de otro control de Pidi.
function Clic($panel, $id) {
  $c = [W]::GetDlgItem([W]::GetDlgItem($script:h, $panel), $id); if ($c -eq 0) { throw "no está el botón $id" }
  if ([W]::GetForegroundWindow() -ne $script:h) { throw 'Pidi no está adelante: se detiene la prueba' }
  $r = New-Object W+R; [void][W]::GetWindowRect($c, [ref]$r)
  [void][W]::SetCursorPos(($r.L + $r.Rr) / 2, ($r.T + $r.B) / 2); Start-Sleep -Milliseconds 200
  [W]::mouse_event(2, 0, 0, 0, 0); [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 200 }
# Con el teléfono: mientras va bien lo dice la franja, y no aparece ninguna ventana.
function Copias { @(Get-ChildItem $env:PIDI_PRUEBA_GAUDI -Directory -Filter 'firma-*' -ErrorAction SilentlyContinue).Count }
function Envia($n) {
  $habia = Copias; Tecla 0x0D; Exige (Espera 80 { (Copias) -gt $habia }) "$n`: entrega la copia"; Start-Sleep -Milliseconds 800
  Exige ((VentanaPin) -eq 0 -and [W]::IsWindowEnabled($script:h) -and [W]::GetForegroundWindow() -eq $script:h) "$n`: espera sin otra ventana"
  Foto "$n-espera" }
function Firmada($n, $titulo) {
  Exige (Espera 200 { [W]::Titulo($script:h) -eq "$titulo.pdf - Pidi" }) "$n`: abre la copia firmada ($([W]::Titulo($script:h)))"
  Exige (Espera 100 { (Pixeles 225 243 232) -gt 300 }) "$n`: la franja sale en verde"; Foto "$n-listo"
  Exige ([W]::IsWindowEnabled($script:h) -and [W]::GetForegroundWindow() -eq $script:h) "$n`: se vuelve a Pidi" }

$intentos = "$env:PIDI_PRUEBA_TARJETA\intentos"; $propio = "$salida\contrato ñandú.pdf"
Copy-Item "$muestras\factura.pdf" $propio; $antes = (Get-FileHash $propio).Hash
Abre $propio; PideFirmar 30-firma
# Con el ratón: agarrar el aviso por el medio y subirlo.
$r = New-Object W+R; [void][W]::GetWindowRect($h, [ref]$r); $b = [W]::Captura($h); $xs = @(); $ys = @()
for ($y = 100; $y -lt $b.Height; $y += 4) { for ($x = 4; $x -lt $b.Width; $x += 4) {
  $c = $b.GetPixel($x, $y); if ($c.R -eq 242 -and $c.G -eq 247 -and $c.B -eq 245) { $xs += $x; $ys += $y } } }; $b.Dispose()
$mx = [int](($xs | Measure-Object -Average).Average); $my = [int](($ys | Measure-Object -Average).Average)
[void][W]::SetCursorPos($r.L + $mx, $r.T + $my); Start-Sleep -Milliseconds 100; [W]::mouse_event(2, 0, 0, 0, 0)
foreach ($i in 1..8) { [void][W]::SetCursorPos($r.L + $mx - 10 * $i, $r.T + $my - 25 * $i); Start-Sleep -Milliseconds 30 }
[W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 200; Foto 30-firma-movida
$b = [W]::Captura($h); $c = $b.GetPixel(($xs | Measure-Object -Minimum).Minimum + 40, ($ys | Measure-Object -Maximum).Maximum); $b.Dispose()
Exige (-not ($c.R -eq 242 -and $c.G -eq 247 -and $c.B -eq 245)) 'el aviso se arrastra'
# El diseño se elige en su panel. Toca lo que recuerda el complemento, así que solo en un equipo de prueba.
if ($Entero) {
  Clic 23 27; Start-Sleep 2; Foto 30-firma-disenos; Clic 33 35; Start-Sleep 1; Foto 30-firma-mosaico
  Exige ((Get-ItemProperty 'HKCU:\Software\Pidi\Firma').Diseno -eq 'mosaico') 'cambia de diseño'
  Clic 33 34; Start-Sleep 1; Tecla 0x1B; Exige ([W]::GetDlgItem($h, 33) -eq 0) 'Escape cierra solo los diseños'
  Exige ((Pixeles 242 247 245) -gt 300) 'y vuelve al de antes'
}
AbrePin 31-cancelar; EnPin 0x1B
Exige (Espera 30 { (VentanaPin) -eq 0 }) 'Escape esconde la ventana del PIN'; Start-Sleep -Milliseconds 200
Exige ([W]::IsWindowEnabled($h) -and [W]::GetForegroundWindow() -eq $h) 'y se vuelve a Pidi'
# La cruz la dibuja Pidi: se pone roja con el ratón encima y cierra igual que Escape.
AbrePin 31-cruz; $r = New-Object W+R; [void][W]::GetWindowRect($pin, [ref]$r)
[void][W]::SetCursorPos($r.Rr - 30, $r.T + 16); Start-Sleep -Milliseconds 300; $b = [W]::Captura($pin); $b.Save("$salida\31-cruz-encima.png"); $b.Dispose()
[W]::mouse_event(2, 0, 0, 0, 0); [W]::mouse_event(4, 0, 0, 0, 0)
Exige (Espera 30 { (VentanaPin) -eq 0 }) 'la cruz esconde la ventana del PIN'; Start-Sleep -Milliseconds 200
AbrePin 32-mal; EnPin (0x30, 0x30, 0x30, 0x30, 0x0D); Start-Sleep 3
Exige ((Get-Content $intentos) -eq '2' -and (VentanaPin) -ne 0) 'un PIN malo gasta un solo intento'
$b = [W]::Captura($pin); $b.Save("$salida\32-mal-dicho.png"); $b.Dispose()
EnPin (0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D); Firmada 33-firmado 'contrato ñandú-firmado'
Exige ((Get-FileHash $propio).Hash -eq $antes) 'el original queda igual'
PideFirmar 34-otra; AbrePin 34-otra; EnPin (0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D); Firmada 34-otra 'contrato ñandú-firmado-2'
Cierra
# Con contraseña: se escribe una vez, y la copia la conserva.
$secreto = "$salida\secreto.pdf"; Copy-Item "$muestras\protegido.pdf" $secreto
Abre $secreto; Escribe 'pidi'; Tecla 0x0D; Start-Sleep -Milliseconds 500
PideFirmar 38-clave; AbrePin 38-clave; EnPin (0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D); Firmada 38-clave 'secreto-firmado'; Cierra
Abre "$salida\secreto-firmado.pdf"; Exige ((Pixeles 255 255 255) -lt 5000) 'la copia pide la contraseña'
Escribe 'pidi'; Tecla 0x0D; Exige (Espera 100 { (Pixeles 225 243 232) -gt 300 }) 'y al volver a abrirla sale en verde'; Foto 38-clave-abierta; Cierra
# «Mi firma»: se dibuja con el ratón y se escribe con las letras manuscritas de Windows. Al final se quita.
if ($Entero) {
  function VentanaMia { $v = [W]::FindWindow('PidiMiFirma', [NullString]::Value); if ($v -ne 0 -and [W]::IsWindowVisible($v)) { $v } else { 0 } }
  function ClicMia($id) {
    if ([W]::GetForegroundWindow() -ne $script:mia) { throw '«Mi firma» no está adelante' }
    $r = New-Object W+R; [void][W]::GetWindowRect([W]::GetDlgItem($script:mia, $id), [ref]$r)
    [void][W]::SetCursorPos(($r.L + $r.Rr) / 2, ($r.T + $r.B) / 2); Start-Sleep -Milliseconds 200
    [W]::mouse_event(2, 0, 0, 0, 0); [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 600 }
  function FotoMia($n) { $b = [W]::Captura($script:mia); $b.Save("$salida\$n.png"); $b.Dispose() }
  function AbreMia($n) {
    Clic 23 27; Start-Sleep 2; Foto "$n-panel"; Clic 33 47; $hay = Espera 50 { (VentanaMia) -ne 0 }; Start-Sleep -Milliseconds 400; $script:mia = VentanaMia
    Exige ($hay -and [W]::GetForegroundWindow() -eq $script:mia) "$n`: la ventana «Mi firma» queda adelante" }
  $guardada = "$env:LOCALAPPDATA\Pidi\Firma\mi-firma.png"
  $propio = "$salida\de puño y letra.pdf"; Copy-Item "$muestras\factura.pdf" $propio
  Abre $propio; PideFirmar 39-mia; AbreMia 39-mia
  $r = New-Object W+R; [void][W]::GetWindowRect($mia, [ref]$r); $e = [W]::GetDpiForWindow($mia) / 96
  foreach ($i in 0..60) {
    [void][W]::SetCursorPos($r.L + $e * (90 + 6 * $i), $r.T + $e * (175 - 45 * [Math]::Sin($i / 4))); if ($i -eq 0) { [W]::mouse_event(2, 0, 0, 0, 0) }
    Start-Sleep -Milliseconds 12 }
  [W]::mouse_event(4, 0, 0, 0, 0); Start-Sleep -Milliseconds 500; FotoMia 39-mia-dibujada
  ClicMia 5; FotoMia 39-mia-escrita; ClicMia 10; FotoMia 39-mia-otra-letra; ClicMia 3; ClicMia 1
  Exige (Espera 50 { (VentanaMia) -eq 0 }) 'la guarda'; Start-Sleep 1; Foto 39-mia-elegida
  Exige ((Test-Path $guardada) -and (Get-ItemProperty 'HKCU:\Software\Pidi\Firma').Diseno -eq 'mifirma') 'y queda elegida'
  Tecla 0x1B; AbrePin 39-mia; EnPin (0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x0D); Firmada 39-mia 'de puño y letra-firmado'; Cierra
  Abre $propio; Tecla $letras.Firmar; Exige (Espera 80 { [W]::GetDlgItem([W]::GetDlgItem($h, 23), 27) -ne 0 }) 'la próxima vez la recuerda'; Start-Sleep 3
  AbreMia 40-quitar; ClicMia 21; Exige (Espera 50 { (VentanaMia) -eq 0 -and -not (Test-Path $guardada) }) 'se puede quitar'
  Exige (Espera 50 { (Pixeles 242 247 245) -gt 300 }) 'y vuelve el primer diseño'; Foto 40-quitada; Cierra
}
# Con el teléfono: la autoridad hace de Agente GAUDI. Toca lo que recuerda el complemento, así que solo en un equipo de prueba.
if ($Entero -and $env:PIDI_PRUEBA_GAUDI) {
  $clave = 'HKCU:\Software\Pidi\Firma'; New-Item $clave -Force | Out-Null; Set-ItemProperty $clave Medio telefono
  function Recuerda($n) { (Get-ItemProperty $clave -Name $n -ErrorAction SilentlyContinue).$n }
  # Como cuando Windows copia el certificado de la tarjeta: con el número alcanza.
  $suyo = Import-Certificate "$env:PIDI_PRUEBA_TARJETA\firma.crt" -CertStoreLocation Cert:\CurrentUser\My
  $modo = Join-Path (Split-Path $env:PIDI_PRUEBA_GAUDI) 'modo'; Set-Content $modo 'gaudi espera' -NoNewline
  $propio = "$salida\acta teléfono.pdf"; Copy-Item "$muestras\factura.pdf" $propio; $antes = (Get-FileHash $propio).Hash
  Abre $propio; Tecla $letras.Firmar; Exige (Espera 80 { (VentanaPin) -ne 0 }) 'pregunta quién firma'; Start-Sleep -Milliseconds 300; $pin = VentanaPin
  EnPin (0x31, 0x30, 0x31, 0x32, 0x33, 0x30, 0x34, 0x35, 0x36)
  $b = [W]::Captura($pin); $b.Save("$salida\35-telefono-cedula.png"); $b.Dispose(); EnPin 0x0D
  Exige (Espera 80 { (Pixeles 242 247 245) -gt 300 }) 'con la cédula alcanza para mostrar el aviso'; Foto 35-telefono-colocando
  Exige ((Recuerda Identificacion) -eq '1-0123-0456' -and (Recuerda Nombre) -eq 'ANDREA MUÑOZ VEGA') "el nombre sale de la firma digital ($(Recuerda Identificacion) $(Recuerda Nombre))"
  # Cada cuadro desde que se pide hasta que espera la aprobación.
  if ($env:PIDI_GRABADOR) {
    foreach ($n in '35-enviar', '35-enviar-otra') {
      $g = Start-Process $env:PIDI_GRABADOR -ArgumentList '--mirar', "`"$salida\$n`"" -PassThru -NoNewWindow -RedirectStandardOutput "$salida\$n.txt"
      Exige (Espera 80 { Test-Path "$salida\$n\grabando" }) "$n`: graba"; Envia $n
      [void]$g.WaitForExit(30000); Get-Content "$salida\$n.txt" -Encoding utf8 | ForEach-Object { Anota "  $_" }
      Tecla 0x1B; Start-Sleep -Milliseconds 500; Exige ((Pixeles 242 247 245) -gt 300) "$n`: se cancela, y el aviso sigue"; Foto "$n-cancelada" }
  }
  Envia 35-telefono; Start-Sleep 2
  Exige ((VentanaPin) -eq 0 -and -not (Test-Path "$salida\acta teléfono-firmado.pdf")) 'espera la aprobación en el teléfono'
  Tecla 0x1B; Start-Sleep -Milliseconds 500; Exige ((Pixeles 242 247 245) -gt 300) 'se puede dejar de esperar'
  Envia 36-aprobar; Set-Content $modo '' -NoNewline; Firmada 36-aprobar 'acta teléfono-firmado'
  Exige ((Get-FileHash $propio).Hash -eq $antes) 'con el teléfono, el original queda igual'; Cierra
  # Su certificado trae otro apellido: se corrige solo, y se envía otra vez desde la misma ventana.
  $propio = "$salida\otro apellido.pdf"; Copy-Item "$muestras\factura.pdf" $propio; Set-Content $modo 'gaudi otro nombre' -NoNewline
  Abre $propio; PideFirmar 37-apellido; Tecla 0x0D
  Exige (Espera 200 { (Recuerda Nombre) -eq 'ANDREA MUÑOZ SOLÍS' }) "corrige el nombre ($(Recuerda Nombre))"
  Exige (Espera 50 { (VentanaPin) -ne 0 }) 'y ahora sí aparece la ventana, para decirlo'; Start-Sleep -Milliseconds 300; $pin = VentanaPin
  $b = [W]::Captura($pin); $b.Save("$salida\37-apellido-corregido.png"); $b.Dispose()
  Exige (-not (Test-Path "$salida\otro apellido-firmado.pdf")) 'no guarda la que decía otro nombre'
  EnPin (0x09, 0x09, 0x09, 0x09, 0x09, 0x0D); Firmada 37-apellido 'otro apellido-firmado'; Cierra
  Set-Content $modo '' -NoNewline; Remove-Item "Cert:\CurrentUser\My\$($suyo.Thumbprint)"
}
Exige (Espera 30 { -not (Get-Process pidi-firma -ErrorAction SilentlyContinue) }) 'el complemento no queda abierto'
Exige (-not (Get-ChildItem $env:TEMP -Filter 'pidi-*.tmp')) 'no deja archivos temporales'
