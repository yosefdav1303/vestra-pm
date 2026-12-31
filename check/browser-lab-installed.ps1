param([string]$Setup)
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
function Press-ControlGate([string]$name,[string]$key) {
  [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
  [W]::mouse_event(0x800,0,0,[uint32]3600,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 250
  for($i=1;$i -le 20;$i++){
    $all=Dump-Controls "control-$key-$i"
    $buttons=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and ($_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button"))})
    if($buttons.Count -gt 0){
      $r=$buttons[0].Current.BoundingRectangle
      if($r.Y -ge $script:y -and $r.Y+$r.Height -le $script:y+680){Shot "control-before-$key";Click-Rect $r;return}
    }
    [W]::SetCursorPos($script:x+850,$script:y+525)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 500
  }
  throw "actual control missing $key"
}
function Oracle([string]$phase,[string]$action="",[string]$state="") {
  python check/browser-lab-oracle.py $script:db $phase $action $state
  if($LASTEXITCODE -ne 0){throw "SQLite oracle failed: $phase"}
}
function Wait-Audit([string]$phase,[string]$action,[string]$state,[int]$limit=10){
  $deadline=(Get-Date).AddSeconds($limit)
  do{
    $result=python check/browser-lab-oracle.py $script:db "wait" $action $state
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
  $deadline=(Get-Date).AddMilliseconds($(if($open){8000}else{800}))
  $nextCapture=(Get-Date)
  $openedAgain=$false
  do{
    $w=[W]::Notch()
    if($w -ne [IntPtr]::Zero){
      $all=[System.Windows.Automation.AutomationElement]::FromHandle($w).FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
      if($open -and (Get-Date)-ge $nextCapture){
        $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName) $($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle) offscreen=$($_.Current.IsOffscreen)" } | Set-Content ("skill-controls-notch-"+$key+".txt")
        $bmp=New-Object System.Drawing.Bitmap 900,420
        $g=[System.Drawing.Graphics]::FromImage($bmp)
        try{$g.CopyFromScreen([int]($screen.X+$screen.Width/2)-450,$screen.Y,0,0,$bmp.Size);$bmp.Save("$PWD\\control-notch-$key.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg)}finally{$g.Dispose();$bmp.Dispose()}
        $nextCapture=(Get-Date).AddSeconds(2)
      }
      $matches=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8 -and $_.Current.AutomationId -eq $key})
      if($matches.Count -eq 0){$matches=@($all|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.BoundingRectangle.Width -gt 8})}
      if($open -and $matches.Count -eq 0 -and @($all|Where-Object{$_.Current.AutomationId -eq "notch-alert-words" -and $_.Current.Name.StartsWith("Morning Brief")}).Count -eq 1){
        $close=@($all|Where-Object{$_.Current.AutomationId -eq "notch-alert-close" -and $_.Current.Name -eq "Close" -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8})
        if($close.Count -eq 1){
          $r=$close[0].Current.BoundingRectangle
          [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
          Start-Sleep -Milliseconds 120
          [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 35;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
          "Dismissed exact ordinary Morning Brief alert using visible physical Close" | Write-Host
          Start-Sleep -Milliseconds 500
          [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+500))|Out-Null;Start-Sleep -Milliseconds 500
          [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null;Start-Sleep -Milliseconds 850
          continue
        }
      }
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
    if($open -and -not $openedAgain -and ((Get-Date).AddMilliseconds(4000) -gt $deadline)){
      # Retry ordinary hover once, never invoke an invisible accessibility control.
      [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+500))|Out-Null
      Start-Sleep -Milliseconds 500
      [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
      Start-Sleep -Milliseconds 850
      $openedAgain=$true
    }
    Start-Sleep -Milliseconds 25
  }while((Get-Date)-lt $deadline)
  [W]::All() | Write-Host
  $bmp=New-Object System.Drawing.Bitmap 900,420
  $g=[System.Drawing.Graphics]::FromImage($bmp)
  try{$g.CopyFromScreen([int]($screen.X+$screen.Width/2)-450,$screen.Y,0,0,$bmp.Size);$bmp.Save("$PWD\\control-notch-failed-$key.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg)}finally{$g.Dispose();$bmp.Dispose()}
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
function Browser-Processes([string]$profile="") {
  @(Get-CimInstance Win32_Process -Filter "Name='msedge.exe' OR Name='chrome.exe'" | Where-Object {
    $_.CommandLine -and $_.CommandLine.Contains("vestra-browser-lab-") -and ($profile -eq "" -or $_.CommandLine.Contains($profile))
  })
}
function Browser {
  $p=@(Browser-Processes | Where-Object {$_.CommandLine -match '--app=http://127\.0\.0\.1:' -and $_.CommandLine -notmatch '--type='})
  if($p.Count -ne 1){throw "exact dedicated browser root not found"}
  $cmd=$p[0].CommandLine
  if($cmd -notmatch '--user-data-dir=([^"]+)'){throw "dedicated profile argument missing"}
  $profile=$Matches[1]
  if(-not (Split-Path $profile -Leaf).StartsWith("vestra-browser-lab-") -or -not (Split-Path (Split-Path $profile -Parent) -Leaf).Equals("vestra-owned-synthetic-browser-labs-v1")){throw "not app-owned dedicated profile"}
  if($cmd -notmatch '--app=(http://127\.0\.0\.1:(\d+)/lab/([a-f0-9]{64})/one)'){throw "fixed fixture URL not found"}
  $url=$Matches[1];$port=[int]$Matches[2];$nonce=$Matches[3]
  if($cmd -notmatch ('--proxy-server=http://127\.0\.0\.1:'+$port+'(?:["\s]|$)')){throw "exact local proxy missing"}
  $pid2=[int]$p[0].ProcessId
  if(-not [LabTest]::StandardProcess($pid2)){throw "browser process is not verified standard token"}
  $w=[LabTest]::BrowserWindow($pid2)
  if($w -eq [IntPtr]::Zero){throw "actual visible dedicated Chromium window absent"}
  "verified dedicated browser process PID=$pid2; isolated profile and exact loopback proxy" | Write-Host
  return @{Pid=$pid2;Profile=$profile;Port=$port;Nonce=$nonce;Window=$w;Tree=@{}}
}
function No-Browser([string]$name) {
  if(@(Browser-Processes).Count -ne 0){throw "unexpected dedicated browser at $name"}
}
function Browser-Gone($b,[bool]$profileToo=$true){
  $sw=[System.Diagnostics.Stopwatch]::StartNew()
  do{if(@(Browser-Processes $b.Profile).Count -eq 0){break};Start-Sleep -Milliseconds 20}while($sw.ElapsedMilliseconds -lt 3000)
  if(@(Browser-Processes $b.Profile).Count -ne 0){throw "owned browser process tree survived"}
  foreach($known in $b.Tree.Keys){$p=Get-CimInstance Win32_Process -Filter "ProcessId=$known" -ErrorAction SilentlyContinue;if($p -and [string]$p.CreationDate -eq $b.Tree[$known]){throw "observed exact browser descendant survived"}}
  "verified dedicated browser tree gone in $($sw.ElapsedMilliseconds) ms"
  if($profileToo){
    $end=(Get-Date).AddSeconds(5)
    while((Test-Path $b.Profile) -and (Get-Date)-lt $end){Start-Sleep -Milliseconds 100}
    if(Test-Path $b.Profile){throw "dedicated synthetic profile not removed"}
    "verified exact isolated profile removed"
  }
}
function Network-Oracle($b,[string]$phase){
  if(-not (Get-Command Get-NetTCPConnection -ErrorAction SilentlyContinue)){throw "TCP process oracle unavailable"}
  $all=Get-CimInstance Win32_Process | Select-Object ProcessId,ParentProcessId,CreationDate
  $ids=[System.Collections.Generic.HashSet[uint32]]::new()
  [void]$ids.Add([uint32]$b.Pid)
  foreach($inProfile in Browser-Processes $b.Profile){[void]$ids.Add([uint32]$inProfile.ProcessId)}
  do{$changed=$false;foreach($p in $all){if($ids.Contains([uint32]$p.ParentProcessId)-and $ids.Add([uint32]$p.ProcessId)){$changed=$true}}}while($changed)
  foreach($p in $all){if($ids.Contains([uint32]$p.ProcessId)){$b.Tree[[string]$p.ProcessId]=[string]$p.CreationDate}}
  $idArray=@();foreach($id in $ids){$idArray+=[uint32]$id}
  $tcp=@(Get-NetTCPConnection -OwningProcess $idArray -ErrorAction SilentlyContinue | Where-Object{$_.RemotePort -gt 0 -and $_.State -in @("Established","SynSent","SynReceived","FinWait1","FinWait2","CloseWait","TimeWait")})
  $external=@($tcp|Where-Object{$_.RemoteAddress -notmatch '^(127\.|::1$|::ffff:127\.)'})
  if($external.Count -gt 0){throw "nonloopback TCP observed in dedicated browser process tree; hold candidate"}
  "TCP snapshot ${phase}: dedicated tree only loopback (count=$($tcp.Count)); not an OS network sandbox" | Write-Host
}
function Guard-Status($b){
  $u="http://127.0.0.1:$($b.Port)/lab/$($b.Nonce)/status"
  return Invoke-RestMethod -Uri $u -TimeoutSec 3
}
function Page-Targets($b){
  $debug=Get-Content (Join-Path $b.Profile "DevToolsActivePort")
  $port=[int]$debug[0]
  if($port -le 0 -or $port -gt 65535){throw "invalid owned debugger port"}
  return @(Invoke-RestMethod -Uri "http://127.0.0.1:$port/json/list" -TimeoutSec 3 | Where-Object {$_.type -eq "page"})
}
function Snapshot($b,[string]$page,[int]$count,[bool]$filled){
  $expected="http://127.0.0.1:$($b.Port)/lab/$($b.Nonce)/$page"
  $target=@(Page-Targets $b|Where-Object{$_.url -eq $expected})
  if($target.Count -ne 1){throw "exact actual browser target page missing"}
  $uri=[Uri]$target[0].webSocketDebuggerUrl
  if($uri.Scheme -ne "ws" -or $uri.Host -ne "127.0.0.1" -or $uri.AbsolutePath -notmatch '^/devtools/page/[A-Za-z0-9-]+$'){throw "not owned loopback page debugger"}
  $ws=[System.Net.WebSockets.ClientWebSocket]::new();$cts=[System.Threading.CancellationTokenSource]::new(5000)
  try{
    $ws.ConnectAsync($uri,$cts.Token).GetAwaiter().GetResult()
    # Fixed read-only synthetic DOM oracle; never read arbitrary form values.
    $expr="(()=>({page:document.documentElement.dataset.vestraPage,label:document.getElementById('lab-label')?.textContent==='Vestra synthetic browser fixture',count:Number(document.getElementById('counter-value')?.textContent),filled:document.getElementById('sample')?.value==='QA synthetic browser text',empty:document.getElementById('sample')?.value===''}))()"
    $bytes=[Text.Encoding]::UTF8.GetBytes((@{id=1;method="Runtime.evaluate";params=@{expression=$expr;returnByValue=$true}}|ConvertTo-Json -Compress -Depth 5))
    $ws.SendAsync([ArraySegment[byte]]::new($bytes),[System.Net.WebSockets.WebSocketMessageType]::Text,$true,$cts.Token).GetAwaiter().GetResult()
    do{
      $buffer=New-Object byte[] 65536
      $got=$ws.ReceiveAsync([ArraySegment[byte]]::new($buffer),$cts.Token).GetAwaiter().GetResult()
      if(-not $got.EndOfMessage){throw "unexpected oversized fixture oracle"}
      $r=[Text.Encoding]::UTF8.GetString($buffer,0,$got.Count)|ConvertFrom-Json
    }while($r.id -ne 1)
    $v=$r.result.result.value
    if($null -eq $v -or $v.page -ne $page -or -not $v.label -or $v.count -ne $count -or [bool]$v.filled -ne $filled -or [bool]$v.empty -eq $filled){throw "actual fixture DOM oracle mismatch: $($v|ConvertTo-Json -Compress)"}
    "actual browser DOM verified page=$page count=$count fixedFill=$filled"
    Network-Oracle $b ("page-"+$page+"-count-"+$count)
  }finally{$cts.Dispose();$ws.Dispose()}
}
function BrowserShot($b,[string]$name){
  $w=[LabTest]::BrowserWindow($b.Pid)
  if($w -eq [IntPtr]::Zero){throw "actual browser window missing"}
  [W]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Milliseconds 350
  LabShot $name $w
}
function Browser-Blocked($b) {
  $before=Guard-Status $b
  $w=[LabTest]::BrowserWindow($b.Pid)
  [W]::SetForegroundWindow($w)|Out-Null;Start-Sleep -Milliseconds 300
  $root=[System.Windows.Automation.AutomationElement]::FromHandle($w)
  $all=$root.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  $link=@($all|Where-Object{$_.Current.Name -eq "Blocked synthetic navigation test" -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Hyperlink" -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 8})
  if($link.Count -ne 1){throw "visible actual synthetic blocked anchor missing"}
  $r=$link[0].Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 35;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  $end=(Get-Date).AddSeconds(5)
  do{
    $after=Guard-Status $b
    if($after.denied -gt $before.denied){break}
    Start-Sleep -Milliseconds 100
  }while((Get-Date)-lt $end)
  if($after.denied -le $before.denied -or $after.sentinel_hits -ne 0){throw "actual denied-path/sentinel oracle failed"}
  $targets=@(Page-Targets $b|Where-Object{$_.url -match '^http://127\.0\.0\.1:(\d+)/forbidden$'})
  if($targets.Count -eq 1){if(([Uri]$targets[0].url).Port -eq $b.Port){throw "wrong denied sentinel port"}}else{if(@(Page-Targets $b|Where-Object{$_.url -eq "chrome-error://chromewebdata/"}).Count -ne 1){throw "actual browser did not leave fixture for controlled denied navigation"}}
  "actual forbidden synthetic anchor: deny counter advanced, sentinel hits zero" | Write-Host
  Network-Oracle $b "blocked-sentinel"
  @{before=$before;after=$after;blockedTarget=$true}|ConvertTo-Json -Depth 5|Set-Content browser-lab-guard-proof.json
  Place
}
function Browser-Stage([string]$name,[string]$key,[string]$action){Place;Press-ControlGate $name $key;Wait-Audit "stage-$action" $action "waiting"}
function Browser-Accept([string]$action){
  $watch=$null
  if($action -eq "browser_open"){
    # Synthetic observer only; no browser actions or external sites.
    $ready=Join-Path $PWD "browser-lab-watch-ready.flag"
    Remove-Item -LiteralPath $ready -ErrorAction SilentlyContinue
    $watch=Start-Job -ArgumentList $script:parentPid,$env:TEMP,$ready -ScriptBlock {
      param($owner,$temp,$ready)
      $root=Join-Path $temp "vestra-owned-synthetic-browser-labs-v1"
      $end=(Get-Date).AddSeconds(22)
      $baseSeen=$false;$profileSeen=$false;$processSeen=$false;$debuggerSeen=$false
      [IO.File]::WriteAllText($ready,"ready")
      while((Get-Date)-lt $end){
        try{
          $baseSeen=$baseSeen -or (Test-Path -LiteralPath $root)
          foreach($f in @(Get-ChildItem -LiteralPath $root -Directory -ErrorAction SilentlyContinue | Where-Object {$_.Name -match '^vestra-browser-lab-[a-zA-Z0-9]{6,40}$' -and -not ($_.Attributes -band [IO.FileAttributes]::ReparsePoint)})){
            $m=Join-Path $f.FullName ".vestra-synthetic-browser-lab-v1"
            if(-not (Test-Path -LiteralPath $m)){continue}
            $lines=@(Get-Content -LiteralPath $m -ErrorAction SilentlyContinue)
            if($lines.Count -ne 5 -or $lines[0] -ne "VES-313-SYNTHETIC-ONLY" -or $lines[1] -ne [string]$owner -or $lines[3] -notmatch '^[a-f0-9]{64}$'){continue}
            $profileSeen=$true
            $proc=@(Get-CimInstance Win32_Process -Filter "Name='msedge.exe' OR Name='chrome.exe'" -ErrorAction SilentlyContinue | Where-Object {$_.CommandLine -and $_.CommandLine.Contains($f.Name) -and $_.CommandLine -match '--app=http://127\.0\.0\.1:' -and $_.CommandLine -notmatch '--type='})
            if($proc.Count -ne 1){continue}
            $processSeen=$true
            if(Test-Path -LiteralPath (Join-Path $f.FullName "DevToolsActivePort")){$debuggerSeen=$true}
          }
        }catch{}
        Start-Sleep -Milliseconds 150
      }
      [pscustomobject]@{profileRootSeen=$baseSeen;ownedProfileSeen=$profileSeen;ownedBrowserProcessSeen=$processSeen;debuggerPortSeen=$debuggerSeen}
    }
    $wait=(Get-Date).AddSeconds(4)
    while(-not (Test-Path -LiteralPath $ready) -and (Get-Date)-lt $wait){Start-Sleep -Milliseconds 50}
    if(-not (Test-Path -LiteralPath $ready)){Remove-Job $watch -Force -ErrorAction SilentlyContinue;throw "synthetic observer did not start"}
  }
  try{Fast-Notch "Accept exact computer control review" "notch-control-accept";Wait-Audit "accept-$action" $action "completed" 15;Place}
  finally{
    if($null -ne $watch){
      $watch|Wait-Job -Timeout 24|Out-Null
      $result=@(Receive-Job $watch -ErrorAction SilentlyContinue)
      if($result.Count -eq 1){$result|ConvertTo-Json -Compress|Add-Content browser-lab-launch-watch.jsonl;("Launch diagnostic flags: "+($result|ConvertTo-Json -Compress))|Write-Host}
      Remove-Job $watch -Force -ErrorAction SilentlyContinue
    }
  }
}
function Launch-Browser {
  Browser-Stage "Open synthetic browser review" "bot-browser-lab-launch" "browser_open" | Write-Host
  No-Browser "before physical launch Accept"
  Browser-Accept "browser_open" | Write-Host
  $b=Browser;Snapshot $b "one" 0 $false | Write-Host
  return $b
}
$env:VESTRA_LANG="en"
Install $Setup
Open "assistant";Stop-Vestra
Oracle "seed"
try{
  Open "assistant";Profile "Vestra"
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Oracle "opt-in"
  Browser-Stage "Open synthetic browser review" "bot-browser-lab-launch" "browser_open"
  No-Browser "before Reject"
  Fast-Notch "Reject computer control review" "notch-control-reject"
  Wait-Audit "reject-launch" "browser_open" "rejected";No-Browser "after Reject"
  $b=Launch-Browser
  BrowserShot $b "browser-lab-open"
  Browser-Stage "Verify fixed fixture label" "bot-browser-lab-read" "browser_read"
  Snapshot $b "one" 0 $false
  Browser-Accept "browser_read";Snapshot $b "one" 0 $false
  Browser-Stage "Fill fixed browser sample" "bot-browser-lab-fill" "browser_fill"
  Snapshot $b "one" 0 $false
  Browser-Accept "browser_fill";Snapshot $b "one" 0 $true
  Browser-Stage "Click fixed browser counter" "bot-browser-lab-click" "browser_click"
  Snapshot $b "one" 0 $true
  Browser-Accept "browser_click";Snapshot $b "one" 1 $true
  BrowserShot $b "browser-lab-filled-clicked"
  Browser-Stage "Navigate fixed fixture page" "bot-browser-lab-navigate" "browser_navigate"
  Snapshot $b "one" 1 $true
  Browser-Accept "browser_navigate";Snapshot $b "two" 0 $false
  BrowserShot $b "browser-lab-page-two"
  Browser-Blocked $b
  Press-ControlGate "Verify fixed fixture label" "bot-browser-lab-read"
  Wait-Audit "stale-target-denied" "browser_read" "denied"
  Fast-Notch "Emergency stop computer control" "notch-control-stop"
  Browser-Gone $b
  $b=Launch-Browser
  Browser-Stage "Verify fixed fixture label" "bot-browser-lab-read" "browser_read"
  Snapshot $b "one" 0 $false
  Fast-Notch "Emergency stop computer control" "notch-control-stop"
  Browser-Gone $b
  Wait-Audit "early-stop-pending-read" "browser_read" "stopped"
  No-Browser "early Stop before Accept"
  $b=Launch-Browser
  Browser-Stage "Fill fixed browser sample" "bot-browser-lab-fill" "browser_fill"
  Snapshot $b "one" 0 $false
  Place;Press-ControlGate "Disable computer control" "bot-control-disable"
  Browser-Gone $b
  Wait-Audit "revoked-browser-fill" "browser_fill" "disabled"
  Place;Press-ControlGate "Enable control safety beta" "bot-control-enable"
  $b=Launch-Browser
  Browser-Stage "Navigate fixed fixture page" "bot-browser-lab-navigate" "browser_navigate"
  Select-Bot 42 "Synthetic control bot"
  Browser-Gone $b
  Wait-Audit "switched-browser" "browser_navigate" "stopped"
  Select-Bot 0 "Vestra";Profile "Vestra"
  Browser-Stage "Open synthetic browser review" "bot-browser-lab-launch" "browser_open"
  No-Browser "pending before parent crash"
  Stop-Process -Id $script:parentPid -Force;Start-Sleep -Seconds 2
  Open "assistant";Wait-Audit "restart-pending" "browser_open" "interrupted";No-Browser "restart no replay"
  Profile "Vestra";$b=Launch-Browser
  Stop-Process -Id $script:parentPid -Force
  Browser-Gone $b $false
  Start-Sleep -Seconds 1
  Open "assistant";Browser-Gone $b $true;No-Browser "restart profile cleanup no replay"
  Oracle "finish"
  "PASS installed exact dedicated synthetic Chromium: physical consent, real DOM and visible browser, deny/sentinel, Stop/revoke/switch/restart/profile cleanup; no external site or model."
}finally{Stop-Vestra;foreach($p in Browser-Processes){Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue}}
