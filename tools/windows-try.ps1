# Installs ScriptAI on a build computer, uses it with the keyboard, and photographs what it shows.
$ErrorActionPreference = 'Stop'
$shots = New-Item -ItemType Directory -Force shots
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class W {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  public static void Click(int x, int y) { SetCursorPos(x, y); System.Threading.Thread.Sleep(150);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero); System.Threading.Thread.Sleep(60); mouse_event(4, 0, 0, 0, UIntPtr.Zero); }
}
'@
function Shot($name) {
  $b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height
  [System.Drawing.Graphics]::FromImage($i).CopyFromScreen(0, 0, 0, 0, $i.Size)
  $i.Save("$shots\$name.png")
}
function Keys($k) { [System.Windows.Forms.SendKeys]::SendWait($k); Start-Sleep -Milliseconds 700 }

$setup = (Get-ChildItem dist\ScriptAI-Setup-*.exe)[0].FullName
Start-Process $setup '/VERYSILENT /SUPPRESSMSGBOXES' -Wait
$exe = "$env:LOCALAPPDATA\Programs\ScriptAI\ScriptAI.exe"
if (-not (Test-Path $exe)) { throw 'not installed' }

$p = Start-Process $exe -PassThru; Start-Sleep 12
if ($p.HasExited) { throw "ScriptAI stopped with $($p.ExitCode)" }
[W]::ShowWindow($p.MainWindowHandle, 3) | Out-Null; [W]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep 2; Shot '1-start'
Keys '^,'; Start-Sleep 2; Shot '2-settings'
Stop-Process $p; $p.WaitForExit()

# as Explorer opens a file: through the association
$file = (Get-ChildItem trial\*.scriptai)[0].FullName
$before = (Get-Item $file).LastWriteTime
Start-Process $file; Start-Sleep 12
$p = Get-Process ScriptAI
[W]::ShowWindow($p.MainWindowHandle, 3) | Out-Null; [W]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep 2
Keys '^{END}'; Keys '{ENTER}'; Keys 'Windows types here.'; Shot '3-script'
[W]::Click(75, 40); Start-Sleep 1; Shot '4-menu'; Keys '{ESC}'
Keys '^s'; Start-Sleep 3; Shot '5-saved'
if ((Get-Item $file).LastWriteTime -le $before) { throw 'Ctrl+S did not write the file' }
Keys '%2'; Start-Sleep 1; Shot '6-scenes'
Keys '^e'; Start-Sleep 2; Shot '7-export'
"Memory: {0:N0} MB" -f ((Get-Process -Id $p.Id).WorkingSet64 / 1MB)
Stop-Process $p
