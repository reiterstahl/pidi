# Las manos y los ojos de las pruebas en Windows: abre Pidi, le manda teclas, lo mira y anota. Lo cargan
# probar-windows.ps1 y probar-tienda.ps1, que antes ponen $Carpeta y $pidi. Solo captura la ventana de Pidi.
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
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int a, bool p);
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
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  public static string Titulo(IntPtr h) { var s = new StringBuilder(400); GetWindowText(h, s, 400); return s.ToString(); }
  public static Bitmap Captura(IntPtr h) { R r; GetWindowRect(h, out r);
    var b = new Bitmap(r.Rr - r.L, r.B - r.T); using (var g = Graphics.FromImage(b)) g.CopyFromScreen(r.L, r.T, 0, 0, b.Size); return b; }
}
'@
[void][W]::SetProcessDpiAwarenessContext([IntPtr]-4)
$script:fallas = 0
function Exige($cond, $t) { if ($cond) { Anota "ok: $t" } else { Anota "FALLA: $t"; $script:fallas++ } }
function Ventana { [W]::FindWindow('Pidi', [NullString]::Value) }
function Aparece {
  foreach ($i in 1..300) { $h = Ventana; if ($h -ne 0 -and [W]::IsWindowVisible($h)) { break }; Start-Sleep -Milliseconds 10 }
  if ($h -eq 0) { throw 'la ventana no apareció' }
  $script:h = $h }
function Abre($archivo) {
  $script:p = Start-Process $pidi -ArgumentList "`"$archivo`"" -PassThru; Aparece; Start-Sleep -Milliseconds 500 }
# Las letras siguen al idioma de Windows, igual que Pidi.
$letras = if ((Get-UICulture).TwoLetterISOLanguageName -eq 'es') { @{ Buscar = 0x42; Marcadores = 0x4D; Firmar = 0x46 } } else { @{ Buscar = 0x46; Marcadores = 0x42; Firmar = 0x53 } }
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

# Para firmar. $gaudi es la carpeta donde el complemento deja las copias.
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
function Copias { @(Get-ChildItem $gaudi -Directory -Filter 'firma-*' -ErrorAction SilentlyContinue).Count }
function Envia($n) {
  $habia = Copias; Tecla 0x0D; Exige (Espera 80 { (Copias) -gt $habia }) "$n`: entrega la copia"; Start-Sleep -Milliseconds 800
  Exige ((VentanaPin) -eq 0 -and [W]::IsWindowEnabled($script:h) -and [W]::GetForegroundWindow() -eq $script:h) "$n`: espera sin otra ventana"
  Foto "$n-espera" }
function Firmada($n, $titulo) {
  Exige (Espera 200 { [W]::Titulo($script:h) -eq "$titulo.pdf - Pidi" }) "$n`: abre la copia firmada ($([W]::Titulo($script:h)))"
  Exige (Espera 100 { (Pixeles 225 243 232) -gt 300 }) "$n`: la franja sale en verde"; Foto "$n-listo"
  Exige ([W]::IsWindowEnabled($script:h) -and [W]::GetForegroundWindow() -eq $script:h) "$n`: se vuelve a Pidi" }
