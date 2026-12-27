# Clicks in, or captures, the Chess Trainer window that WSLg shows on the Windows desktop.
# Only that window is captured, even if others cover it. Started by run.sh.
param([string]$Click, [string]$Shot)

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Text; using System.Runtime.InteropServices;
public class Native {
  public delegate bool Callback(IntPtr window, IntPtr data);
  public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(Callback callback, IntPtr data);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr window, StringBuilder text, int length);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr window, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
  public static IntPtr Find() {
    IntPtr found = IntPtr.Zero;
    EnumWindows((window, data) => {
      var text = new StringBuilder(200);
      GetWindowText(window, text, 200);
      // WSLg adds the distribution's name after the title.
      if (IsWindowVisible(window) && text.ToString().StartsWith("Chess Trainer")) found = window;
      return true;
    }, IntPtr.Zero);
    return found;
  }
}
"@
[void][Native]::SetProcessDPIAware()

$window = [Native]::Find()
if ($window -eq [IntPtr]::Zero) { "window not found"; exit 1 }

if ($Click) {
  $x, $y = $Click.Split(",") | ForEach-Object { [int]$_ }
  $at = [IntPtr](($y -shl 16) -bor $x)
  [void][Native]::PostMessage($window, 0x200, [IntPtr]0, $at)  # move
  Start-Sleep -Milliseconds 150
  [void][Native]::PostMessage($window, 0x201, [IntPtr]1, $at)  # press
  Start-Sleep -Milliseconds 80
  [void][Native]::PostMessage($window, 0x202, [IntPtr]0, $at)  # release
  Start-Sleep -Milliseconds 1200
  $window = [Native]::Find()
  if ($window -eq [IntPtr]::Zero) { "window closed"; exit 0 }
}

$rect = New-Object Native+Rect
[void][Native]::GetWindowRect($window, [ref]$rect)
$width = $rect.Right - $rect.Left
$height = $rect.Bottom - $rect.Top

if ($Shot) {
  $bitmap = New-Object Drawing.Bitmap $width, $height
  $graphics = [Drawing.Graphics]::FromImage($bitmap)
  $dc = $graphics.GetHdc()
  $ok = [Native]::PrintWindow($window, $dc, 2)
  $graphics.ReleaseHdc($dc)
  if (-not $ok) { "capture failed"; exit 1 }
  $bitmap.Save($Shot)
}
"${width}x${height}"
