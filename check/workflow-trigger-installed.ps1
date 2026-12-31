param([string]$NewSetup,[string]$Case,[string]$OldSetup="")
$ErrorActionPreference = "Stop"
if(-not $env:GITHUB_ACTIONS){throw "Synthetic isolated CI only"}
$env:GH_TOKEN=$null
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
    EnumWindows((w,d)=>{ R r; if(IsWindowVisible(w)&&Ours(w)&&GetWindowRect(w,out r)&&r.t<=45&&r.b-r.t>20&&r.b-r.t<520&&r.r-r.l>80){found=w;return false;}return true;},IntPtr.Zero);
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

$app=Join-Path $env:LOCALAPPDATA "Programs\Vestra Rune\Vestra.exe"
$root=Join-Path $env:RUNNER_TEMP ("vestra-wa-owner-450-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$root
$env:VESTRA_LANG="en"
$db=Join-Path $root ".vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue|Stop-Process -Force;Start-Sleep -Seconds 2 }
function Open-Home {
  $p=Start-Process $script:app -ArgumentList "home" -PassThru
  Start-Sleep -Seconds 9;if($p.HasExited){throw "Vestra home exited"};Place
}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes
function Nodes {
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle([W]::Main())
  $ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
}
function Find-Name([string]$name) {
  $nodes=Nodes
  foreach($node in $nodes) {
    try {
      $q=$node.Current
      if ($q.Name -eq $name -and $q.IsEnabled -and $q.IsKeyboardFocusable -and -not $q.IsOffscreen -and $q.BoundingRectangle.Width -gt 0) { return $node }
    } catch {}
  }
  return $null
}
function Click-El($el) {
  $rect=$el.Current.BoundingRectangle
  [W]::SetCursorPos([int]($rect.X+$rect.Width/2),[int]($rect.Y+$rect.Height/2)) | Out-Null
  Start-Sleep -Milliseconds 250
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero); Start-Sleep -Milliseconds 80; [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 900
}
function Click-Name([string]$name) {
  $found=$null
  foreach($n in 1..8) {
    $found=Find-Name $name
    if($found){break}
    Start-Sleep -Milliseconds 500
  }
  if(-not $found) {
    Nodes | ForEach-Object { try { "$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.ControlType.ProgrammaticName) $($_.Current.BoundingRectangle)" } catch {} } | Tee-Object -FilePath "event-uia.txt"
    throw "missing actual control: $name"
  }
  "Click $name : $($found.Current.BoundingRectangle)"
  Click-El $found
}
function Db-Check([string]$code) {
  python -c "import sqlite3,sys,json; db=sqlite3.connect(sys.argv[1]); $code" $db
  if($LASTEXITCODE -ne 0){throw "DB synthetic assertion failed"}
}

function Texts {
  try { @(Nodes | ForEach-Object { try {$_.Current.Name} catch{} }) } catch { @() }
}
function Wait-Text([string]$pattern,[int]$seconds=20){
  $end=(Get-Date).AddSeconds($seconds)
  do{
    $hits=@(Texts|Where-Object{$_ -like $pattern})
    if($hits.Count -ge 1){$hits|ForEach-Object{"UI text: $_"};return}
    Start-Sleep -Milliseconds 300
  }while((Get-Date) -lt $end)
  Texts|Tee-Object -FilePath event-uia.txt
  throw "Missing visible UI text: $pattern"
}
function Find-Id([string]$id) {
  foreach($node in (Nodes)){try{if($node.Current.AutomationId -eq $id -and -not $node.Current.IsOffscreen){return $node}}catch{}}
  return $null
}
function Click-Scrollable([string]$name){
  $panel=Find-Id "workflow-inspector-scroll"
  if(-not $panel){throw "Actual workflow inspector scroll viewport missing"}
  $bounds=$panel.Current.BoundingRectangle
  "Actual inspector scroll viewport $bounds"
  foreach($n in 1..15){
    $item=Find-Name $name
    if($item){
      $r=$item.Current.BoundingRectangle
      if($r.X -ge $bounds.X -and $r.Right -le ($bounds.Right+1) -and $r.Y -ge $bounds.Y -and $r.Bottom -le ($bounds.Bottom+1)){
        "Actual scrolled control $name at $r in $bounds";Click-El $item;return
      }
    }
    [W]::SetCursorPos([int]($bounds.X+$bounds.Width/2),[int]($bounds.Y+$bounds.Height/2))|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero);Start-Sleep -Milliseconds 450
  }
  Nodes|ForEach-Object {try{"$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Tee-Object -FilePath event-uia.txt
  throw "Cannot find scrollable actual control $name"
}
function Fast-Press($item){
  $r=$item.Current.BoundingRectangle
  [W]::SetCursorPos([int]($r.X+$r.Width/2),[int]($r.Y+$r.Height/2))|Out-Null
  [W]::mouse_event(2,0,0,0,[UIntPtr]::Zero)
  Start-Sleep -Milliseconds 25
  [W]::mouse_event(4,0,0,0,[UIntPtr]::Zero)
}
function Actual-StopTest {
  $test=Find-Name "Test";if(-not $test){throw "Actual Test button missing before Stop regression"}
  Fast-Press $test
  $stopButton=$null
  $end=(Get-Date).AddSeconds(2)
  do {
    $stopButton=Find-Name "Stop test"
    if($stopButton){break}
    Start-Sleep -Milliseconds 15
  }while((Get-Date) -lt $end)
  if(-not $stopButton){throw "Actual Stop was not available during test"}
  "Physical Stop button $($stopButton.Current.BoundingRectangle)"
  Fast-Press $stopButton
  Wait-Text "*Stopped by user*" 5
  $before=@(Texts|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
  if(@($before|Where-Object{$_ -match '^Error ·'}).Count -ne 1 -or @($before|Where-Object{$_ -match '^Running'}).Count -ne 0){throw "Stop did not settle the active node"}
  Start-Sleep -Seconds 2
  $after=@(Texts|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
  if(($before -join '|') -ne ($after -join '|')){throw "Stopped test advanced afterwards"}
  "Physical Stop settled exactly once, no later step: $($after -join ' | ')"|Tee-Object -Append proof.txt
  Shot "event-actual-stop"
}
function Start-TestWatch([string]$expected){
  $found=Find-Name "Test"
  if(-not $found){throw "Actual Test control missing"}
  $r=$found.Current.BoundingRectangle
  $watch=[System.Diagnostics.Stopwatch]::StartNew()
  Fast-Press $found
  $end=(Get-Date).AddSeconds(5);$seen=@();$previous="";$completed=$false
  do {
    $names=Texts
    $statuses=@($names|Where-Object{$_ -match '^(Idle|Running|Success|Error|Skipped)(?: ·|$)'})
    $joined=($statuses -join " | ")
    if($joined -and $joined -ne $previous){$seen+=$joined;$previous=$joined; "Actual status transition: $joined"|Tee-Object -Append proof.txt}
    if(@($names|Where-Object{$_ -like $expected}).Count -gt 0){$completed=$true;break}
    Start-Sleep -Milliseconds 70
  }while((Get-Date) -lt $end)
  $watch.Stop();$elapsed=$watch.ElapsedMilliseconds
  "Actual local test elapsed ms: $elapsed"|Tee-Object -Append proof.txt
  if(-not $completed -or $elapsed -le 0 -or $elapsed -gt 5000){throw "Deterministic test did not settle within positive 5-second bound"}
  if(@($seen|Where-Object{$_ -match "Running"}).Count -eq 0){throw "No actual intermediate Running status observed"}
  Wait-Text $expected
}
function Check-Statuses([int]$success,[int]$error,[int]$idle){
  $names=Texts
  $sc=@($names|Where-Object{$_ -match '^Success ·'}).Count
  $ec=@($names|Where-Object{$_ -match '^Error ·'}).Count
  $ic=@($names|Where-Object{$_ -match '^Idle(?: ·|$)'}).Count
  "UI step counts success=$sc error=$ec idle=$ic expected=$success/$error/$idle"
  if($sc -ne $success -or $ec -ne $error -or $ic -ne $idle){$names|Tee-Object -FilePath event-uia.txt;throw "Dry-run status mismatch"}
}

function Click-ScrollableId([string]$key,[bool]$prefix=$false) {
  $panel=Find-Id "workflow-inspector-scroll";if(-not $panel){throw "Actual workflow inspector viewport missing"}
  $bounds=$panel.Current.BoundingRectangle
  [W]::SetCursorPos([int]($bounds.X+$bounds.Width/2),[int]($bounds.Y+$bounds.Height/2))|Out-Null
  foreach($i in 1..6){[W]::mouse_event(0x800,0,0,360,[UIntPtr]::Zero);Start-Sleep -Milliseconds 160}
  foreach($i in 1..20){
    $hits=@(Nodes|Where-Object{try{
      $q=$_.Current
      $match=if($prefix){$q.AutomationId.StartsWith($key)}else{$q.AutomationId -eq $key}
      $r=$q.BoundingRectangle
      $match -and -not $q.IsOffscreen -and $q.IsEnabled -and $r.Width -gt 8 -and $r.X -ge ($bounds.X-1) -and $r.Right -le ($bounds.Right+1) -and $r.Y -ge ($bounds.Y-1) -and $r.Bottom -le ($bounds.Bottom+1)
    }catch{$false}})
    if($hits.Count -eq 1){"Physical scrolled picker $($hits[0].Current.AutomationId) at $($hits[0].Current.BoundingRectangle)"|Tee-Object -Append proof.txt;Click-El $hits[0];return}
    [W]::SetCursorPos([int]($bounds.X+$bounds.Width/2),[int]($bounds.Y+$bounds.Height/2))|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero);Start-Sleep -Milliseconds 350
  }
  Nodes|ForEach-Object{try{"$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Set-Content event-uia-picker.txt
  throw "Actual reachable picker control missing $key"
}
function Notch-Click([string]$key) {
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $end=(Get-Date).AddSeconds(12)
  $settled=$false
  $seen="";$scrolled=0
  do{
    $w=[W]::Notch()
    if($w -ne [IntPtr]::Zero){
      $top=[System.Windows.Automation.AutomationElement]::FromHandle($w)
      $all=$top.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
      $all | ForEach-Object {try{"$($_.Current.Name) $($_.Current.AutomationId) $($_.Current.BoundingRectangle)"}catch{}}|Set-Content "event-uia-$key.txt"
      $visible=@($all|Where-Object{try{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 0}catch{$false}})
      $words=($visible|ForEach-Object{try{$_.Current.Name}catch{}})-join "`n"
      $fallback=(@{"notch-workflow-launch-review"="Review launch";"notch-workflow-launch-dismiss"="Dismiss";"notch-workflow-review"="Review";"workflow-review-accept"="Accept";"workflow-review-reject"="Reject";"notch-workflow-open"="Open";"workflow-notice-close"="Close";"wa-approval-review"="Review owner request";"wa-approval-accept"="Accept";"notch-alert-close"="Close"})[$key]
      $targetContext=if($key -eq "wa-approval-review"){$words -like "*WhatsApp owner note review*"}elseif($key -eq "wa-approval-accept"){$words -like "*Synthetic exact owner title*" -and $words -like "*Original owner review body*" -and $words -like "*Replacement owner review body*" -and $words -like "*62000000001@s.whatsapp.net*" -and $words -notlike "*Synthetic arbitration reminder*"}elseif($key -eq "notch-alert-close"){$words -like "*Synthetic arbitration reminder*" -and $words -like "*Snooze 10 min*"}elseif($key -in @("notch-workflow-launch-review","notch-workflow-launch-dismiss")){$words -like "*Canvas workflow ready for fresh launch review*" -and $words -like "*Local trigger (no model call)*"}elseif($key -eq "notch-workflow-review"){$words -like "*Canvas workflow*action waiting for review*"}elseif($key -eq "notch-workflow-open"){$words -like "*QA exact triggered Word*QA exact workflow output*"}else{$words -like "*QA exact triggered Word*"}
      $hits=@($visible|Where-Object{try{$_.Current.AutomationId -eq $key -and $_.Current.IsEnabled -and $_.Current.BoundingRectangle.Width -gt 8}catch{$false}})
      if($hits.Count -eq 0 -and $targetContext -and $fallback){
        $hits=@($visible|Where-Object{try{$_.Current.Name -eq $fallback -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.IsEnabled -and $_.Current.BoundingRectangle.Width -gt 8}catch{$false}})
      }
      if($hits.Count -eq 1 -and $targetContext) {
        # Notch deliberately ignores a pointer press during its first 700ms on a new
        # alert. Observe the exact actual card, let it settle, then re-read the
        # current accessibility control and geometry before ONE physical click.
        if($key -in @("notch-workflow-launch-review","notch-workflow-launch-dismiss","notch-workflow-review","notch-workflow-open","wa-approval-review","wa-approval-accept","notch-alert-close") -and -not $settled){
          "Observed exact $key card; settle 1000ms, then reread actual control (no click yet)" | Tee-Object -Append proof.txt
          $settled=$true
          Start-Sleep -Milliseconds 1000
          continue
        }
        if($key -in @("workflow-review-accept","workflow-review-reject")){
          $spec=python -c "import sqlite3,json,sys; d=sqlite3.connect(sys.argv[1]); r=json.loads(d.execute('select record from canvas_workflow_live_runs order by id desc limit 1').fetchone()[0]); print(json.dumps(dict(r['pending']['file'],body=r['pending']['body'])))" (Join-Path $root ".vestra\workspace.db") | ConvertFrom-Json
          if($LASTEXITCODE -ne 0 -or !$spec.name){throw "Actual pending frame missing"}
          $seen+="`n$words"
          $need=@("Local Exports",$spec.name,$spec.source_sha256,$spec.expected_sha256,$spec.body)
          $absent=@($need|Where-Object{$seen -notlike "*$_*"})
          if($absent.Count -gt 0){
            $b=New-Object System.Drawing.Bitmap 780,450
            $g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen([int]($screen.X+$screen.Width/2)-390,$screen.Y,0,0,$b.Size)
            $b.Save("$PWD\event-word-review-scroll-$scrolled.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
            $scrolled+=1;if($scrolled -gt 7){throw "Exact reviewed path/body/hash unreachable: $absent"}
            [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+170))|Out-Null
            [W]::mouse_event(0x800,0,0,[uint32]4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 450
            continue
          }
          "Verified physical review exact Word body, destination and both hashes after local trigger launch"|Tee-Object -Append proof.txt
        }
        $b=New-Object System.Drawing.Bitmap 780,450
        $g=[System.Drawing.Graphics]::FromImage($b)
        $g.CopyFromScreen([int]($screen.X+$screen.Width/2)-390,$screen.Y,0,0,$b.Size)
        $b.Save("$PWD\event-$key.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
        "Physical Notch $key $($hits[0].Current.BoundingRectangle)" | Tee-Object -Append proof.txt
        Click-El $hits[0];return
      }
    }
    [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
    Start-Sleep -Milliseconds 350
  }while((Get-Date) -lt $end)
  [W]::All()
  if(Test-Path "event-uia-$key.txt"){Get-Content "event-uia-$key.txt"}
  $b=New-Object System.Drawing.Bitmap 780,450
  $g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen([int]($screen.X+$screen.Width/2)-390,$screen.Y,0,0,$b.Size)
  $b.Save("$PWD\event-failure-$key.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
  throw "Actual Notch control missing: $key"
}
$source=$root
$watch=Join-Path $env:RUNNER_TEMP ("vestra-trigger-watch-"+[guid]::NewGuid())
$originalWatch=$watch
$restoredWatch=Join-Path $env:RUNNER_TEMP ("vestra-restored-watch-"+[guid]::NewGuid())
$dueMinute=""
function Set-Root([string]$path,[string]$folder){
  $script:root=$path;$script:db=Join-Path $path ".vestra\workspace.db";$script:watch=$folder;$env:VESTRA_WORKSPACE_ROOT=$path
}
function Check([string]$phase){
  python check/workflow-trigger-fixture.py $root $phase $Case $watch "$dueMinute"
  if($LASTEXITCODE -ne 0){throw "Exact actual trigger assertion failed $phase"}
}
function Wait-Check([string]$phase,[int]$seconds=20){
  $end=(Get-Date).AddSeconds($seconds)
  do{
    python check/workflow-trigger-fixture.py $root $phase $Case $watch "$dueMinute" 2>$null
    if($LASTEXITCODE -eq 0){return}
    Start-Sleep -Milliseconds 350
  }while((Get-Date) -lt $end)
  Check $phase
}
function Click-Control([string]$id,[string]$name){
  $el=Find-Id $id
  if($el){Click-El $el}else{Click-Name $name}
}
function Open-App([string]$page){
  $p=Start-Process $script:app -ArgumentList $page -PassThru
  Start-Sleep -Seconds 9;if($p.HasExited){throw "Actual app $page exited"};Place
}
function Notch-Words {
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $handle=[W]::Notch();if($handle -eq [IntPtr]::Zero){return ""}
  $ae=[System.Windows.Automation.AutomationElement]::FromHandle($handle)
  $all=$ae.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)
  return ((@($all|Where-Object{try{!$_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 0}catch{$false}}|ForEach-Object{try{$_.Current.Name}catch{}}))-join "`n")
}
function Wait-NotchState([string]$pattern,[string]$forbidden="",[int]$seconds=15){
  $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $until=(Get-Date).AddSeconds($seconds)
  do{
    [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+1))|Out-Null
    Start-Sleep -Milliseconds 350
    $words=Notch-Words
    if($words -like $pattern -and (!$forbidden -or $words -notlike $forbidden)){
      "Physical Notch state matched $pattern; forbidden=$forbidden; visible=$words"|Tee-Object -Append proof.txt|Out-Host
      return $words
    }
  }while((Get-Date)-lt $until)
  Shot "event-arbitration-state-failure"
  throw "Expected visible exact card $pattern, excluding $forbidden; observed $words"
}
function Pair-OfflineOwner([bool]$first){
  Place
  Click-Name "Settings";Click-Control "set-nav-9" "WhatsApp Beta"
  if($first){
    $switch=$null
    foreach($candidate in (Nodes)){try{
      if($candidate.Current.Name -eq "WhatsApp Beta" -and !$candidate.Current.IsOffscreen){$null=$candidate.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern);$switch=$candidate;break}
    }catch{}}
    if(!$switch){throw "Actual default-OFF WhatsApp toggle not found"}
    $state=$switch.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Current.ToggleState
    if($state -ne [System.Windows.Automation.ToggleState]::Off){throw "WhatsApp not default OFF"}
    Click-El $switch
  }
  Click-Name "Self-chat"
  if((Get-FileHash $script:fixtureBridge).Hash -ne $script:fixtureHash){throw "Refuse Pair without exact offline no-network fixture"}
  Click-Name "Pair";Wait-Text "*WhatsApp connected*"
  Shot "event-wa-paired"
}
function Send-Owner {
  $signal=Join-Path $root ".vestra\synthetic-owner-incoming.json"
  $id=(Get-Content arbitration-owner-id.txt -Raw).Trim()
  if($id -notmatch "^\d+$"){throw "Missing exact owner note fixture ID"}
  $tmp=$signal+".new"
  [IO.File]::WriteAllText($tmp,(@{id="owner-arbitration-450";text="/note edit $id | Replacement owner review body"}|ConvertTo-Json -Compress))
  Move-Item $tmp $signal
}
function Fresh-Owner-Review {
  $until=(Get-Date).AddSeconds(15)
  do{
    $words=Notch-Words
    if($words -like "*Review owner request*"){Notch-Click "wa-approval-review";break}
    if($words -like "*Synthetic exact owner title*" -and $words -notlike "*Synthetic arbitration reminder*"){break}
    Start-Sleep -Milliseconds 350
  }while((Get-Date)-lt $until)
  $null=Wait-NotchState "*Synthetic exact owner title*" "*Synthetic arbitration reminder*"
}
function Open-Workflow{
  Open-Home;Click-Name "Canvas";Click-Name "Workflow"
}
function Set-Field([string]$id,[string]$value){
  $el=Find-Id $id
  $panel=Find-Id "workflow-trigger-scroll"
  if($panel){
    $bounds=$panel.Current.BoundingRectangle
    foreach($n in 1..16){
      $el=Find-Id $id
      if($el){
        $r=$el.Current.BoundingRectangle
        if($r.Y -ge ($bounds.Y-1) -and $r.Bottom -le ($bounds.Bottom+1)){break}
      }
      [W]::SetCursorPos([int]($bounds.X+$bounds.Width/2),[int]($bounds.Y+$bounds.Height/2))|Out-Null
      [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero);Start-Sleep -Milliseconds 450
    }
  }
  if(-not $el){throw "Actual field missing $id"}
  Click-El $el
  [System.Windows.Forms.SendKeys]::SendWait("^a")
  [System.Windows.Forms.Clipboard]::SetText($value)
  [System.Windows.Forms.SendKeys]::SendWait("^v")
  Start-Sleep -Milliseconds 400
}
function Configure-Trigger([bool]$freshFork=$false){
  Click-Name "Trigger settings"
  if($Case -eq "schedule"){
    Click-Control "workflow-trigger-period-kind" "Every N minutes"
    $due=(Get-Date).AddMinutes(2)
    $script:dueMinute=[string]($due.Hour*60+$due.Minute)
    "Actual selected daily local time $($due.ToString('HH:mm'))"|Tee-Object -Append proof.txt
    Set-Field "workflow-trigger-time" ($due.ToString("HH:mm"))
  }else{Set-Field "workflow-trigger-folder" $watch}
  Click-Name "Review trigger"
  Wait-Text "*Review exact trigger permission*"
  Wait-Text "*No model or action runs automatically*"
  Check "pre-enable"
  Shot "event-trigger-review-$Case"
  Click-Name "Enable trigger"
  Wait-Text "*Enabled. Only future matched events/periods*"
  if($freshFork){Check "enabled-restored"}else{Check "enabled"}
  Click-Name "Back to workflow"
}
function Actual-File-Offer{
  Start-Sleep -Seconds 1
  Set-Content (Join-Path $watch "WRONG_PRIVATE_443.txt") "PRIVATE_WRONG_BYTES_443"
  Start-Sleep -Seconds 3
  Check "idle"
  Set-Content (Join-Path $watch "PRIVATE_FILENAME_A_443.xlsx") "PRIVATE_FILE_BYTES_A_443"
  Start-Sleep -Milliseconds 400
  Set-Content (Join-Path $watch "PRIVATE_FILENAME_B_443.xlsx") "PRIVATE_FILE_BYTES_B_443"
  Wait-Check "offer" 15
}
function Install-Exact([string]$setup){
  $installer=Start-Process $setup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "Installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "Vestra not installed"}
  "Installed executable SHA256 $((Get-FileHash $app).Hash)"|Tee-Object -Append proof.txt
}
$model=$null
try{
  foreach($path in @($watch,$restoredWatch)){New-Item -ItemType Directory -Force $path|Out-Null}
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $root $folder)|Out-Null}
  python -c "import sqlite3,sys;sqlite3.connect(sys.argv[1]).close()" $db
  if($LASTEXITCODE -ne 0){throw "Synthetic fixture initialization failed"}
  Install-Exact $NewSetup
  $newHash=(Get-FileHash $app -Algorithm SHA256).Hash
  $originalInstall=Split-Path $app
  $originalBridge=Join-Path $originalInstall "whatsapp-sidecar\bridge.mjs"
  $bridgeHash=(Get-FileHash $originalBridge -Algorithm SHA256).Hash
  if($bridgeHash -ne "65AA77BA3ABC3196A27DF33CE4D3C2295DB89AF4A9EE69B88900CD0FA993A98A"){throw "Production bridge differs from exact verified source"}
  $copy=Join-Path $env:RUNNER_TEMP ("vestra-arbitration-app-"+[guid]::NewGuid())
  Copy-Item $originalInstall $copy -Recurse
  $script:app=Join-Path $copy "Vestra.exe"
  $script:fixtureBridge=Join-Path $copy "whatsapp-sidecar\bridge.mjs"
  $fixture=Join-Path $PWD "check\owner-uat-fixture.mjs"
  $script:fixtureHash=(Get-FileHash $fixture -Algorithm SHA256).Hash
  if($fixtureHash -ne "9A152A34E26BF6C7CC020613056E1896324EBAAF206E454316E5E7E65B4B6261"){throw "Wrong exact local-only owner fixture"}
  Copy-Item $fixture $fixtureBridge -Force
  if((Get-FileHash $fixtureBridge).Hash -ne $fixtureHash -or (Get-FileHash $app).Hash -ne $newHash -or (Get-FileHash $originalBridge).Hash -ne $bridgeHash){throw "Synthetic copy must preserve exact app and original bridge"}
  "Exact exe $newHash original bridge $bridgeHash fixture $fixtureHash; separate test-only no-network copy"|Tee-Object -Append proof.txt
  Open-Home;Stop-Vestra
  Check "seed"
  $model=Start-Process python -ArgumentList "check/workflow-trigger-provider.py" -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  if($model.HasExited){throw "Synthetic localhost provider failed"}
  $tags=Invoke-RestMethod "http://127.0.0.1:11434/api/tags" -NoProxy
  if($tags.models[0].name -ne "workflow-fake"){throw "Wrong fake provider"}
  Open-Home;Pair-OfflineOwner $true
  Click-Name "Canvas";Click-Name "Workflow"
  Configure-Trigger
  if($Case -eq "schedule"){
    Wait-Check "offer" 160
    Notch-Click "notch-workflow-launch-dismiss"
    Wait-Check "schedule-dismiss"
    Start-Sleep -Seconds 20;Check "schedule-dismiss"
    Stop-Vestra;Open-Home;Start-Sleep -Seconds 3;Check "schedule-dismiss"
    "INSTALLED_TRIGGER_SCHEDULE_PASS actual daily due local launch, physical dismissal, no model/no duplicate on poll/restart"|Tee-Object -Append proof.txt
  }elseif($Case -eq "file"){
    Actual-File-Offer
    $null=Wait-NotchState "*Canvas workflow ready for fresh launch review*" "*Group chat:*"
    Send-Owner
    $null=Wait-NotchState "*WhatsApp owner note review*" "*Group chat:*"
    Wait-Check "both-pending"
    Notch-Click "wa-approval-review"
    $null=Wait-NotchState "*Synthetic exact owner title*" "*Synthetic arbitration reminder*"
    Check "both-pending"
    Check "reminder-set"
    $null=Wait-NotchState "*Synthetic arbitration reminder*" "*Group chat:*"
    $words=Notch-Words
    if($words -match "(?m)^Accept$"){throw "Owner Accept visible under higher-priority reminder"}
    Notch-Click "notch-alert-close"
    Wait-Check "reminder-dismissed"
    Fresh-Owner-Review
    Check "both-pending"
    Notch-Click "wa-approval-accept"
    Wait-Check "wa-accepted"
    $null=Wait-NotchState "*Canvas workflow ready for fresh launch review*" "*Group chat:*"
    Notch-Click "notch-workflow-launch-review"
    Place
    Wait-Text "*Enter only the current text*"
    Click-Name "Review live run"
    Wait-Text "*enter current typed input first*"
    Check "current-empty"
    Set-Field "workflow-input" "QA CURRENT LAUNCH 443"
    Click-Name "Review live run"
    Wait-Text "*source match verified*"
    Wait-Text "*Exact model input:*QA CURRENT LAUNCH 443*"
    Wait-Text "*APPROVED_TRIGGER_443_MARKER*"
    Check "current-empty"
    Shot "event-live-reviewed-trigger"
    Click-Name "Start live"
    Wait-Check "live-wait" 15
    Notch-Click "notch-workflow-review"
    Check "live-wait"
    Notch-Click "workflow-review-accept"
    Wait-Check "accepted"
    Place;Click-Name "Trigger settings"
    Click-Name "Pause trigger";Wait-Check "paused"
    Set-Content (Join-Path $watch "PAUSED_PRIVATE_443.xlsx") "PRIVATE_PAUSED_BYTES_443"
    Start-Sleep -Seconds 5;Check "paused"
    Check "arbitration-final"
    $null=Wait-NotchState "*Group chat: handoff needs approval*" "*WhatsApp owner note review*" 35
    Shot "event-group-only-after-clear"
    Place;Click-Name "Settings";Click-Control "set-nav-9" "WhatsApp Beta"
    Click-Name "Unlink";Wait-Text "*Local keys removed*"
    Stop-Vestra;Open-Home
    Check "arbitration-final"
    Pair-OfflineOwner $false
    Send-Owner;Start-Sleep -Seconds 4
    Check "arbitration-final"
    $null=Wait-NotchState "*Group chat: handoff needs approval*" "*WhatsApp owner note review*" 25
    Shot "event-group-after-restart-no-replay"
    Click-Name "Unlink";Wait-Text "*Local keys removed*"
    "INSTALLED_ARBITRATION_PASS exact competing reminder dismissed alone, WA approved once, separate fresh workflow launch and Word approval once, group only after clear, restart replay inert"|Tee-Object -Append proof.txt
  }elseif($Case -eq "restore-downgrade"){
    Actual-File-Offer
    Check "source-snapshot"
    Click-Control "Settings" "Settings"
    Click-Control "set-nav-5" "Backup & restore"
    Click-Control "set-backup-now" "Back up now"
    Click-Control "set-backup-advanced" "Advanced restore, import, and recovery"
    $old=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-")}|ForEach-Object{$_.FullName})
    Click-Control "set-point-restore-0" "Restore"
    $restored=$null
    foreach($i in 1..20){
      $new=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-") -and $_.FullName -notin $old}|ForEach-Object{$_.FullName})
      if($new.Count -eq 1){$restored=$new[0];break};Start-Sleep -Milliseconds 500
    }
    if(-not $restored){throw "Actual Settings restore did not create new root"}
    Wait-Text "*Copied workflow triggers held for fresh review:*1*" 15
    Shot "event-trigger-copy-hold"
    Check "source-unchanged"
    Stop-Vestra;Set-Root $restored $restoredWatch;Open-Home
    Check "restored-held"
    Set-Content (Join-Path $originalWatch "OLD_ROOT_CHANGE_443.xlsx") "PRIVATE_OLD_ROOT_BYTES_443"
    Start-Sleep -Seconds 5;Check "restored-held"
    Click-Name "Canvas";Click-Name "Workflow"
    Configure-Trigger $true
    Set-Content (Join-Path $restoredWatch "RESTORED_FRESH_443.xlsx") "PRIVATE_NEW_ROOT_BYTES_443"
    Wait-Check "restored-fresh" 15
    Stop-Vestra;Set-Root $source $originalWatch
    Check "source-unchanged"
    if(-not(Test-Path $OldSetup)){throw "Missing pinned published old installer"}
    $oldHash=(Get-FileHash $OldSetup -Algorithm SHA256).Hash.ToLowerInvariant()
    if($oldHash -ne "499211db67a91c8494f36d734cee0145a281247def424c0321c2b567c7575281"){throw "Old v0.11.1 installer checksum mismatch"}
    Install-Exact $OldSetup
    $oldExe=(Get-FileHash $app -Algorithm SHA256).Hash
    if($oldExe -eq $newHash){throw "Downgrade did not actually replace app binary"}
    "Actual old release v0.11.1 setup SHA256 $oldHash exe $oldExe"|Tee-Object -Append proof.txt
    Open-App "assistant"
    Click-Control "bot-91" "QA Trigger Bot"
    if(@(Texts|Where-Object{$_ -like "*Legacy disabled QA routine*"}).Count -eq 0){
      Click-Control "bot-panel-toggle" "About QA Trigger Bot"
    }
    if(@(Texts|Where-Object{$_ -like "*Legacy disabled QA routine*"}).Count -eq 0 -and (Find-Name "My work")){
      Click-Name "My work"
    }
    Wait-Text "*Legacy disabled QA routine*" 15
    Shot "event-old-reader"
    Set-Content (Join-Path $originalWatch "OLD_BINARY_SHOULD_NOT_RUN.xlsx") "PRIVATE_OLD_BINARY_BYTES_443"
    Start-Sleep -Seconds 5;Check "old-no-run"
    Stop-Vestra
    Install-Exact $NewSetup
    if((Get-FileHash $app -Algorithm SHA256).Hash -ne $newHash){throw "Re-upgrade binary differs from pinned exact product"}
    Open-Home;Wait-Check "upgrade-held" 15
    Start-Sleep -Seconds 2
    Set-Content (Join-Path $originalWatch "UPGRADE_NEW_443.xlsx") "PRIVATE_NEW_UPGRADE_BYTES_443"
    Wait-Check "upgrade-new" 15
    "INSTALLED_TRIGGER_RESTORE_DOWNGRADE_PASS actual Settings copied holder/new enable; actual older reader ordinary job unchanged/no workflow run; re-upgrade holds old pending, only new event offers once"|Tee-Object -Append proof.txt
  }else{throw "Unknown QA case"}
}finally{
  Stop-Vestra
  if($model -and !$model.HasExited){Stop-Process -Id $model.Id -Force}
}
