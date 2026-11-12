Add-Type -AssemblyName System.Drawing

$src = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class Ui {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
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
    System.Threading.Thread.Sleep(120);
    mouse_event(0x0002, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(60);
    mouse_event(0x0004, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(650);
  }

  public static void Shot(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    int w = r.R - r.L, ht = r.B - r.T;
    using (var bmp = new Bitmap(w, ht, PixelFormat.Format32bppArgb)) {
      using (var g = Graphics.FromImage(bmp)) {
        IntPtr hdc = g.GetHdc();
        PrintWindow(h, hdc, 2);
        g.ReleaseHdc(hdc);
      }
      bmp.Save(path, ImageFormat.Png);
    }
  }
}
'@

Add-Type -TypeDefinition $src -ReferencedAssemblies System.Drawing

$process = Get-Process vestra -ErrorAction Stop
$pidValue = [uint32]$process.Id
$main = [Ui]::Find($pidValue, "Vestra Productivity")
if ($main -eq [IntPtr]::Zero) { throw "Jendela utama tidak ditemukan" }

$rect = New-Object Ui+RECT
[Ui]::GetWindowRect($main, [ref]$rect) | Out-Null
$left = $rect.L
$top = $rect.T
[Ui]::SetForegroundWindow($main) | Out-Null
Start-Sleep -Milliseconds 500

$pages = @(
  @{ name = "notes"; y = 263 },
  @{ name = "scrum"; y = 300 },
  @{ name = "files"; y = 337 },
  @{ name = "assistant"; y = 374 },
  @{ name = "discover"; y = 411 },
  @{ name = "inbox"; y = 504 },
  @{ name = "archive"; y = 541 },
  @{ name = "settings"; y = 578 }
)

foreach ($page in $pages) {
  [Ui]::Click(($left + 116), ($top + $page.y))
  Start-Sleep -Milliseconds 400
  [Ui]::Shot($main, "C:\Codingan\Vestra PM\.audit\fase5-$($page.name).png")
}

Get-ChildItem "C:\Codingan\Vestra PM\.audit\fase5-*.png" | Select-Object Name, Length
