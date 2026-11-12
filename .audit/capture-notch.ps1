Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$src = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Text;

public class NotchCap {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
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

  public static RECT Rect(IntPtr h) { RECT r; GetWindowRect(h, out r); return r; }

  public static void Move(int x, int y) { SetCursorPos(x, y); }

  public static void Click(int x, int y) {
    SetCursorPos(x, y);
    System.Threading.Thread.Sleep(200);
    mouse_event(0x0002, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(80);
    mouse_event(0x0004, 0, 0, 0, IntPtr.Zero);
    System.Threading.Thread.Sleep(700);
  }

  public static void Shot(IntPtr h, string path) {
    RECT r; GetWindowRect(h, out r);
    int w = r.R - r.L, ht = r.B - r.T;
    if (w <= 0 || ht <= 0) { return; }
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
$notch = [NotchCap]::Find([uint32]$process.Id, "Vestra Notch")
if ($notch -eq [IntPtr]::Zero) { throw "Jendela notch tidak ditemukan" }

$start = [NotchCap]::Rect($notch)
"collapsed=$($start.L),$($start.T),$($start.R),$($start.B)"

# Hover tepat di tengah bar notch -> memicu mouseenter dan resize ke 312px.
$cx = [int](($start.L + $start.R) / 2)
$cy = [int](($start.T + $start.B) / 2)
[NotchCap]::Move($cx, $cy)
Start-Sleep -Milliseconds 1500

$open = [NotchCap]::Rect($notch)
"expanded=$($open.L),$($open.T),$($open.R),$($open.B) height=$($open.B - $open.T)"
[NotchCap]::Shot($notch, "C:\Codingan\Vestra PM\.audit\fase6-notch-expanded.png")

# Ketik di kolom pencarian notch (baris input ada di ~y+142 pada jendela 312px).
$searchY = $open.T + 142
[NotchCap]::Click(($open.L + 200), $searchY)
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait("note")
Start-Sleep -Seconds 2
[NotchCap]::Shot($notch, "C:\Codingan\Vestra PM\.audit\fase6-notch-search.png")

# Pindahkan kursor keluar -> kembali collapsed.
[NotchCap]::Move(($open.L - 40), ($open.B + 60))
Start-Sleep -Milliseconds 1200
$back = [NotchCap]::Rect($notch)
"collapsed-again height=$($back.B - $back.T)"
[NotchCap]::Shot($notch, "C:\Codingan\Vestra PM\.audit\fase6-notch-collapsed.png")

Get-ChildItem "C:\Codingan\Vestra PM\.audit\fase6-*.png" | Select-Object Name, Length
