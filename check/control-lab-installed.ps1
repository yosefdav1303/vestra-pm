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
$env:VESTRA_LANG="en"
Install $Setup
# Initialize only the disposable runner's synthetic workspace.
Open "assistant";Stop-Vestra
Oracle "seed"
try {
  Open "assistant";Profile "Vestra"
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Oracle "opt-in"
  Stage "Open synthetic lab review" "bot-fixture-launch" "open_app"
  No-Lab "before physical Reject"
  Fast-Notch "Reject computer control review" "notch-control-reject"
  Wait-Audit "reject-launch" "open_app" "rejected"
  No-Lab "after reject"
  Launch-Lab
  Stage "Click fixture counter" "bot-fixture-click" "click"
  FixtureText 104 "Fixture count: 0"
  Accept "click"
  FixtureText 104 "Fixture count: 1"
  Stage "Type fixed sample" "bot-fixture-type" "type"
  FixtureText 102 ""
  Accept "type"
  FixtureText 102 "QA synthetic text"
  Stage "Capture fixture window locally" "bot-fixture-capture" "screenshot"
  $lab=Lab;$child=[LabTest]::Pid($lab)
  if([LabTest]::Preview($child) -ne [IntPtr]::Zero){throw "snapshot existed before physical Accept"}
  Accept "screenshot"
  $preview=[LabTest]::Preview($child)
  if($preview -eq [IntPtr]::Zero){throw "local nonblank fixture snapshot preview absent"}
  [W]::SetForegroundWindow($preview)|Out-Null;Start-Sleep -Milliseconds 400
  LabShot "lab-captured-local-preview" $preview
  # Late-stop oracle: observe the actual second native click effect, then
  # physically Stop. A completed/uncertain receipt is valid, never stopped.
  Stage "Click fixture counter" "bot-fixture-click" "click"
  FixtureText 104 "Fixture count: 1"
  Fast-Notch "Accept exact computer control review" "notch-control-accept"
  $lab=Wait-Active
  $deadline=(Get-Date).AddSeconds(3)
  do{
    if([LabTest]::LabText($lab,104) -eq "Fixture count: 2"){break}
    Start-Sleep -Milliseconds 15
  }while((Get-Date)-lt $deadline)
  FixtureText 104 "Fixture count: 2"
  "late Stop: actual native count increment observed before physical Stop"
  try{Fast-Notch "Emergency stop computer control" "notch-control-stop" $false}catch{Fast-Notch "Emergency stop computer control" "notch-control-stop" $true}
  Wait-Gone $child 1000 $script:lastPhysicalClick
  Wait-Audit "late-stop-after-observed-effect" "click" "completed_or_uncertain"
  Launch-Lab
  $child=[LabTest]::Pid((Lab))
  # Takeover before the actual deferred native click.
  Stage "Click fixture counter" "bot-fixture-click" "click"
  Fast-Notch "Accept exact computer control review" "notch-control-accept"
  $lab=Wait-Active
  [W]::SetForegroundWindow($lab)|Out-Null
  LabShot "lab-active-takeover" $lab
  $p=New-Object LabTest+P;$p.x=460;$p.y=225
  if(-not [LabTest]::ClientToScreen($lab,[ref]$p)){throw "fixture client geometry unavailable"}
  [W]::SetCursorPos($p.x,$p.y)|Out-Null
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 30;[W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Wait-Audit "takeover-stopped" "click" "stopped"
  FixtureText 104 "Fixture count: 0"
  FixtureText 103 "TAKEN OVER - automation stopped"
  Place
  Press-ControlGate "Emergency stop" "bot-control-stop"
  Wait-Gone $child 1000
  Launch-Lab
  $lab=Lab;$child=[LabTest]::Pid($lab)
  Stage "Click fixture counter" "bot-fixture-click" "click"
  Fast-Notch "Accept exact computer control review" "notch-control-accept"
  $lab=Wait-Active
  Fast-Notch "Emergency stop computer control" "notch-fixture-active-stop" $false
  Wait-Gone $child 1000 $script:lastPhysicalClick
  Wait-Audit "active-stop" "click" "stopped"
  # Revocation invalidates an outstanding exact card and closes its worker.
  Launch-Lab
  $child=[LabTest]::Pid((Lab))
  Stage "Type fixed sample" "bot-fixture-type" "type"
  FixtureText 102 ""
  Place
  Press-ControlGate "Disable computer control" "bot-control-disable"
  Wait-Gone $child 1000
  Wait-Audit "revoked" "type" "disabled"
  Place
  Press-ControlGate "Enable control safety beta" "bot-control-enable"
  Stage "Open synthetic lab review" "bot-fixture-launch" "open_app"
  Select-Bot 42 "Synthetic control bot"
  Wait-Audit "switched-bot-stopped" "open_app" "stopped"
  No-Lab "after bot switch"
  Select-Bot 0 "Vestra"
  Profile "Vestra"
  Stage "Open synthetic lab review" "bot-fixture-launch" "open_app"
  No-Lab "before parent crash"
  Stop-Process -Id $script:parentPid -Force
  Start-Sleep -Seconds 2
  Open "assistant"
  Wait-Audit "restart-pending-interrupted" "open_app" "interrupted"
  No-Lab "after restart"
  Profile "Vestra"
  Launch-Lab
  $child=[LabTest]::Pid((Lab))
  $sw=[System.Diagnostics.Stopwatch]::StartNew()
  Stop-Process -Id $script:parentPid -Force
  Wait-Gone $child 1000 $sw
  Start-Sleep -Seconds 1
  Open "assistant";No-Lab "after parent crash and restart"
  Oracle "finish"
  "PASS installed exact synthetic Windows launch, click, type, local nonblank preview, visible takeover, physical Stop, revoke and restart; no generic desktop or model action."
} finally { Stop-Vestra }
