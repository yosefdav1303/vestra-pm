param([string]$NewSetup,[ValidateSet("Word","Markdown","Pptx","Excel")][string]$Output="Word",[switch]$InvalidExcel)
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
$root=Join-Path $env:RUNNER_TEMP ("vestra-canvas-364-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$root
$env:VESTRA_LANG="en"
$db=Join-Path $root ".vestra\workspace.db"
function Stop-Vestra { Get-Process Vestra -ErrorAction SilentlyContinue|Stop-Process -Force;Start-Sleep -Seconds 2 }
function Open-Home([string]$page="home") {
  $p=Start-Process $script:app -ArgumentList $page -PassThru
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
function Make-Visible([string]$id,[string]$label="",[bool]$up=$false){
  foreach($n in 1..15){
    $el=Find-Id $id
    if(!$el -and $label){$el=Find-Name $label}
    if(!$el -and $id -like "make-workflow-source-detail-*"){
      $details=@(Nodes|Where-Object{try{!$_.Current.IsOffscreen -and $_.Current.Name -like "Exact historical workflow receipt*"}catch{$false}})
      if($details.Count -eq 1){$el=$details[0]}
    }
    if($el){
      $r=$el.Current.BoundingRectangle
      if($r.X -ge $script:x -and $r.Right -le $script:x+1000 -and $r.Y -ge $script:y+50 -and $r.Bottom -le $script:y+680 -and $r.Width -gt 0 -and $r.Height -gt 0){
        "Actual exact gallery control $id fully visible at $r"|Tee-Object -Append proof.txt|Out-Host
        return $el
      }
    }
    [W]::SetCursorPos([int]($script:x+850),[int]($script:y+480))|Out-Null
    $wheel=if($up){[uint32]120}else{[uint32]4294967176}
    [W]::mouse_event(0x800,0,0,$wheel,[UIntPtr]::Zero);Start-Sleep -Milliseconds 300
  }
  Shot "event-gallery-visibility-failure-$id"
  throw "Cannot physically reach exact gallery control $id"
}
function Select-ActualBindings {
  Click-Name "Node 2: Bot Step"
  Click-ScrollableId "workflow-pick-bot"
  Click-ScrollableId "workflow-bot-91"
  Click-ScrollableId "workflow-pick-skill"
  $skillSha=(Get-FileHash (Join-Path $root "bots\91\skills\vestra-managed-91\SKILL.md") -Algorithm SHA256).Hash.ToLowerInvariant()
  Click-ScrollableId "workflow-skill-managed:91:1:$skillSha"
  Click-ScrollableId "workflow-pick-model"
  Click-ScrollableId "workflow-model-local|" $true
  Shot "event-live-bindings"
  Click-Name "Save"
  Check "selected"
}
function Check([string]$phase) {
  python check/workflow-live-fixture.py $root $phase $Output
  if($LASTEXITCODE -ne 0){throw "Actual DB/model assertion failed $phase"}
}
function Wait-Check([string]$phase,[int]$seconds=12) {
  $end=(Get-Date).AddSeconds($seconds)
  do{
    python check/workflow-live-fixture.py $root $phase $Output 2>$null
    if($LASTEXITCODE -eq 0){return}
    Start-Sleep -Milliseconds 200
  }while((Get-Date) -lt $end)
  Check $phase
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
      $fallback=(@{"notch-workflow-review"="Review";"workflow-review-accept"="Accept";"workflow-review-reject"="Reject";"notch-workflow-open"="Open";"workflow-notice-close"="Close"})[$key]
      $targetContext=if($key -eq "notch-workflow-review"){$words -like "*Canvas workflow*action waiting for review*"}elseif($key -eq "notch-workflow-open"){$words -like "*QA exact approved local output*QA exact workflow output*"}else{$words -like "*QA exact approved local output*"}
      $hits=@($visible|Where-Object{try{$_.Current.AutomationId -eq $key -and $_.Current.IsEnabled -and $_.Current.BoundingRectangle.Width -gt 8}catch{$false}})
      if($hits.Count -eq 0 -and $targetContext -and $fallback){
        $hits=@($visible|Where-Object{try{$_.Current.Name -eq $fallback -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button" -and $_.Current.IsEnabled -and $_.Current.BoundingRectangle.Width -gt 8}catch{$false}})
      }
      if($hits.Count -eq 1 -and $targetContext) {
        # Notch deliberately ignores a pointer press during its first 700ms on a new
        # alert. Observe the exact actual card, let it settle, then re-read the
        # current accessibility control and geometry before ONE physical click.
        if($key -in @("notch-workflow-review","notch-workflow-open") -and -not $settled){
          "Observed exact $key card; settle 1000ms, then reread actual control (no click yet)" | Tee-Object -Append proof.txt
          $settled=$true
          Start-Sleep -Milliseconds 1000
          continue
        }
        if($key -in @("workflow-review-accept","workflow-review-reject")){
          $spec=python -c "import sqlite3,json,sys; d=sqlite3.connect(sys.argv[1]); r=json.loads(d.execute('select record from canvas_workflow_live_runs order by id desc limit 1').fetchone()[0]); print(json.dumps(dict(r['pending']['file'],body=r['pending']['body'])))" $db | ConvertFrom-Json
          if($LASTEXITCODE -ne 0 -or !$spec.name){throw "Actual pending preview missing from DB"}
          $seen+="`n$words"
          $need=@("Local Exports",$spec.name,$spec.source_sha256,$spec.expected_sha256,$spec.body)
          if($Output -eq "Pptx"){$need+=@("PowerPoint text-only draft","figures are not independently verified")}
          if($Output -eq "Excel"){$need+=@("Excel draft: literal text and integer cells only","figures are not independently verified","Column 1:","Column 2:","Row 1:","Row 2:")}
          $absent=@($need|Where-Object{-not $seen.Contains($_)})
          if($absent.Count -gt 0){
            $b=New-Object System.Drawing.Bitmap 780,450
            $g=[System.Drawing.Graphics]::FromImage($b);$g.CopyFromScreen([int]($screen.X+$screen.Width/2)-390,$screen.Y,0,0,$b.Size)
            $b.Save("$PWD\event-review-scroll-$scrolled.jpg",[System.Drawing.Imaging.ImageFormat]::Jpeg);$g.Dispose();$b.Dispose()
            $scrolled+=1;if($scrolled -gt 7){throw "Exact reviewed destination/body/hash not reachable by actual scroll: $absent"}
            [W]::SetCursorPos([int]($screen.X+$screen.Width/2),[int]($screen.Y+170))|Out-Null
            [W]::mouse_event(0x800,0,0,[uint32]4294967176,[UIntPtr]::Zero);Start-Sleep -Milliseconds 450
            continue
          }
          "Verified actual Notch visible approval title, exact body, destination and both SHA256 across actual scroll: $($spec.name)"|Tee-Object -Append proof.txt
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
function Set-Input {
  $el=Find-Name "Current typed input / test example"
  if(-not $el){$el=Find-Id "workflow-input"}
  if(-not $el){throw "Actual typed input control missing"}
  Click-El $el
  [System.Windows.Forms.SendKeys]::SendWait("^a")
  [System.Windows.Forms.SendKeys]::SendWait("QA CURRENT INPUT 364")
  Start-Sleep -Milliseconds 450
}
function Review {
  Place
  Set-Input;Click-Name "Review live run"
  Wait-Text "*Recipient: custom*"
  Wait-Text "*Exact model input:*QA CURRENT INPUT 364*"
  Wait-Text "*APPROVED_SKILL_364_MARKER*"
  if($Output -eq "Excel"){Wait-Text "*exact Excel table contract*"}
  Shot "event-live-reviewed"
}
function Start-Live { Review; Click-Name "Start live" }
$model=$null
try {
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $root $folder)|Out-Null}
  python -c "import sqlite3,sys;sqlite3.connect(sys.argv[1]).close()" $db
  if($LASTEXITCODE -ne 0){throw "Synthetic DB fixture failed"}
  $installer=Start-Process $NewSetup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "Installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "Vestra not installed"}
  "Installed exact exe SHA256 $((Get-FileHash $app).Hash)" | Tee-Object -Append proof.txt
  Open-Home;Stop-Vestra
  Check "seed"
  $model=Start-Process python -ArgumentList "check/workflow-live-provider.py" -PassThru -RedirectStandardOutput event-model.txt -RedirectStandardError event-modelerr.txt -WindowStyle Hidden
  Start-Sleep -Seconds 2
  if($model.HasExited){throw "Fake provider did not launch"}
  $tags=Invoke-RestMethod "http://127.0.0.1:11434/api/tags" -NoProxy
  if($tags.models[0].name -ne "workflow-fake"){throw "Wrong provider"}
  Open-Home;Click-Name "Canvas";Click-Name "Workflow"
  Select-ActualBindings
  Review;Check "cancel";Click-Name "Cancel review";Check "cancel"
  if($InvalidExcel){Set-Content workflow-mode.txt "invalid";Start-Live;Wait-Check "invalid";Wait-Text "*formula-like*";if(@(Texts|Where-Object{ $_ -and $_.Contains("=1+1") }).Count){throw "Invalid formula appeared in UI"};Shot "event-invalid-excel-refused";Stop-Vestra;Open-Home "assistant";Start-Sleep -Seconds 3;Check "invalid";"INSTALLED_INVALID_EXCEL_PASS" | Tee-Object -Append proof.txt;return}
  Start-Live;Wait-Check "wait:1"
  Notch-Click "notch-workflow-review";Check "wait:1"
  Notch-Click "workflow-review-accept";Wait-Check "accepted"
  Start-Live;Wait-Check "wait:2"
  Notch-Click "notch-workflow-review";Check "wait:2"
  Notch-Click "workflow-review-reject";Wait-Check "rejected"
  Start-Live;Wait-Check "wait:3"
  Notch-Click "notch-workflow-review";Check "wait:3";Check "occupy"
  Notch-Click "workflow-review-accept";Wait-Check "occupied"
  Start-Live;Wait-Check "wait:4"
  Notch-Click "notch-workflow-review";Check "wait:4";Check "link-exports"
  if(Test-Path "link-unsupported.flag"){
    Notch-Click "workflow-review-reject";Wait-Check "link-unsupported"
  }else{
    Notch-Click "workflow-review-accept";Wait-Check "linked-refused"
  }
  Set-Content workflow-mode.txt "delay"
  Start-Live;Wait-Check "inflight";Click-Name "Stop live";Wait-Check "stopped"
  Start-Sleep -Seconds 9;Check "stopped";Remove-Item workflow-mode.txt
  Start-Live;Wait-Check "wait:6";Stop-Vestra
  Open-Home "assistant";Wait-Check "restart";Start-Sleep -Seconds 3;Check "restart"
  Click-Name "Make"
  $item=python -c "import sqlite3,json,sys; d=sqlite3.connect(sys.argv[1]); r=json.loads(d.execute('select record from canvas_workflow_live_runs order by id limit 1').fetchone()[0]); print(json.dumps(dict(id=r['receipt']['id'],run=r['id'],canvas=r['canvas'],file=r['receipt']['file']['spec']['name'],sha=r['receipt']['file']['output_sha256'])))" $db | ConvertFrom-Json
  if($LASTEXITCODE -ne 0 -or !$item.id){throw "Missing actual committed workflow receipt"}
  Wait-Text "*$($item.file)*";Shot "event-make-reopened"
  if($Output -eq "Pptx"){
    $preview=Make-Visible "make-preview-$($item.id)" "Preview" $true
    Click-El $preview
    Wait-Text "*slides*"
    Wait-Text "*QA exact workflow output 1*"
    Wait-Text "*figures are not independently verified*"
    Shot "event-make-pptx-preview"
  }
  if($Output -eq "Excel"){$preview=Make-Visible "make-preview-$($item.id)" "Preview" $true;Click-El $preview;Wait-Text "*Draft (unverified)*";Wait-Text "*QA exact workflow output 1*";Shot "event-make-excel-preview"}
  $source=Make-Visible "make-source-$($item.id)" "Source workflow" $true
  Click-El $source
  $detail=Make-Visible "make-workflow-source-detail-$($item.id)"
  Wait-Text "*Exact historical workflow receipt*Canvas #$($item.canvas)*run #$($item.run)*node #3*"
  Wait-Text "*$($item.sha)*"
  Wait-Text "*Verified current output bytes*"
  Shot "event-make-exact-historical-source"
  Check "restart";Check "tamper"
  # Exact source inspection must not label changed bytes as verified.
  $source=Make-Visible "make-source-$($item.id)" "Source workflow" $true
  Click-El $source
  $detail=Make-Visible "make-workflow-source-detail-$($item.id)"
  Wait-Text "*Output unavailable or changed; original receipt retained*"
  Shot "event-make-tampered-refused"
  Check "restore-tamper"
  $source=Make-Visible "make-source-$($item.id)" "Source workflow" $true
  Click-El $source;$detail=Make-Visible "make-workflow-source-detail-$($item.id)";Wait-Text "*Verified current output bytes*"
  Check "restart";Check "evidence"
  "INSTALLED_MANUAL_WORKFLOW_$Output PASS actual review, model scope, approval and receipt" | Tee-Object -Append proof.txt
}finally{
  Stop-Vestra
  if($model -and !$model.HasExited){Stop-Process -Id $model.Id -Force}
}
