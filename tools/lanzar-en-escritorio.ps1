# Corre probar-windows.ps1 en el escritorio de la sesión iniciada y espera a que termine.
# Lo que se lanza por SSH no se ve en pantalla: por eso usa una tarea programada, que borra al final.
param([string]$Version, [string]$Medidor = '')
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
if (Get-Process LogonUI -ErrorAction SilentlyContinue) { 'La sesión está bloqueada'; exit 1 }
# Dos a la vez se pisan las ventanas y las preferencias guardadas.
if (Get-ScheduledTask PidiPruebas -ErrorAction SilentlyContinue) { 'Ya hay una corrida en marcha'; exit 1 }
# Una señal aparte: leer el registro mientras se escribe lo bloquearía.
$fin = 'C:\pidi-pruebas\salida\termino.txt'; if (Test-Path $fin) { Remove-Item $fin }
$orden = '-NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\pidi-pruebas\probar-windows.ps1 -Carpeta C:\pidi-pruebas -Version ' + $Version
if ($Medidor) { $orden += " -Medidor `"$Medidor`"" }
$a = New-ScheduledTaskAction -Execute powershell.exe -Argument $orden
$q = New-ScheduledTaskPrincipal -UserId (whoami) -LogonType Interactive
Register-ScheduledTask -TaskName PidiPruebas -Action $a -Principal $q -Force | Out-Null
try {
  Start-ScheduledTask PidiPruebas
  $limite = (Get-Date).AddSeconds($(if ($Medidor) { 500 } else { 90 }))
  while ((Get-Date) -lt $limite) {
    Start-Sleep -Milliseconds 500
    if (Test-Path $fin) { break } }
} finally { Unregister-ScheduledTask PidiPruebas -Confirm:$false }
