# Prueba en un Windows real, con la sesión iniciada: usa Pidi como una persona y luego mide.
# Lo lanza tools/en-windows.sh. Solo captura la ventana de Pidi, nunca el resto del escritorio.
param([string]$Carpeta, [string]$Medidor = '')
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
  [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Titulo(IntPtr h) { var s = new StringBuilder(400); GetWindowText(h, s, 400); return s.ToString(); }
  public static Bitmap Captura(IntPtr h) { R r; GetWindowRect(h, out r);
    var b = new Bitmap(r.Rr - r.L, r.B - r.T); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)
$pidi = "$Carpeta\Pidi-0.1.1\pidi.exe"; $muestras = "$Carpeta\Pidi-0.1.0\muestras"
$script:fallas = 0
function Exige($cond, $t) { if ($cond) { Anota "ok: $t" } else { Anota "FALLA: $t"; $script:fallas++ } }
function Ventana { [W]::FindWindow('Pidi', [NullString]::Value) }
function Abre($archivo) {
  $script:p = Start-Process $pidi -ArgumentList "`"$archivo`"" -PassThru
  foreach ($i in 1..100) { $h = Ventana; if ($h -ne 0 -and [W]::IsWindowVisible($h)) { break }; Start-Sleep -Milliseconds 30 }
  if ($h -eq 0) { throw 'la ventana no apareció' }
  Start-Sleep -Milliseconds 500; $script:h = $h }
# Las teclas van a la ventana activa: si no es la de Pidi, no se manda ninguna.
function Tecla([byte]$k, [switch]$Ctrl) {
  if ([W]::GetForegroundWindow() -ne $script:h) { [void][W]::SetForegroundWindow($script:h); Start-Sleep -Milliseconds 150 }
  if ([W]::GetForegroundWindow() -ne $script:h) { throw 'Pidi no tiene el foco: se detiene la prueba' }
  if ($Ctrl) { [W]::keybd_event(0x11, 0, 0, 0) }
  [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0)
  if ($Ctrl) { [W]::keybd_event(0x11, 0, 2, 0) }
  Start-Sleep -Milliseconds 250 }
function Foto($n) { $b = [W]::Captura($script:h); $b.Save("$salida\$n.png"); $b.Dispose() }
function Magenta { $b = [W]::Captura($script:h); $n = 0
  for ($y = 4; $y -lt $b.Height; $y += 12) { for ($x = 4; $x -lt $b.Width; $x += 12) {
    $c = $b.GetPixel($x, $y); if ($c.R -gt 250 -and $c.G -lt 5 -and $c.B -gt 250) { $n++ } } }
  $b.Dispose(); $n }
function Cierra { [void][W]::PostMessage($script:h, 0x10, 0, 0); Exige ($script:p.WaitForExit(3000)) 'cierra' }

$escritorio = New-Object -ComObject Shell.Application
$escritorio.MinimizeAll(); Start-Sleep -Milliseconds 700
try {
  $raro = "$salida\carpeta con espacios ñandú 東京"; New-Item -ItemType Directory -Force $raro | Out-Null
  Copy-Item "$muestras\factura.pdf" "$raro\Factura №1 año 2026.pdf"
  Abre "$raro\Factura №1 año 2026.pdf"; Foto 1-factura
  Exige ([W]::Titulo($h) -eq 'Factura №1 año 2026.pdf - Pidi') 'ruta con espacios y Unicode'
  Anota "ppp de la ventana: $([W]::GetDpiForWindow($h))"
  $entera = Magenta; Exige ($entera -gt 50) "la página se ve ($entera)"
  Tecla 0x32; $ancho = Magenta; Foto 2-ancho; Exige ($ancho -gt $entera) "a todo el ancho ($ancho)"
  Tecla 0x30; Exige ([Math]::Abs((Magenta) - $entera) -lt 8) 'vuelve a la página entera'
  [void][W]::ShowWindow($h, 3); Start-Sleep -Milliseconds 500; Foto 3-maximizada; Exige ((Magenta) -gt 50) 'maximizada'
  Cierra
  Abre "$muestras\largo.pdf"; Tecla 0x27; Exige ((Magenta) -eq 0) 'página siguiente'
  Tecla 0x47 -Ctrl
  foreach ($k in 0x38, 0x30, 0x30) { [W]::keybd_event($k, 0, 0, 0); [W]::keybd_event($k, 0, 2, 0) }
  Tecla 0x0D; Foto 4-pagina-800; Tecla 0x24; Exige ((Magenta) -gt 50) 'Ctrl+G y de vuelta al inicio'; Cierra
  Abre "$muestras\factura-sin-fuentes.pdf"; Foto 5-sin-fuentes; Exige ((Magenta) -gt 50) 'fuentes del sistema'; Cierra
  Abre "$muestras\protegido.pdf"; Foto 6-protegido; Cierra
  Abre "$muestras\formulario.pdf"; Foto 7-formulario; Cierra
  Anota "Fallas: $script:fallas"
  if ($Medidor) {
    $m = Start-Process "$Carpeta\Pidi-0.1.1\medidor.exe" -ArgumentList $Medidor -WindowStyle Hidden -PassThru `
      -RedirectStandardOutput "$salida\medidor.txt" -RedirectStandardError "$salida\medidor-errores.txt"
    if (-not $m.WaitForExit(420000)) { $m.Kill(); Anota 'FALLA: el medidor no terminó a tiempo' }
  }
} catch { Anota "FALLA: $_" } finally {
  if ($script:p -and -not $script:p.HasExited) { $script:p.Kill() }
  $escritorio.UndoMinimizeAll()
  Set-Content "$salida\termino.txt" 'listo'
}
