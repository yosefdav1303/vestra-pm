Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$src = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class Ui4 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);

  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }

  public static IntPtr Find(uint pid, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid) {
        var sb = new StringBuilder(256);
        GetWindowText(h, sb, 256);
        if (sb.ToString() == title) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }

  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    System.Threading.Thread.Sleep(160);
    mouse_event(0x0002, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(70);
    mouse_event(0x0004, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(600);
  }

  public static void ShotScreen(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    int w = r.R - r.L, ht = r.B - r.T;
    using (var bmp = new Bitmap(w, ht))
    using (var g = Graphics.FromImage(bmp)) {
      g.CopyFromScreen(r.L, r.T, 0, 0, new Size(w, ht));
      bmp.Save(path, ImageFormat.Png);
    }
  }
}
'@

Add-Type -TypeDefinition $src -ReferencedAssemblies System.Drawing

$process = Get-Process vestra -ErrorAction Stop
$pidValue = [uint32]$process.Id
$main = [Ui4]::Find($pidValue, "Vestra Productivity")
if ($main -eq [IntPtr]::Zero) { throw "Jendela utama tidak ditemukan" }

[Ui4]::ShowWindow($main, 9) | Out-Null
[Ui4]::SetForegroundWindow($main) | Out-Null
Start-Sleep -Milliseconds 900

$rect = New-Object Ui4+RECT
[Ui4]::GetWindowRect($main, [ref]$rect) | Out-Null
$left = $rect.L
$top = $rect.T

# Settings
[Ui4]::Click(($left + 116), ($top + 578))
Start-Sleep -Milliseconds 500
[Ui4]::ShotScreen($main, "C:\Codingan\Vestra PM\.audit\fase5-settings.png")

# Discover
[Ui4]::Click(($left + 116), ($top + 411))
Start-Sleep -Milliseconds 500
[Ui4]::Click(($left + 800), ($top + 281))
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait("tauri react")
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
Start-Sleep -Seconds 5
[Ui4]::ShotScreen($main, "C:\Codingan\Vestra PM\.audit\fase5-discover-web.png")

# GitHub tab
[Ui4]::Click(($left + 540), ($top + 350))
Start-Sleep -Seconds 5
[Ui4]::ShotScreen($main, "C:\Codingan\Vestra PM\.audit\fase5-discover-github.png")

Get-ChildItem "C:\Codingan\Vestra PM\.audit\fase5-settings.png", "C:\Codingan\Vestra PM\.audit\fase5-discover-*.png" | Select-Object Name, Length
