# Prueba en un Windows real, con la sesión iniciada: usa Pidi como una persona y luego mide.
# Lo lanza tools/en-windows.sh. Solo captura la ventana de Pidi, nunca el resto del escritorio.
# -Entero prueba también lo que cambia el equipo: el portapapeles, instalar y el lector de siempre.
# Solo para un equipo descartable.
param([string]$Carpeta, [string]$Version, [string]$Medidor = '', [switch]$Entero)
$ErrorActionPreference = 'Stop'
$salida = "$Carpeta\salida"; New-Item -ItemType Directory -Force $salida | Out-Null
$registro = "$salida\registro.txt"; Set-Content $registro '' -Encoding utf8
function Anota($t) { Add-Content $registro $t -Encoding utf8 }
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @'
using System; using System.Drawing; using System.Runtime.InteropServices; using System.Text;
public static class W {
  public struct R { public int L, T, Rr, B; }
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, IntPtr e);
  [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint c);
  [DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll", EntryPoint="SystemParametersInfoW")] static extern bool Lee(uint a, uint b, ref int v, uint f);
  [DllImport("user32.dll", EntryPoint="SystemParametersInfoW")] static extern bool Pone(uint a, uint b, IntPtr v, uint f);
  public static bool Animaciones { get { int v = 0; Lee(0x1042, 0, ref v, 0); return v != 0; } set { Pone(0x1043, 0, (IntPtr)(value ? 1 : 0), 2); } }
  [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint q, bool h, int id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("advapi32.dll")] static extern bool OpenProcessToken(IntPtr p, uint q, out IntPtr t);
  [DllImport("advapi32.dll")] static extern bool GetTokenInformation(IntPtr t, int c, IntPtr b, int n, out int l);
  [DllImport("userenv.dll", CharSet=CharSet.Unicode)] static extern int DeriveAppContainerSidFromAppContainerName(string n, out IntPtr s);
  static string Sid(IntPtr s) { return new System.Security.Principal.SecurityIdentifier(s).Value; }
  // Con qué nombre está encerrado un proceso y cuántos permisos tiene. Vacío si anda suelto.
  public static string Encierro(int id) { IntPtr p = OpenProcess(0x1000, false, id), t; int l; string r = "";
    if (p == IntPtr.Zero || !OpenProcessToken(p, 8, out t)) return "no se pudo mirar";
    var b = Marshal.AllocHGlobal(4096);
    if (GetTokenInformation(t, 29, b, 4, out l) && Marshal.ReadInt32(b) != 0) {
      GetTokenInformation(t, 31, b, 4096, out l); r = Sid(Marshal.ReadIntPtr(b));
      GetTokenInformation(t, 30, b, 4096, out l); r += ", permisos: " + Marshal.ReadInt32(b); }
    Marshal.FreeHGlobal(b); CloseHandle(t); CloseHandle(p); return r; }
  public static string SidDe(string nombre) { IntPtr s; DeriveAppContainerSidFromAppContainerName(nombre, out s); return Sid(s); }
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Titulo(IntPtr h) { var s = new StringBuilder(400); GetWindowText(h, s, 400); return s.ToString(); }
  public static Bitmap Captura(IntPtr h) { R r; GetWindowRect(h, out r);
    var b = new Bitmap(r.Rr - r.L, r.B - r.T); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)
$pidi = "$Carpeta\Pidi-$Version\pidi.exe"; $muestras = "$Carpeta\Pidi-$Version\muestras"
$script:fallas = 0
function Exige($cond, $t) { if ($cond) { Anota "ok: $t" } else { Anota "FALLA: $t"; $script:fallas++ } }
function Ventana { [W]::FindWindow('Pidi', [NullString]::Value) }
function Aparece {
  foreach ($i in 1..300) { $h = Ventana; if ($h -ne 0 -and [W]::IsWindowVisible($h)) { break }; Start-Sleep -Milliseconds 10 }
  if ($h -eq 0) { throw 'la ventana no apareció' }
  $script:h = $h }
function Abre($archivo) {
  $script:p = Start-Process $pidi -ArgumentList "`"$archivo`"" -PassThru; Aparece; Start-Sleep -Milliseconds 500 }
# Las teclas van a la ventana activa: si no es la de Pidi, no se manda ninguna.
function Tecla([byte]$k, [switch]$Ctrl) {
  if ([W]::GetForegroundWindow() -ne $script:h) { [void][W]::SetForegroundWindow($script:h); Start-Sleep -Milliseconds 150 }
  if ([W]::GetForegroundWindow() -ne $script:h) { throw 'Pidi no tiene el foco: se detiene la prueba' }
  if ($Ctrl) { [W]::keybd_event(0x11, 0, 0, 0) }
  [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0)
  if ($Ctrl) { [W]::keybd_event(0x11, 0, 2, 0) }
  Start-Sleep -Milliseconds 250 }
# Un clic de verdad en la franja (control 13), y solo si Pidi está adelante.
function ClicFranja {
  $f = [W]::GetDlgItem($script:h, 13); if ($f -eq 0) { throw 'no hay franja' }
  if ([W]::GetForegroundWindow() -ne $script:h) { [void][W]::SetForegroundWindow($script:h); Start-Sleep -Milliseconds 150 }
  if ([W]::GetForegroundWindow() -ne $script:h) { throw 'Pidi no está adelante: se detiene la prueba' }
  $r = New-Object W+R; [void][W]::GetWindowRect($f, [ref]$r)
  [void][W]::SetCursorPos(($r.L + $r.Rr) / 2, ($r.T + $r.B) / 2); Start-Sleep -Milliseconds 200
  [W]::mouse_event(2, 0, 0, 0, 0); [W]::mouse_event(4, 0, 0, 0, 0) }
# La ventana del certificado es de Pidi: GW_ENABLEDPOPUP la encuentra sin mirar las de otros programas.
function Certificado($n) {
  foreach ($i in 1..60) { $c = [W]::GetWindow($script:h, 6); if ($c -ne 0 -and $c -ne $script:h -and [W]::IsWindowVisible($c)) { break }; Start-Sleep -Milliseconds 50 }
  $hay = $c -ne 0 -and $c -ne $script:h
  Exige $hay "$n abre el certificado ($([W]::Titulo($c)))"; if (-not $hay) { return }
  Start-Sleep -Milliseconds 700; $b = [W]::Captura($c); $b.Save("$salida\$n.png"); $b.Dispose()
  [void][W]::PostMessage($c, 0x10, 0, 0); Start-Sleep -Milliseconds 400
  Exige ([W]::IsWindowEnabled($script:h) -and [W]::GetForegroundWindow() -eq $script:h) 'al cerrarlo se vuelve a Pidi' }
function Foto($n) { if ($script:h -eq 0) { return }; $b = [W]::Captura($script:h); $b.Save("$salida\$n.png"); $b.Dispose() }
function Magenta { $b = [W]::Captura($script:h); $n = 0
  for ($y = 4; $y -lt $b.Height; $y += 12) { for ($x = 4; $x -lt $b.Width; $x += 12) {
    $c = $b.GetPixel($x, $y); if ($c.R -gt 250 -and $c.G -lt 5 -and $c.B -gt 250) { $n++ } } }
  $b.Dispose(); $n }
function Pixeles($rr, $g, $bb) { $b = [W]::Captura($script:h); $n = 0
  for ($y = 100; $y -lt $b.Height; $y += 3) { for ($x = 4; $x -lt $b.Width; $x += 3) {
    $c = $b.GetPixel($x, $y); if ($c.R -eq $rr -and $c.G -eq $g -and $c.B -eq $bb) { $n++ } } }
  $b.Dispose(); $n }
function Escribe($letras) { foreach ($l in $letras.ToUpper().ToCharArray()) { Tecla ([byte]$l) }; Start-Sleep -Milliseconds 400 }
function Cierra { [void][W]::PostMessage($script:h, 0x10, 0, 0); Exige ($script:p.WaitForExit(3000)) 'cierra' }

# Las preferencias son de quien usa el equipo: se guardan y al final se devuelven.
$clave = 'HKCU:\Software\Pidi'; $nombres = 'Presentacion', 'DesplazamientoSuave', 'EfectoApertura'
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
  $motor = @(Get-CimInstance Win32_Process -Filter "Name='pidi.exe' AND ParentProcessId=$($p.Id)")
  Exige ($motor.Count -eq 1) 'el motor es otro proceso'
  $esperado = "$([W]::SidDe('Pidi.Motor')), permisos: 0"; $encierro = [W]::Encierro($motor[0].ProcessId)
  Exige ($encierro -eq $esperado) "está encerrado ($encierro)"
  # En una pantalla chica abre a todo el ancho.
  Tecla 0x30; $entera = Magenta
  Tecla 0x32; $ancho = Magenta; Foto 2-ancho; Exige ($ancho -gt $entera) "a todo el ancho ($ancho)"
  Tecla 0x30; Exige ([Math]::Abs((Magenta) - $entera) -lt 8) 'vuelve a la página entera'
  [void][W]::ShowWindow($h, 3); Start-Sleep -Milliseconds 500; Foto 3-maximizada; Exige ((Magenta) -gt 20) 'maximizada'
  Cierra
  Abre "$muestras\factura.pdf"; $motor = Get-CimInstance Win32_Process -Filter "Name='pidi.exe' AND ParentProcessId=$($p.Id)"
  Stop-Process -Id $motor.ProcessId -Force; Start-Sleep -Milliseconds 500; Foto 3-sin-motor
  Exige (-not $p.HasExited -and (Magenta) -eq 0) 'si el motor se cae, Pidi lo dice y sigue'; Cierra
  Exige (-not (Get-Process pidi -ErrorAction SilentlyContinue)) 'al cerrar no queda ningún motor'
  # Imprime como una persona. Solo en un equipo de prueba: cambia la impresora predeterminada.
  if ($Entero) {
    Add-Type -AssemblyName System.Windows.Forms; $impreso = "$salida\impreso.pdf"
    Get-CimInstance Win32_Printer -Filter "Name='Microsoft Print to PDF'" | Invoke-CimMethod -MethodName SetDefaultPrinter | Out-Null
    Abre "$muestras\factura.pdf"; $ventana = $p; [W]::keybd_event(0x50, 0, 0, 0); [W]::keybd_event(0x50, 0, 2, 0); Start-Sleep 3
    [Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 3; [Windows.Forms.SendKeys]::SendWait("$impreso{ENTER}")
    foreach ($i in 1..40) { if ((Test-Path $impreso) -and (Get-Item $impreso).Length -gt 0) { break }; Start-Sleep -Milliseconds 250 }
    $ventana.Refresh(); $cargadas = @($ventana.Modules | ForEach-Object { $_.ModuleName })
    Exige ($cargadas.Count -gt 5 -and $cargadas -notcontains 'pdfium.dll') "la ventana nunca carga PDFium ($($cargadas.Count) bibliotecas)"
    Start-Sleep 1; Exige (@(Get-CimInstance Win32_Process -Filter "Name='pidi.exe' AND ParentProcessId=$($ventana.Id)").Count -eq 1) 'el motor que imprimió ya no está'
    Exige ((Magenta) -gt 50) 'sigue abierta después de imprimir'; Cierra
    Abre $impreso; Foto 3-impreso; Exige ((Magenta) -gt 20) 'lo impreso se ve'; Cierra
  }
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
  if ($Entero) { Tecla 0x43 -Ctrl; Start-Sleep 3; $t = Get-Clipboard -Raw
    Exige ($t -like 'Página 1 de 800*Página 800 de 800*') "Ctrl+C copia todo ($($t.Length) letras)" }
  Cierra
  Abre "$muestras\formulario.pdf"; Foto 7-formulario; Cierra
  Abre "$Carpeta\firmas\valida.pdf"; ClicFranja; Foto 8-franja; Certificado 9-certificado
  Tecla 0x32; Foto 10-despues; Cierra
  Abre "$Carpeta\firmas\dos-firmas.pdf"; ClicFranja; Start-Sleep -Milliseconds 300; Foto 11-menu
  foreach ($k in 0x28, 0x28, 0x0D) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 80 }
  Certificado 12-segundo; Cierra
  # Con el teclado: menú, siete renglones abajo, Hojas continuas. Con el complemento hay uno más, «Firmar…».
  $bajar = if (Test-Path "$Carpeta\Pidi-$Version\firma\pidi-firma.exe") { 8 } else { 7 }
  Abre "$muestras\largo.pdf"; Tecla 0x5D; foreach ($k in @(0x28) * $bajar + 0x0D) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0); Start-Sleep -Milliseconds 80 }
  Start-Sleep -Milliseconds 300; Exige ((Get-ItemProperty $clave).Presentacion -eq 1) 'recuerda las hojas continuas'
  foreach ($i in 1..12) { Tecla 0x28 }; Foto 13-continuas; Cierra
  Prefiere @{ Presentacion = 1; EfectoApertura = 1 }
  Abre "$muestras\largo.pdf"; Start-Sleep -Milliseconds 400; Foto 14-efecto; Exige ((Magenta) -gt 50) 'con el efecto de apertura'; Cierra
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
