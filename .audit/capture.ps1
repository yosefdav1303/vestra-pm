Add-Type -AssemblyName System.Drawing

$src = @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public class Cap {
  public delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);

  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }

  public static IntPtr Find(uint pid, string title) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid) {
        var sb = new System.Text.StringBuilder(256);
        GetWindowText(h, sb, 256);
        if (sb.ToString() == title) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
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

$main = [Cap]::Find($pidValue, "Vestra Productivity")
$notch = [Cap]::Find($pidValue, "Vestra Notch")

if ($main -ne [IntPtr]::Zero) { [Cap]::Shot($main, "C:\Codingan\Vestra PM\.audit\fase4-main.png") }
if ($notch -ne [IntPtr]::Zero) { [Cap]::Shot($notch, "C:\Codingan\Vestra PM\.audit\fase4-notch.png") }

Get-ChildItem "C:\Codingan\Vestra PM\.audit\fase4-*.png" | Select-Object Name, Length
