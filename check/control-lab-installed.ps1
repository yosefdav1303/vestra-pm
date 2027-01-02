param([string]$Setup,[string]$StopMode="keyboard")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Path check/control-lab-win.cs
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr w, out R r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr w, ref P p);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr w, IntPtr a, int x, int y, int cx, int cy, uint f);
  private delegate bool Each(IntPtr w, IntPtr d);
  [DllImport("user32.dll")] private static extern bool EnumWindows(Each e, IntPtr d);
  [DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] private static extern int GetWindowText(IntPtr w, System.Text.StringBuilder s, int n);
  static string Title(IntPtr w) { var s = new System.Text.StringBuilder(200); GetWindowText(w, s, 200); return s.ToString(); }
  static bool Ours(IntPtr w) { uint p; GetWindowThreadProcessId(w, out p); try { return System.Diagnostics.Process.GetProcessById((int)p).ProcessName == "Vestra"; } catch { return false; } }
  // The main window is the one of ours that is tall enough; the Notch and widgets are small.
  public static IntPtr Main() {
    var found = IntPtr.Zero;
    EnumWindows((w, d) => { R r; if (IsWindowVisible(w) && Ours(w) && Title(w) == "Vestra" && GetWindowRect(w, out r) && r.b - r.t > 380) { found = w; return false; } return true; }, IntPtr.Zero);
    return found;
  }
  public static IntPtr Notch() {
    var found=IntPtr.Zero;
    EnumWindows((w,d)=>{ R r; if(IsWindowVisible(w)&&Ours(w)&&GetWindowRect(w,out r)&&r.t<=45&&r.b-r.t>20&&r.b-r.t<380&&r.r-r.l>80){found=w;return false;}return true;},IntPtr.Zero);
    return found;
  }
  public static string All() {
    var s = "";
    EnumWindows((w, d) => { R r; GetWindowRect(w, out r); if (Ours(w)) s += Title(w) + " " + IsWindowVisible(w) + " " + r.l + "," + r.t + "," + r.r + "," + r.b + "\n"; return true; }, IntPtr.Zero);
    return s;
  }
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] private static extern IntPtr GetAncestor(IntPtr w, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  public static IntPtr RootAt(int x,int y) { return GetAncestor(WindowFromPoint(new P { x=x,y=y }),2); }
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
}
"@
$script:x = 0; $script:y = 0
function Place {
  $w = [IntPtr]::Zero
  foreach ($i in 1..25) {
    $w = [W]::Main()
    if ($w -ne [IntPtr]::Zero) { break }
    Start-Sleep -Seconds 1
  }
  if ($w -eq [IntPtr]::Zero) {
    $script:x = 0; $script:y = 0; Shot "no-window"
    Get-Process Vestra -ErrorAction SilentlyContinue | Format-List Id, MainWindowTitle, StartTime
    [W]::All()
    throw "no Vestra window"
  }
  Start-Sleep -Seconds 3
  $o = New-Object W+R; $c = New-Object W+R
  [W]::GetWindowRect($w, [ref]$o) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $dw = ($o.r - $o.l) - $c.r; $dh = ($o.b - $o.t) - $c.b
  [W]::SetWindowPos($w, [IntPtr]::Zero, 12, 56, 1000 + $dw, 680 + $dh, 0) | Out-Null
  [W]::SetForegroundWindow($w) | Out-Null
  Start-Sleep -Milliseconds 900
  $p = New-Object W+P; [W]::ClientToScreen($w, [ref]$p) | Out-Null; [W]::GetClientRect($w, [ref]$c) | Out-Null
  $script:x = $p.x; $script:y = $p.y
  "client $($c.r)x$($c.b) at $($p.x),$($p.y)"
}
function Short-ProfileShot([string]$label){
  $w=[W]::Main();$o=New-Object W+R;$c=New-Object W+R
  [W]::GetWindowRect($w,[ref]$o)|Out-Null;[W]::GetClientRect($w,[ref]$c)|Out-Null
  $dw=($o.r-$o.l)-$c.r;$dh=($o.b-$o.t)-$c.b
  [W]::SetWindowPos($w,[IntPtr]::Zero,12,56,1024+$dw,576+$dh,0)|Out-Null;Start-Sleep -Milliseconds 900
  $p=New-Object W+P;[W]::ClientToScreen($w,[ref]$p)|Out-Null;[W]::GetClientRect($w,[ref]$c)|Out-Null
  "REQUESTED_SHORT_PROFILE label=$label actual=$($c.r)x$($c.b) dpi=$([W]::GetDpiForWindow($w))" | Write-Host
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  if($p.x -ge $screen.Left -and $p.y -ge $screen.Top -and $p.x+$c.r -le $screen.Right -and $p.y+$c.b -le $screen.Bottom){
    $b=New-Object System.Drawing.Bitmap $c.r,$c.b;$g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($p.x,$p.y,0,0,$b.Size)
    $b.Save("$PWD\control-short-$label.png",[System.Drawing.Imaging.ImageFormat]::Png);$g.Dispose();$b.Dispose()
    $all=Dump-Controls "short-$label"
    foreach($key in @("bot-control-stop","bot-cancel","bot-create")){
      $matches=@($all|Where-Object{$_.Current.AutomationId -eq $key -and -not $_.Current.IsOffscreen})
      if($matches.Count -ne 1){throw "short viewport $key missing or duplicate"}
      $r=$matches[0].Current.BoundingRectangle
      if($r.Left -lt $p.x -or $r.Right -gt $p.x+$c.r -or $r.Top -lt $p.y -or $r.Bottom -gt $p.y+$c.b){throw "short viewport $key clipped"}
    }
  }else{"SHORT_SCREEN_UNAVAILABLE actual client exceeds visible desktop" | Write-Host}
  Place
}
function Press([int]$a, [int]$b) {
  [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 400
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 1100
}
function Rest([int]$a, [int]$b) { [W]::SetCursorPos($script:x + $a, $script:y + $b) | Out-Null; Start-Sleep -Milliseconds 900 }
function Shot([string]$name) {
  $b = New-Object System.Drawing.Bitmap 1000, 680
  $g = [System.Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($script:x, $script:y, 0, 0, $b.Size)
  $jpeg = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object MimeType -eq "image/jpeg"
  $q = New-Object System.Drawing.Imaging.EncoderParameters 1
  $q.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), ([long]82)
  $b.Save("$PWD\$name.jpg", $jpeg, $q); $g.Dispose(); $b.Dispose()
  "Screenshot saved: $name.jpg"
}
$app = Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$db = Join-Path $env:APPDATA "com.vestra.productivity\workspace\.vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep -Seconds 2 }
function Install([string]$setup) {
  $installer = Start-Process $setup -ArgumentList "/S" -Wait -PassThru; if ($installer.ExitCode -ne 0) { throw "installer exit $($installer.ExitCode)" }; Start-Sleep -Seconds 4; Stop-Vestra
  if (-not (Test-Path $script:app)) { throw "not installed" }
  "installed $script:app version $((Get-Item $script:app).VersionInfo.ProductVersion) sha $((Get-FileHash $script:app).Hash)"
}
function Open([string]$page) {
  $script:parentPid=[LabTest]::StartStandard($script:app,$page)
  Start-Sleep -Seconds 8
  if(-not (Get-Process -Id $script:parentPid -ErrorAction SilentlyContinue)){throw "Vestra closed by itself"}
  if(-not [LabTest]::StandardProcess($script:parentPid)){throw "blocked: candidate process is not a standard medium/low token"}
  "verified standard app process PID=$script:parentPid"
  Place
}


$script:askCount=0
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Dump-Controls([string]$label) {
  $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content "skill-controls-$label.txt"
  return $all
}
function Click-Rect($r) {
  Press ([int]($r.X+$r.Width/2-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
}
function Control([string]$name) {
  for($attempt=0; $attempt -lt 4; $attempt++) {
    $win=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
    $all=$win.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content ("skill-controls-"+($name -replace '[^a-zA-Z0-9]','-')+".txt")
    $match=@($all | Where-Object { $_.Current.Name -eq $name -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 })
    if ($match.Count -gt 0) { return $match[0].Current.BoundingRectangle }
    # Setup's Create button may be below the viewport.
    [W]::SetCursorPos($script:x+700,$script:y+500) | Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966696,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 700
  }
  throw "no visible control named $name"
}
function Press-Name([string]$name) {
  $r=Control $name
  Press ([int]($r.X+$r.Width/2-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
}
function Right-Name([string]$name) {
  $r=Control $name
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(8,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 80
  [W]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 800
}
function Notch-Decision([string]$name,[string]$key) {
    $condition=[System.Windows.Automation.Condition]::TrueCondition
    $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    for($attempt=1;$attempt -le 25;$attempt++){
      [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
      Start-Sleep -Milliseconds 900
      $notch=[W]::Notch()
      if($notch -eq [IntPtr]::Zero){continue}
      $top=[System.Windows.Automation.AutomationElement]::FromHandle($notch)
      $all=$top.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)
      $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)" } | Set-Content ("skill-controls-notch-"+$name+".txt")
      $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
      if($buttons.Count -eq 1){
        $bmp=New-Object System.Drawing.Bitmap 750,220
        $g=[System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen([int]($screen.X+$screen.Width/2)-375,$screen.Y,0,0,$bmp.Size)
        $bmp.Save("$PWD\\skill-permission-notch-$name.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$bmp.Dispose()
        $r=$buttons[0].Current.BoundingRectangle
        [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
        Start-Sleep -Milliseconds 450
        [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
        Start-Sleep -Seconds 4
        return
      }
    }
    [W]::All();throw ("real Notch "+$name+" control not found")
  }

function Profile([string]$bot) {
  # Real profile menu from the exact selected sidebar bot row (not title text).
  $key=if($bot -eq "Vestra"){"bot-0"}else{"bot-42"}
  $all=Dump-Controls ("control-profile-"+$key)
  $rows=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 20 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $bot -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
  if($rows.Count -ne 1){throw "exact sidebar bot row not found: $key"}
  $r=$rows[0].Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(8,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 800
  Press-Name "Bot settings"
  Start-Sleep -Seconds 2
}
# UIA may report an off-clip descendant as on-screen. For these scrolling
# controls, require its full rectangle inside the actual live profile pane.
function Live-ProfileControl([string]$name,[string]$key,[string]$label) {
  $all=Dump-Controls $label
  $body=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq "bot-profile-body" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Pane" -and $_.Current.ProcessId -eq $script:parentPid})
  if($body.Count -ne 1){throw "exact live profile pane not unique"}
  $clip=$body[0].Current.BoundingRectangle
  if($clip.Width -le 8 -or $clip.Height -le 8 -or $clip.Left -lt $script:x -or $clip.Right -gt $script:x+1000 -or $clip.Top -lt $script:y -or $clip.Bottom -gt $script:y+680){throw "profile clip outside client"}
  $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and $_.Current.BoundingRectangle.Height -gt 8 -and $_.Current.AutomationId -eq $key -and $_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.ProcessId -eq $script:parentPid})
  if($buttons.Count -gt 1){throw "duplicate exact $key"}
  if($buttons.Count -eq 1){
    $r=$buttons[0].Current.BoundingRectangle
    $inside=($r.Left -ge $clip.Left -and $r.Right -le $clip.Right -and $r.Top -ge $clip.Top -and $r.Bottom -le $clip.Bottom)
    "SCROLL_GATE_GEOMETRY key=$key rect=$r pane=$clip inside=$inside" | Write-Host
    if($inside){return $r}
  }
  return $null
}
function Press-ControlGate([string]$name,[string]$key) {
  [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
  [W]::mouse_event(0x800,0,0,[uint32]3600,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 250
  for($i=1;$i -le 20;$i++){
    $r=Live-ProfileControl $name $key "control-$key-$i"
    if($null -ne $r){
      $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
      [W]::SetCursorPos($x,$y)|Out-Null
      Start-Sleep -Milliseconds 400
      $now=Live-ProfileControl $name $key "control-$key-immediate"
      $main=[W]::Main()
      $rootAt=[W]::RootAt($x,$y)
      $foreground=[W]::GetForegroundWindow()
      $inside=($null -ne $now -and $x -ge $now.Left -and $x -lt $now.Right -and $y -ge $now.Top -and $y -lt $now.Bottom)
      $point=New-Object System.Windows.Point $x,$y
      $hit=[System.Windows.Automation.AutomationElement]::FromPoint($point)
      $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker
      $hitIsButton=$false
      for($n=0;$n -lt 8 -and $null -ne $hit;$n++){
        if($hit.Current.AutomationId -eq $key -and $hit.Current.Name -eq $name -and $hit.Current.ProcessId -eq $script:parentPid -and $hit.Current.ControlType.ProgrammaticName -eq "ControlType.Button"){$hitIsButton=$true;break}
        $hit=$walk.GetParent($hit)
      }
      "SCROLL_GATE_TARGET key=$key main=$main rootAt=$rootAt foreground=$foreground point=$x,$y inside=$inside uiaHit=$hitIsButton"
      if($main -eq [IntPtr]::Zero -or $rootAt -ne $main -or $foreground -ne $main -or -not $inside -or -not $hitIsButton){Shot "control-target-mismatch-$key";throw "SCROLL_GATE_TARGET_MISMATCH physical click not sent: $key"}
      Shot "control-before-$key"
      [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
      Start-Sleep -Milliseconds 90
      [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
      Start-Sleep -Milliseconds 1100
      return
    }
    [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  throw "actual physically reachable control missing $key"
}
function Oracle([string]$phase,[string]$action="",[string]$state="") {
  python check/control-lab-oracle.py $script:db $phase $action $state
  if($LASTEXITCODE -ne 0){throw "SQLite oracle failed: $phase"}
}
function Wait-Audit([string]$phase,[string]$action,[string]$state,[int]$limit=10){
  $deadline=(Get-Date).AddSeconds($limit)
  do{
    $result=python check/control-lab-oracle.py $script:db "wait" $action $state
    if($LASTEXITCODE -eq 0){Oracle $phase $action $state;return}
    Start-Sleep -Milliseconds 100
  }while((Get-Date)-lt $deadline)
  Oracle ("timeout-"+$phase) $action $state
  throw "audit did not reach $action $state"
}
function Select-Bot([int]$id,[string]$name){
  # Close profile drawer, then select the actual sidebar row by identity.
  Press 330 270
  $all=Dump-Controls "select-bot-$id"
  $row=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 20 -and ($_.Current.AutomationId -eq "bot-$id" -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
  if($row.Count -ne 1){throw "exact sidebar bot $id not found"}
  Click-Rect $row[0].Current.BoundingRectangle
}
function Lab {
  $w=[LabTest]::Lab()
  if($w -eq [IntPtr]::Zero){throw "real synthetic lab HWND absent"}
  $pid2=[LabTest]::Pid($w)
  if($pid2 -eq $script:parentPid -or -not [LabTest]::StandardProcess($pid2)){throw "not separate standard synthetic child"}
  return $w
}
function No-Lab([string]$name) {
  if([LabTest]::Lab() -ne [IntPtr]::Zero){throw "unexpected worker at $name"}
}
function FixtureText([int]$id,[string]$expected) {
  $w=Lab
  $actual=[LabTest]::LabText($w,$id)
  if($actual -ne $expected){throw "fixture control $id expected '$expected' got '$actual'"}
  "fixture control $id verified exactly"
}
function LabShot([string]$name,[IntPtr]$w) {
  $r=New-Object LabTest+R
  if(-not [LabTest]::GetWindowRect($w,[ref]$r)){throw "fixture bounds unavailable"}
  if(($r.r-$r.l) -le 0 -or ($r.b-$r.t) -le 0){throw "invalid fixture bounds"}
  $bmp=New-Object System.Drawing.Bitmap ($r.r-$r.l),($r.b-$r.t)
  $g=[System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen($r.l,$r.t,0,0,$bmp.Size)
  $bmp.Save("$PWD\\$name.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg)
  $g.Dispose();$bmp.Dispose()
}
function Fast-Notch([string]$name,[string]$key,[bool]$open=$true){
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  if($open){
    [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
    Start-Sleep -Milliseconds 850
  }
  $deadline=(Get-Date).AddMilliseconds($(if($open){4000}else{800}))
  do{
    $w=[W]::Notch()
    if($w -ne [IntPtr]::Zero){
      $all=[System.Windows.Automation.AutomationElement]::FromHandle($w).FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
      $matches=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and $_.Current.AutomationId -eq $key})
      if($matches.Count -eq 0){$matches=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.BoundingRectangle.Width -gt 8})}
      if($matches.Count -eq 1){
        $r=$matches[0].Current.BoundingRectangle
        [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
        $script:lastPhysicalClick=[System.Diagnostics.Stopwatch]::StartNew()
        [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
        Start-Sleep -Milliseconds 35
        [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
        return
      }
    }
    Start-Sleep -Milliseconds 25
  }while((Get-Date)-lt $deadline)
  throw "exact live Notch $key not visible"
}
function Wait-Active {
  $deadline=(Get-Date).AddMilliseconds(1200)
  do{
    $w=Lab
    if([LabTest]::LabText($w,103) -like "CONTROL ACTIVE*"){return $w}
    Start-Sleep -Milliseconds 15
  }while((Get-Date)-lt $deadline)
  throw "actual synthetic overlay banner not observed"
}
function Wait-Gone([int]$child,[int]$limit=1000,$start=$null){
  if($null -eq $start){$start=[System.Diagnostics.Stopwatch]::StartNew()}
  while((Get-Process -Id $child -ErrorAction SilentlyContinue) -and $start.ElapsedMilliseconds -lt $limit){Start-Sleep -Milliseconds 15}
  if(Get-Process -Id $child -ErrorAction SilentlyContinue){throw "owned child not terminated within $limit ms"}
  "verified child process termination in $($start.ElapsedMilliseconds) ms"
  No-Lab "termination"
}

function Physical-MainStopAfterTakeover([int]$child) {
  $original=Get-Process -Id $child -ErrorAction Stop
  $handle=$original.Handle
  $created=$original.StartTime.ToUniversalTime().Ticks
  if($original.HasExited -or $handle -eq [IntPtr]::Zero -or [LabTest]::Pid((Lab)) -ne $child){throw "Original owned fixture identity unavailable"}
  "MAIN_STOP_ORIGINAL PID=$child createdUtcTicks=$created handle=$handle"
  $beforeText=python check/control-lab-oracle.py $script:db "main-stop-before"
  if($LASTEXITCODE -ne 0){throw "Main Stop pre-audit failed"}
  $before=$beforeText|ConvertFrom-Json
  $beforeText
  $last=@($before.audit)[-1]
  if($last[0] -ne 9 -or $last[3] -ne "click" -or $last[5] -ne "stopped" -or $last[6] -ne "actuator_stopped"){throw "Expected exact takeover audit at row9"}
  [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
  [W]::mouse_event(0x800,0,0,[uint32]3600,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 250
  $r=$null
  for($i=1;$i -le 20;$i++){
    $all=Dump-Controls "main-stop-search-$i"
    $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and $_.Current.AutomationId -eq "bot-control-stop" -and $_.Current.Name -eq "Emergency stop" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"})
    if($buttons.Count -eq 1){
      $candidate=$buttons[0].Current.BoundingRectangle
      if($candidate.Y -ge $script:y -and $candidate.Y+$candidate.Height -le $script:y+680){$r=$candidate;break}
    }
    [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  if($null -eq $r){Shot "control-main-stop-missing";throw "MAIN_STOP_TARGET_MISSING exact unique button"}
  Shot "control-before-bot-control-stop"
  $x=[int]($r.X+$r.Width/2);$y=[int]($r.Y+$r.Height/2)
  [W]::SetCursorPos($x,$y)|Out-Null
  Start-Sleep -Milliseconds 400
  $main=[W]::Main()
  $rootAt=[W]::RootAt($x,$y)
  $foreground=[W]::GetForegroundWindow()
  $point=New-Object System.Windows.Point $x,$y
  $hit=[System.Windows.Automation.AutomationElement]::FromPoint($point)
  $walk=[System.Windows.Automation.TreeWalker]::RawViewWalker
  $hitIsStop=$false
  for($n=0;$n -lt 8 -and $null -ne $hit;$n++){
    "MAIN_STOP_HIT level=$n key=$($hit.Current.AutomationId) name=$($hit.Current.Name) pid=$($hit.Current.ProcessId) type=$($hit.Current.ControlType.ProgrammaticName)"
    if($hit.Current.AutomationId -eq "bot-control-stop" -and $hit.Current.Name -eq "Emergency stop" -and $hit.Current.ProcessId -eq $script:parentPid -and $hit.Current.ControlType.ProgrammaticName -eq "ControlType.Button"){$hitIsStop=$true;break}
    $hit=$walk.GetParent($hit)
  }
  $now=@((Dump-Controls "main-stop-immediate")|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq "bot-control-stop" -and $_.Current.Name -eq "Emergency stop" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"})
  $inside=$false
  if($now.Count -eq 1){$b=$now[0].Current.BoundingRectangle;$inside=($x -ge $b.Left -and $x -lt $b.Right -and $y -ge $b.Top -and $y -lt $b.Bottom)}
  "MAIN_STOP_TARGET main=$main rootAt=$rootAt foreground=$foreground parent=$script:parentPid point=$x,$y matching=$($now.Count) inside=$inside uiaHit=$hitIsStop"
  if($main -eq [IntPtr]::Zero -or $rootAt -ne $main -or $foreground -ne $main -or -not $inside -or -not $hitIsStop){Shot "control-main-stop-target-mismatch";throw "MAIN_STOP_TARGET_MISMATCH physical click not sent"}
  if($original.HasExited -or $original.StartTime.ToUniversalTime().Ticks -ne $created){throw "MAIN_STOP_ORIGINAL_CHANGED before click"}
  $physicalUtc=[DateTime]::UtcNow
  $sw=[System.Diagnostics.Stopwatch]::StartNew()
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 90
  [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  $remaining=[Math]::Max(0,1000-[int]$sw.ElapsedMilliseconds)
  $exited=$original.WaitForExit($remaining)
  $elapsed=$sw.ElapsedMilliseconds
  $original.Refresh()
  $sameExited=$original.HasExited
  $exitMs=$null
  if($sameExited){$exitMs=($original.ExitTime.ToUniversalTime()-$physicalUtc).TotalMilliseconds}
  $livePid=Get-Process -Id $child -ErrorAction SilentlyContinue
  $liveCreated=$null
  if($livePid){$liveCreated=$livePid.StartTime.ToUniversalTime().Ticks}
  "MAIN_STOP_EXIT observed=$exited originalExited=$sameExited elapsedMs=$elapsed exitMs=$exitMs livePid=$($null -ne $livePid) liveCreated=$liveCreated originalCreated=$created"
  $auditEnd=[DateTime]::UtcNow.AddSeconds(2)
  do {
    $afterText=python check/control-lab-oracle.py $script:db "main-stop-after"
    if($LASTEXITCODE -ne 0){throw "Main Stop post-audit failed"}
    $afterText
    $after=$afterText|ConvertFrom-Json
    $new=@($after.audit|Where-Object{$_[0] -gt $last[0]})
    if($new.Count -gt 0){break}
    Start-Sleep -Milliseconds 100
  } while([DateTime]::UtcNow -lt $auditEnd)
  $receipt=@($new|Where-Object{$_[0] -eq 10 -and $_[1] -eq 0 -and $_[2] -eq 0 -and $_[3] -eq "stop" -and $_[4] -eq "workspace" -and $_[5] -eq "stopped" -and $_[6] -eq "physical_stop"})
  "MAIN_STOP_RECEIPT newRows=$($new.Count) exactNewStop=$($receipt.Count)"
  Shot "control-main-stop-after"
  [void](Dump-Controls "main-stop-after")
  if(-not $sameExited -or -not $exited -or $null -eq $exitMs -or $exitMs -lt 0 -or $exitMs -gt 1000 -or $elapsed -gt 1000){throw "MAIN_STOP_ORIGINAL_NOT_TERMINATED_WITHIN_1000MS"}
  if($new.Count -ne 1 -or $receipt.Count -ne 1){throw "MAIN_STOP_EXACT_NEW_AUDIT_MISSING"}
  No-Lab "termination"
  $original.Dispose()
  "MAIN_STOP_EXACT_PHYSICAL_TARGET_AND_RECEIPT_PASS original process terminated in $exitMs ms"
}

function Stage([string]$name,[string]$key,[string]$action){
  Place
  Press-ControlGate $name $key
  Wait-Audit "stage-$action" $action "waiting"
}
function Accept([string]$action){
  Fast-Notch "Accept exact computer control review" "notch-control-accept"
  Wait-Audit "accept-$action" $action "completed" 12
  Place
}
function Launch-Lab {
  Stage "Open synthetic lab review" "bot-fixture-launch" "open_app"
  No-Lab "before physical launch Accept"
  Accept "open_app"
  $w=Lab
  "owned fixture actual PID=$([LabTest]::Pid($w))"
  FixtureText 104 "Fixture count: 0"
}

# Physical keyboard input on a compact foreground profile. Never set control
# focus programmatically or invoke the accessibility element.
function Send-Tab([bool]$reverse=$false){
  if($reverse){[W]::keybd_event(0x10,0,0,[UIntPtr]::Zero)}
  try{
    [W]::keybd_event(0x09,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 40
    [W]::keybd_event(0x09,0,2,[UIntPtr]::Zero)
  }finally{if($reverse){[W]::keybd_event(0x10,0,2,[UIntPtr]::Zero)}}
  Start-Sleep -Milliseconds 90
}
function Focused-Stop {
  $f=[System.Windows.Automation.AutomationElement]::FocusedElement
  if($null -eq $f){return $false}
  "KEYBOARD_FOCUS key=$($f.Current.AutomationId) name=$($f.Current.Name) pid=$($f.Current.ProcessId) focused=$($f.Current.HasKeyboardFocus)" | Write-Host
  return ($f.Current.AutomationId -eq "bot-control-stop" -and $f.Current.Name -eq "Emergency stop" -and $f.Current.ProcessId -eq $script:parentPid -and $f.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $f.Current.HasKeyboardFocus -and $f.Current.IsKeyboardFocusable -and -not $f.Current.IsOffscreen)
}
function Notch-Pending([bool]$expected) {
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
  Start-Sleep -Milliseconds 850
  $deadline=(Get-Date).AddMilliseconds(4000)
  $seen=0
  do{
    $w=[W]::Notch()
    if($w -ne [IntPtr]::Zero){
      $all=[System.Windows.Automation.AutomationElement]::FromHandle($w).FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
      $all|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}|Set-Content "skill-controls-keyboard-notch-$expected.txt"
      $matches=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq "notch-control-accept" -and $_.Current.Name -eq "Accept exact computer control review" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.ProcessId -eq $script:parentPid})
      "KEYBOARD_PENDING_ACCEPT expected=$expected count=$($matches.Count)"
      if($expected -and $matches.Count -eq 1){return}
      if(-not $expected){
        if($matches.Count -ne 0){throw "stale exact Notch approval still visible"}
        if($all.Count -gt 0){$seen++}
        if($seen -ge 3){return}
      }
    }
    Start-Sleep -Milliseconds 100
  }while((Get-Date)-lt $deadline)
  throw "keyboard diagnostic Notch or pending review not visible as expected"
}
function Read-Audit([string]$phase){
  $raw=python check/control-lab-oracle.py $script:db $phase
  if($LASTEXITCODE -ne 0){throw "keyboard audit failed $phase"}
  $raw|Write-Host
  return ($raw|ConvertFrom-Json)
}
function Keyboard-Stop([int]$child){
  $original=Get-Process -Id $child -ErrorAction Stop
  $handle=$original.Handle
  $created=$original.StartTime.ToUniversalTime().Ticks
  if($original.HasExited -or $handle -eq [IntPtr]::Zero -or [LabTest]::Pid((Lab)) -ne $child){throw "keyboard original child identity unavailable"}
  "KEYBOARD_STOP_ORIGINAL PID=$child createdUtcTicks=$created handle=$handle" | Write-Host
  $before=Read-Audit "keyboard-stop-before"
  $pending=@($before.audit|Where-Object{$_[3] -eq "type" -and $_[5] -eq "waiting"})
  $last=@($before.audit)[-1]
  if($pending.Count -ne 1 -or $last[0] -ne $pending[0][0] -or @($before.audit|Where-Object{$_[3] -eq "stop"}).Count -ne 0){throw "expected a single fresh waiting type review, no Stop"}
  $main=[W]::Main()
  $client=New-Object W+R
  [W]::GetClientRect($main,[ref]$client)|Out-Null
  if($client.r -ne 1000 -or $client.b -ne 680 -or [W]::GetForegroundWindow() -ne $main){throw "wrong compact foreground window"}
  # At least one physical Tab; no programmatic focus. Shift+Tab then Tab
  # proves traversal away and back, not an accidental existing focus.
  if($StopMode -eq "keyboard"){
  $focused=$false
  for($i=1;$i -le 40;$i++){
    if([W]::GetForegroundWindow() -ne $main){throw "focus left exact main window"}
    Send-Tab
    if(Focused-Stop){$focused=$true;break}
  }
  if(-not $focused){Shot "control-keyboard-focus-missing";throw "keyboard Tab never reached exact Stop"}
  Send-Tab $true
  if(Focused-Stop){throw "Shift+Tab did not leave Stop"}
  Send-Tab
  if(-not (Focused-Stop)){Shot "control-keyboard-focus-return-missing";throw "Tab did not return to Stop after Shift+Tab"}
  }
  $all=Dump-Controls "keyboard-stop-focused"
  $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq "bot-control-stop" -and $_.Current.Name -eq "Emergency stop" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.ProcessId -eq $script:parentPid})
  if($buttons.Count -ne 1){throw "keyboard Stop not unique"}
  $r=$buttons[0].Current.BoundingRectangle
  if($r.Width -le 8 -or $r.Height -le 8 -or $r.Left -lt $script:x -or $r.Right -gt ($script:x+1000) -or $r.Top -lt $script:y -or $r.Bottom -gt ($script:y+680)){throw "focused Stop outside compact viewport"}
  $body=@($all|Where-Object{$_.Current.AutomationId -eq "bot-profile-body" -and $_.Current.ProcessId -eq $script:parentPid -and -not $_.Current.IsOffscreen})
  if($body.Count -ne 1 -or $r.Top -lt $body[0].Current.BoundingRectangle.Bottom){throw "skill marketplace Stop not fixed outside profile body"}
  if(@($all|Where-Object{$_.Current.AutomationId -eq "bot-marketplace-back" -and $_.Current.ProcessId -eq $script:parentPid -and -not $_.Current.IsOffscreen}).Count -ne 1){throw "real skill marketplace not open"}
  Shot "control-keyboard-stop-focused" | Write-Host
  if([W]::GetForegroundWindow() -ne $main -or ($StopMode -eq "keyboard" -and -not (Focused-Stop)) -or $original.HasExited -or $original.StartTime.ToUniversalTime().Ticks -ne $created){throw "keyboard exact focus or original child changed"}
  $immediate=Read-Audit "keyboard-stop-immediate"
  if(@($immediate.audit|Where-Object{$_[0] -eq $last[0] -and $_[3] -eq "type" -and $_[5] -eq "waiting"}).Count -ne 1 -or @($immediate.audit).Count -ne @($before.audit).Count){throw "pending exact review changed before Enter"}
  if([W]::GetForegroundWindow() -ne $main -or ($StopMode -eq "keyboard" -and -not (Focused-Stop))){throw "keyboard focus changed before Enter"}
  if($StopMode -eq "mouse"){
    $mx=[int]($r.X+$r.Width/2);$my=[int]($r.Y+$r.Height/2);[W]::SetCursorPos($mx,$my)|Out-Null;Start-Sleep -Milliseconds 150
    $hit=[System.Windows.Automation.AutomationElement]::FromPoint((New-Object System.Windows.Point $mx,$my));$walk=[System.Windows.Automation.TreeWalker]::RawViewWalker;$ok=$false
    for($i=0;$i -lt 8 -and $null -ne $hit;$i++){if($hit.Current.AutomationId -eq "bot-control-stop" -and $hit.Current.Name -eq "Emergency stop" -and $hit.Current.ProcessId -eq $script:parentPid -and $hit.Current.ControlType.ProgrammaticName -eq "ControlType.Button"){$ok=$true;break};$hit=$walk.GetParent($hit)}
    if(-not $ok -or [W]::RootAt($mx,$my) -ne $main -or [W]::GetForegroundWindow() -ne $main){throw "marketplace physical mouse Stop target mismatch"}
    "MARKETPLACE_MOUSE_STOP_HIT point=$mx,$my exact=$ok" | Write-Host
  }
  # parts::btn explicitly installs press_on_return. Enter is the only
  # activation; record time from physical key-down, with no repeat.
  $physicalUtc=[DateTime]::UtcNow
  $sw=[System.Diagnostics.Stopwatch]::StartNew()
  if($StopMode -eq "keyboard"){
    [W]::keybd_event(0x0d,0,0,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 35
    [W]::keybd_event(0x0d,0,2,[UIntPtr]::Zero)
  }else{[W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 90;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)}
  $remaining=[Math]::Max(0,1000-[int]$sw.ElapsedMilliseconds)
  $exited=$original.WaitForExit($remaining)
  $elapsed=$sw.ElapsedMilliseconds
  $original.Refresh()
  $sameExited=$original.HasExited
  $exitMs=$null
  if($sameExited){$exitMs=($original.ExitTime.ToUniversalTime()-$physicalUtc).TotalMilliseconds}
  $livePid=Get-Process -Id $child -ErrorAction SilentlyContinue
  $liveCreated=$null
  if($livePid){$liveCreated=$livePid.StartTime.ToUniversalTime().Ticks}
  "KEYBOARD_STOP_EXIT observed=$exited originalExited=$sameExited elapsedMs=$elapsed exitMs=$exitMs livePid=$($null -ne $livePid) liveCreated=$liveCreated originalCreated=$created" | Write-Host
  $auditEnd=[DateTime]::UtcNow.AddSeconds(2)
  do{
    $after=Read-Audit "keyboard-stop-after"
    $new=@($after.audit|Where-Object{$_[0] -gt $last[0]})
    if($new.Count -gt 0){break}
    Start-Sleep -Milliseconds 100
  }while([DateTime]::UtcNow -lt $auditEnd)
  $receipt=@($new|Where-Object{$_[1] -eq 0 -and $_[2] -eq 0 -and $_[3] -eq "stop" -and $_[4] -eq "workspace" -and $_[5] -eq "stopped" -and $_[6] -eq "physical_stop"})
  $fenced=@($after.audit|Where-Object{$_[0] -eq $last[0] -and $_[3] -eq "type" -and $_[5] -eq "stopped" -and $_[6] -eq "emergency_stop"})
  "KEYBOARD_STOP_RECEIPT newRows=$($new.Count) exactNewStop=$($receipt.Count) fencedPending=$($fenced.Count)" | Write-Host
  Shot "control-keyboard-stop-after" | Write-Host
  if(-not $sameExited -or -not $exited -or $null -eq $exitMs -or $exitMs -lt 0 -or $exitMs -gt 1000 -or $elapsed -gt 1000){throw "KEYBOARD_STOP_ORIGINAL_NOT_TERMINATED_WITHIN_1000MS"}
  if($new.Count -ne 1 -or $receipt.Count -ne 1 -or $fenced.Count -ne 1){throw "KEYBOARD_STOP_RECEIPT_OR_FENCE_MISSING"}
  No-Lab "keyboard termination"
  $original.Dispose()
  return $after
}
$env:VESTRA_LANG="en"
Install $Setup
Open "assistant";Stop-Vestra
Oracle "seed"
try{
  Open "assistant";Profile "Vestra"
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Oracle "opt-in"
  $before=Read-Audit "advanced-before"
  $all=Dump-Controls "advanced-collapsed"
  if(@($all|Where-Object{$_.Current.AutomationId -in @("bot-fixture-launch","bot-local-fixture-patch")}).Count -ne 0){throw "idle synthetic controls not collapsed"}
  foreach($key in @("bot-control-disable","bot-control-stop","bot-cancel","bot-create")){if(@($all|Where-Object{$_.Current.AutomationId -eq $key}).Count -ne 1){throw "required existing control missing $key"}}
  Shot "control-advanced-collapsed"
  Short-ProfileShot "collapsed"
  Press-ControlGate "Advanced / Lanjutan" "bot-profile-advanced"
  $all=Dump-Controls "advanced-expanded"
  if(@($all|Where-Object{$_.Current.AutomationId -eq "bot-fixture-launch"}).Count -ne 1){throw "expanded fixture launch missing"}
  $after=Read-Audit "advanced-after"
  if((ConvertTo-Json -InputObject $before.audit -Depth 5 -Compress) -ne (ConvertTo-Json -InputObject $after.audit -Depth 5 -Compress)){throw "expanding Advanced changed audit"}
  if((ConvertTo-Json -InputObject $before.permissions -Depth 5 -Compress) -ne (ConvertTo-Json -InputObject $after.permissions -Depth 5 -Compress)){throw "expanding Advanced changed permission"}
  No-Lab "Advanced expansion cannot start worker"
  Shot "control-advanced-expanded"
  Short-ProfileShot "expanded"
  Launch-Lab
  $child=[LabTest]::Pid((Lab))
  Stage "Type fixed sample" "bot-fixture-type" "type"
  FixtureText 102 ""
  Notch-Pending $true
  Place
  Press-ControlGate "Explore / Jelajahi" "bot-marketplace-open"
  Shot "control-marketplace-before-stop"
  [W]::SetCursorPos($script:x+350,$script:y+200)|Out-Null
  Start-Sleep -Milliseconds 400
  $stable=Keyboard-Stop $child
  Notch-Pending $false
  Start-Sleep -Seconds 2
  No-Lab "keyboard pending no replay"
  $check=Read-Audit "keyboard-stop-no-replay"
  if((ConvertTo-Json -InputObject $check.audit -Depth 5 -Compress) -ne (ConvertTo-Json -InputObject $stable.audit -Depth 5 -Compress)){throw "keyboard pending audit changed without fresh action"}
  Stop-Vestra
  Open "assistant"
  No-Lab "keyboard restart no replay"
  Notch-Pending $false
  $check=Read-Audit "keyboard-stop-after-restart"
  if((ConvertTo-Json -InputObject $check.audit -Depth 5 -Compress) -ne (ConvertTo-Json -InputObject $stable.audit -Depth 5 -Compress)){throw "keyboard pending audit changed after restart"}
  "EXACT_471_MARKETPLACE_PHYSICAL_STOP_PASS mode=$StopMode"
}finally{Stop-Vestra}
