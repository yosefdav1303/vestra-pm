Add-Type -AssemblyName System.Drawing

$src = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class Ui10 {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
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
    System.Threading.Thread.Sleep(240);
    mouse_event(0x0002, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(100);
    mouse_event(0x0004, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(900);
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
$main = [Ui10]::Find([uint32]$process.Id, "Vestra Productivity")
if ($main -eq [IntPtr]::Zero) { throw "Jendela utama tidak ditemukan" }

[Ui10]::SetForegroundWindow($main) | Out-Null
Start-Sleep -Milliseconds 1200

# Pemanasan fokus di area konten (bukan drag region topbar).
$warm = New-Object Ui10+RECT
[Ui10]::GetWindowRect($main, [ref]$warm) | Out-Null
[Ui10]::Click(($warm.L + 900), ($warm.T + 600))
Start-Sleep -Milliseconds 600

# Ambil rect BARU setelah window benar-benar fokus.
$rect = New-Object Ui10+RECT
[Ui10]::GetWindowRect($main, [ref]$rect) | Out-Null
"rect=$($rect.L),$($rect.T),$($rect.R),$($rect.B)"

$offsets = @(579, 577, 574, 583)
foreach ($offset in $offsets) {
  [Ui10]::Click(($rect.L + 116), ($rect.T + $offset))
  Start-Sleep -Milliseconds 700
  $path = "C:\Codingan\Vestra PM\.audit\fase5-settings-$offset.png"
  [Ui10]::ShotScreen($main, $path)
}

Get-ChildItem "C:\Codingan\Vestra PM\.audit\fase5-settings-*.png" | Select-Object Name, Length
