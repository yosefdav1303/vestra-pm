param([string]$Setup)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
  [StructLayout(LayoutKind.Sequential)] public struct P { public int x, y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out R r);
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
  public static uint MainPid(){uint p; GetWindowThreadProcessId(Main(),out p);return p;}
  [DllImport("user32.dll")] public static extern void keybd_event(byte bVk,byte bScan,uint flags,UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr w, uint flags);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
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
  $p = Start-Process $script:app -ArgumentList $page -PassThru; Start-Sleep -Seconds 9
  if ($p.HasExited) { throw "Vestra closed by itself" }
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

function Check-Db([string]$phase) {
  python check/local-fixture-installed.py $db $phase
  if($LASTEXITCODE -ne 0){throw "control db oracle failed at $phase"}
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
function Press-ControlGate([string]$name,[string]$key) {
  for($i=1;$i -le 20;$i++){
    $all=Dump-Controls "control-$key-$i"
    $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
    if($buttons.Count -gt 0){
      $r=$buttons[0].Current.BoundingRectangle
      # UIA includes clipped children of the scroll panel. A centre inside the
      # main window is not necessarily inside the actual profile body.
      $panes=@($all|Where-Object{$_.Current.AutomationId -eq "bot-profile-body" -and -not $_.Current.IsOffscreen})
      if($panes.Count -ne 1){throw "exact scrollable bot profile body unavailable"}
      $body=$panes[0].Current.BoundingRectangle
      if($r.Y -ge $body.Y+2 -and $r.Y+$r.Height -le $body.Y+$body.Height-2 -and $r.X -ge $body.X -and $r.X+$r.Width -le $body.X+$body.Width){
        Shot "control-before-$key";Click-Rect $r;return
      }
    }
    [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  throw "actual control missing $key"
}

function Fixture-Button([string]$name,[string]$key){
  Place
  [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
  [W]::mouse_event(0x800,0,0,[uint32]1600,[UIntPtr]::Zero);Start-Sleep -Milliseconds 600
  Press-ControlGate $name $key
}
function Fixture-Review([string]$label){
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  for($i=1;$i -le 25;$i++){
    [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
    Start-Sleep -Milliseconds 600
    $notch=[W]::Notch()
    if($notch -eq [IntPtr]::Zero){continue}
    $uia=[System.Windows.Automation.AutomationElement]::FromHandle($notch)
    $all=$uia.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    $all|ForEach-Object{"$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}|Set-Content ("fixture-controls-"+$label+".txt")
    $texts=@($all|Where-Object{$_.Current.AutomationId -eq "local-fixture-exact-preview" -or ($_.Current.Name -match "CWD:" -and $_.Current.Name -match "SHA256:")})
    $accept=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq "notch-local-fixture-accept" -or $_.Current.Name -eq "Accept exact local fixture action")})
    $reject=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq "notch-local-fixture-reject" -or $_.Current.Name -eq "Reject local fixture action")})
    if($texts.Count -gt 0 -and $accept.Count -eq 1 -and $reject.Count -eq 1){
      $words=($texts|Sort-Object {$_.Current.Name.Length} -Descending|Select-Object -First 1).Current.Name
      $file="fixture-preview-$label.txt";$words|Set-Content -Encoding utf8 $file
      $rect=New-Object W+R;[W]::GetWindowRect($notch,[ref]$rect)|Out-Null
      $b=[System.Drawing.Bitmap]::new([int]($rect.r-$rect.l),[int]($rect.b-$rect.t))
      $g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen($rect.l,$rect.t,0,0,$b.Size)
      $b.Save((Join-Path $PWD "fixture-notch-$label.jpg"),[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
      return [pscustomobject]@{File=$file;Accept=$accept[0].Current.BoundingRectangle;Reject=$reject[0].Current.BoundingRectangle}
    }
  }
  [W]::All();throw "exact Notch preview/Accept/Reject not visible: $label"
}
function Fixture-Click($review,[bool]$yes){
  $r=if($yes){$review.Accept}else{$review.Reject}
  if($r.Width -lt 8 -or $r.Height -lt 8){throw "invalid physical review rectangle"}
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null;Start-Sleep -Milliseconds 180
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 55;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
function Check-Fixture([string]$phase,$review){
  if($null -eq $review){python check/local-fixture-installed.py $db $phase}
  else{python check/local-fixture-installed.py $db $phase $review.File}
  if($LASTEXITCODE -ne 0){throw "fixture oracle failed at $phase"}
}
function Wait-State([string]$want){
  $deadline=(Get-Date).AddSeconds(18)
  do{
    $state=(python check/local-fixture-installed.py $db state).Trim()
    if($LASTEXITCODE -ne 0){throw "audit read failed"}
    if($state -eq $want){return}
    if($state -notin @("waiting","claimed")){throw "unexpected fixture state '$state', wanted '$want'"}
    Start-Sleep -Milliseconds 200
  }while((Get-Date) -lt $deadline)
  throw "fixture state timeout '$state', wanted '$want'"
}
function Worker-Processes {
  @(Get-CimInstance Win32_Process -Filter "Name='Vestra.exe'"|Where-Object{$_.CommandLine -like "*--vestra-local-fixture-worker*"})
}
function Assert-NoWorker {
  if(@(Worker-Processes).Count -ne 0){throw "fixture worker survived"}
}
function Wait-Worker {
  for($i=0;$i -lt 13;$i++){
    $p=@(Worker-Processes);if($p.Count -eq 1){return $p[0]}
    Start-Sleep -Milliseconds 100
  }
  throw "accepted timeout worker not observed"
}
function Start-Review([string]$kind,[string]$label){
  $title=if($kind -eq "check"){"Review fixture check"}elseif($kind -eq "timeout"){"Review fixture timeout"}else{"Review fixture patch"}
  Fixture-Button $title ("bot-local-fixture-"+$kind)|Out-Host
  $pending=$false
  for($i=0;$i -lt 6;$i++){
    $state=(python check/local-fixture-installed.py $db state-kind).Trim()
    if($LASTEXITCODE -ne 0){throw "fixture pending gate read failed"}
    if($state -eq ("fixture_"+$kind+":waiting")){$pending=$true;break}
    Start-Sleep -Milliseconds 350
  }
  if(-not $pending){throw "physical profile click did not create the expected pending fixture ($state)"}
  $review=Fixture-Review $label
  Check-Fixture ("pending-"+$kind) $review|Out-Host
  Assert-NoWorker
  return $review
}
# Reopened native app may have a visible window without foreground focus.
# Log actual HWND/foreground/hit before pointer actions; do not invoke UIA.
function ActualTarget([string]$key){
  $all=Dump-Controls ("reopen-target-"+$key)
  $items=@($all|Where-Object{$_.Current.AutomationId -eq $key -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8})
  if($items.Count -ne 1){return $null}
  $r=$items[0].Current.BoundingRectangle
  if($r.X -lt $script:x -or $r.Y -lt $script:y -or $r.X+$r.Width -gt $script:x+1000 -or $r.Y+$r.Height -gt $script:y+680){throw "target clipped: $key $r"}
  return $r
}
function Foreground-Hit($rect,[string]$label){
  $p=New-Object W+P;$p.x=[int]($rect.X+$rect.Width/2);$p.y=[int]($rect.Y+$rect.Height/2)
  $main=[W]::Main();$hit=[W]::WindowFromPoint($p);$root=[W]::GetAncestor($hit,2);$fg=[W]::GetForegroundWindow()
  "PHYSICAL_NAV label=$label point=$($p.x),$($p.y) main=$main hit=$hit root=$root foreground=$fg"
  if($root -ne $main){Shot "fixture-reopen-obscured-$label";throw "target not actual visible Vestra window: $label"}
  if($fg -ne $main){throw "Vestra did not receive foreground focus: $label"}
}
function Open-FixtureProfile {
  Place
  Shot "fixture-reopen-before"
  # At restart the real expanded Notch Today panel was observed atop the
  # app (including transparent hit area). Leave it normally: move pointer
  # well outside its bounds, wait until target is actually unobscured.
  # Do not disable Morning Brief, alter its state, or click the overlay.
  $focus=[System.Windows.Rect]::new([double]($script:x+940),[double]($script:y+580),2.0,2.0)
  $point=New-Object W+P;$point.x=[int]($focus.X+1);$point.y=[int]($focus.Y+1)
  $main=[W]::Main()
  [W]::SetCursorPos($point.x,$point.y)|Out-Null
  $clear=$false
  for($i=1;$i -le 24;$i++){
    Start-Sleep -Milliseconds 500
    $hit=[W]::WindowFromPoint($point);$root=[W]::GetAncestor($hit,2)
    $row=ActualTarget "bot-0"
    if($null -eq $row){throw "exact sidebar row absent during collapse"}
    $pRow=New-Object W+P;$pRow.x=[int]($row.X+$row.Width/2);$pRow.y=[int]($row.Y+$row.Height/2)
    $rowHit=[W]::WindowFromPoint($pRow);$rowRoot=[W]::GetAncestor($rowHit,2)
    "NOTCH_NORMAL_COLLAPSE attempt=$i main=$main focusRoot=$root rowRoot=$rowRoot foreground=$([W]::GetForegroundWindow())"
    if($root -eq $main -and $rowRoot -eq $main){$clear=$true;break}
  }
  Shot "fixture-reopen-after-pointer-leave"
  if(-not $clear){throw "Notch did not naturally collapse/unobscure actual target after pointer leave"}
  # Actual safe blank click, now the verified main window receives input.
  "PHYSICAL_FOCUS before=$([W]::GetForegroundWindow()) main=$main hit=$hit root=$root"
  Click-Rect $focus
  "PHYSICAL_FOCUS after=$([W]::GetForegroundWindow()) main=$main"
  if([W]::GetForegroundWindow() -ne $main){Shot "fixture-reopen-no-focus";throw "physical focus click did not foreground actual Vestra"}
  # The row context menu is the same real user path that worked initially.
  # Check actual hit and menu before clicking; if not shown, independently
  # inspect state and try the real About button once, not a handler.
  $row=ActualTarget "bot-0";if($null -eq $row){throw "exact sidebar row missing"}
  Foreground-Hit $row "bot-0"
  [W]::SetCursorPos([int]($row.X+$row.Width/2),[int]($row.Y+$row.Height/2))|Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(8,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[W]::mouse_event(16,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 800
  Shot "fixture-reopen-context"
  $edit=ActualTarget "bot-row-edit"
  if($null -ne $edit){
    Foreground-Hit $edit "bot-row-edit";Click-Rect $edit
  }else{
    $about=ActualTarget "bot-panel-toggle";if($null -eq $about){throw "actual About button absent"}
    Foreground-Hit $about "bot-panel-toggle";Click-Rect $about
    Start-Sleep -Milliseconds 700
    Shot "fixture-reopen-about"
    $settings=ActualTarget "panel-settings";if($null -eq $settings){throw "actual About settings absent after verified pointer interaction"}
    Foreground-Hit $settings "panel-settings";Click-Rect $settings
  }
  Start-Sleep -Milliseconds 700
  Shot "fixture-reopen-profile"
  $profile=ActualTarget "bot-profile-body"
  if($null -eq $profile){throw "actual profile body absent after physical navigation"}
}
$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app -ArgumentList assistant; Start-Sleep -Seconds 10; Stop-Vestra
Check-Fixture "seed" $null
try {
  Open "assistant"; Check-Fixture "default" $null
  Profile "Vestra";Press-ControlGate "Enable local fixture" "bot-local-fixture-enable"
  Check-Fixture "enabled" $null

  # Independent process-start trace proves no Vestra worker launched from a
  # waiting or rejected check card (no other app launch between these points).
  $trace="fixture-reject-starts"
  Register-CimIndicationEvent -Query "SELECT * FROM Win32_ProcessStartTrace WHERE ProcessName='Vestra.exe'" -SourceIdentifier $trace|Out-Null
  try{
    $r=Start-Review "check" "reject-check"
    Fixture-Click $r $false;Wait-State "rejected";Start-Sleep -Seconds 2
    Check-Fixture "reject-check" $r;Assert-NoWorker
    if(@(Get-Event -SourceIdentifier $trace -ErrorAction SilentlyContinue).Count -ne 0){throw "a Vestra process started during rejected fixture check"}
    "REJECT_PROCESS_STARTS=0"
  }finally{Unregister-Event -SourceIdentifier $trace -ErrorAction SilentlyContinue;Get-Event -SourceIdentifier $trace -ErrorAction SilentlyContinue|Remove-Event -ErrorAction SilentlyContinue}

  $r=Start-Review "patch" "reject-patch";Fixture-Click $r $false;Wait-State "rejected";Check-Fixture "reject-patch" $r
  $r=Start-Review "patch" "accept-patch";Fixture-Click $r $true;Wait-State "completed";Check-Fixture "completed-patch" $r

  $r=Start-Review "patch" "stale-patch";Check-Fixture "tamper-source" $r;Fixture-Click $r $true;Wait-State "stale";Check-Fixture "stale-patch" $r
  $r=Start-Review "patch" "occupied-patch";Check-Fixture "occupy-target" $r;Fixture-Click $r $true;Wait-State "stale";Check-Fixture "occupied-patch" $r
  $r=Start-Review "patch" "hardlink-patch";Check-Fixture "hardlink-source" $r;Fixture-Click $r $true;Wait-State "stale";Check-Fixture "hardlink-patch" $r
  $symlink=(python check/local-fixture-installed.py $db symlink-capability).Trim()
  if($LASTEXITCODE -ne 0){throw "symlink capability probe failed"}
  "SYNTHETIC_WINDOWS_SYMLINK=$symlink"
  if($symlink -eq "supported"){
    $r=Start-Review "patch" "symlink-patch";Check-Fixture "symlink-source" $r;Fixture-Click $r $true;Wait-State "stale";Check-Fixture "symlink-patch" $r
  }

  $r=Start-Review "check" "accept-check";Fixture-Click $r $true;Wait-State "completed";Check-Fixture "check-success" $r;Assert-NoWorker

  $r=Start-Review "timeout" "timeout";$timer=[Diagnostics.Stopwatch]::StartNew()
  Fixture-Click $r $true;$worker=Wait-Worker;"ACTUAL_TIMEOUT_WORKER_PID=$($worker.ProcessId)"
  Wait-State "timeout";$timer.Stop()
  if($timer.Elapsed.TotalSeconds -lt 2 -or $timer.Elapsed.TotalSeconds -gt 9){throw "unexpected actual timeout duration $($timer.Elapsed.TotalSeconds)"}
  "TIMEOUT_ELAPSED_SECONDS=$($timer.Elapsed.TotalSeconds)"
  Check-Fixture "hard-timeout" $r;Assert-NoWorker

  $r=Start-Review "timeout" "stopped-running";Fixture-Click $r $true;$worker=Wait-Worker
  # Prefer the real visible Notch Stop while the worker is active. If the
  # animated shell collapsed, use the physical global emergency chord.
  $notch=[W]::Notch();$stop=@()
  if($notch -ne [IntPtr]::Zero){
    $u=[System.Windows.Automation.AutomationElement]::FromHandle($notch)
    $all=$u.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
    $stop=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq "notch-control-stop" -or $_.Current.Name -eq "Emergency stop computer control")})
  }
  if($stop.Count -eq 1){
    $rect=$stop[0].Current.BoundingRectangle
    [W]::SetCursorPos([int]($rect.X+$rect.Width/2),[int]($rect.Y+$rect.Height/2))|Out-Null;Start-Sleep -Milliseconds 100
    [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 50;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
    "PHYSICAL_NOTCH_STOP_CLICK"
  }else{
    [W]::keybd_event(0x11,0,0,[UIntPtr]::Zero);[W]::keybd_event(0x12,0,0,[UIntPtr]::Zero)
    [W]::keybd_event(0x1b,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 65
    [W]::keybd_event(0x1b,0,2,[UIntPtr]::Zero);[W]::keybd_event(0x12,0,2,[UIntPtr]::Zero);[W]::keybd_event(0x11,0,2,[UIntPtr]::Zero)
    "PHYSICAL_GLOBAL_STOP_CHORD"
  }
  Wait-State "stopped";Check-Fixture "stopped-running" $r;Assert-NoWorker

  $r=Start-Review "patch" "restart-pending";Stop-Vestra;Open "assistant";Check-Fixture "interrupted-patch" $r;Assert-NoWorker
  Open-FixtureProfile;Place
  $r=Start-Review "timeout" "restart-running";Fixture-Click $r $true;$worker=Wait-Worker
  $parentId=[uint32]$worker.ParentProcessId
  $parent=Get-CimInstance Win32_Process -Filter "ProcessId=$parentId"
  if($null -eq $parent -or $parent.Name -ne "Vestra.exe" -or $parent.CommandLine -like "*--vestra-local-fixture-worker*"){throw "incorrect fixture worker parent"}
  Stop-Process -Id $parentId -Force;Start-Sleep -Seconds 2
  # Do not kill the worker in this phase; Job close must terminate it.
  Assert-NoWorker;Stop-Vestra;Open "assistant";Check-Fixture "interrupted-command" $r;Assert-NoWorker

  Open-FixtureProfile;Fixture-Button "Disable local fixture" "bot-local-fixture-disable";Check-Fixture "finish" $null
  Shot "fixture-finish"
  "EXACT_373_SYNTHETIC_FIXTURE_UAT_PASS"
}finally{Stop-Vestra}

