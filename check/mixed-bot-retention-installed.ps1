param([string]$NewSetup,[string]$Case)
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
$root=Join-Path $env:RUNNER_TEMP ("vestra-rc-0120-"+[guid]::NewGuid())
$env:VESTRA_WORKSPACE_ROOT=$root
$lang="id"
$env:VESTRA_LANG=$lang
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
function Verify-ChatMarker([string]$own,[string]$other,[string]$stage) {
  Wait-Text "*$own*" 20
  $names=@(Texts)
  if(@($names|Where-Object{$_ -eq $own}).Count -ne 1 -or @($names|Where-Object{$_ -eq $other}).Count -ne 0){throw "Exact bot UI selection or marker uniqueness failed: $stage"}
  "ACTUAL UNIQUE BOT UI $stage own=$own once; other absent"|Tee-Object -Append proof.txt
}
function Find-Id([string]$id) {
  foreach($node in (Nodes)){try{if($node.Current.AutomationId -eq $id -and -not $node.Current.IsOffscreen){return $node}}catch{}}
  return $null
}
function Click-Control([string]$id,[string]$name){
  $el=Find-Id $id
  if($el){Click-El $el}else{Click-Name $name}
}
function Open-App([string]$page){
  $p=Start-Process $script:app -ArgumentList $page -PassThru
  Start-Sleep -Seconds 9;if($p.HasExited){throw "Actual app $page exited"};Place
}

function Install-Exact([string]$setup,[string]$version,[string]$numeric){
  $installer=Start-Process $setup -ArgumentList "/S" -Wait -PassThru
  if($installer.ExitCode -ne 0){throw "Installer exit $($installer.ExitCode)"}
  Start-Sleep -Seconds 4;Stop-Vestra
  if(-not(Test-Path $app)){throw "Vestra not installed"}
  $file=(Get-Item $app).VersionInfo
  $reg=Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VestraRune'
  if($reg.DisplayVersion -ne $version){throw "Incorrect installed registry version"}
  if($numeric){
    if($file.FileVersion -ne $version -or $file.ProductVersion -ne $version -or "$($file.FileMajorPart).$($file.FileMinorPart).$($file.FileBuildPart).$($file.FilePrivatePart)" -ne $numeric){throw "Actual RC executable resource version mismatch"}
  }
  "ACTUAL INSTALLED $version SETUP SHA256 $((Get-FileHash $setup).Hash) EXE SHA256 $((Get-FileHash $app).Hash)"|Tee-Object -Append proof.txt
}

try {
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $root $folder)|Out-Null}
  Install-Exact $NewSetup "0.12.0-rc.1" "0.12.0.1"
  if((Get-FileHash $app).Hash -ne "521F9084886A2F3433FD1FABD2EEC451D4347535B480B5042DD232C409A503F2"){throw "Wrong exact 467 executable"}
  Open-Home;Stop-Vestra
  Db-Check "db.executemany('INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value',[('native.onboarded','1'),('native.bot_intro','1'),('native.language', '$lang'),('notch.hidden','true')]);db.commit()"
  Open-App assistant;Stop-Vestra
  python check/mixed-bot-retention-fixture.py $Case seed $db
  if($LASTEXITCODE -ne 0){throw "Fixture seed failed"}
  $copy=Join-Path $env:RUNNER_TEMP ("retention-original-"+[guid]::NewGuid())
  Copy-Item -LiteralPath $root -Destination $copy -Recurse
  $copyDb=Join-Path $copy ".vestra\workspace.db"
  $copyHash=(Get-FileHash $copyDb).Hash
  $capId="Batas cadangan migrasi chat tercapai. Riwayat asli dan semua cadangan tetap utuh."
  function Healthy([string]$stage){
    Verify-ChatMarker "QA_HEALTHY_QUESTION" "QA_HELD_QUESTION" "$stage question"
    Verify-ChatMarker "QA_HEALTHY_ANSWER" "QA_HELD_ANSWER" "$stage answer"
    if((Find-Id "chat-history-read-only") -or @(Texts|Where-Object{$_ -eq $capId -or $_ -like "*QA_HELD_*"}).Count){throw "Held content or warning crossed healthy bot"}
    if(-not (Find-Id "chat-input")){throw "Healthy composer missing"}
  }
  function Held([string]$stage){
    Verify-ChatMarker "QA_HELD_QUESTION" "QA_HEALTHY_QUESTION" "$stage first"
    Verify-ChatMarker "QA_HELD_ANSWER" "QA_HEALTHY_ANSWER" "$stage second"
    Wait-Text $capId 20
    foreach($m in @("QA_HELD_SECOND_QUESTION","QA_HELD_SECOND_ANSWER")){Wait-Text $m 20}
    if(@(Texts|Where-Object{$_ -like "*QA_HEALTHY_*"}).Count){throw "Healthy content crossed held bot"}
    if(-not (Find-Id "chat-history-read-only")){throw "Held read-only control missing"}
    if((Find-Id "assistant-composer") -or (Find-Id "chat-composer-card") -or (Find-Id "chat-input")){throw "Unsafe composer exposed on locked bot"}
  }
  foreach($phase in @("open","restart")){
    Open-App assistant
    Click-Control "bot-77" "QA held secondary"
    Held "$phase held"
    Shot "retention-held-$phase"
    Click-Control "bot-0" "Vestra"
    Healthy "$phase healthy"
    Shot "retention-healthy-$phase"
    Click-Control "bot-77" "QA held secondary"
    Held "$phase held-return"
    Shot "retention-return-$phase"
    Stop-Vestra
    python check/mixed-bot-retention-fixture.py $Case verify $db
    if($LASTEXITCODE -ne 0){throw "Actual DB byte oracle failed"}
    if((Get-FileHash $copyDb).Hash -ne $copyHash){throw "Independent source backup changed"}
  }
  "EXACT_468_MIXED_BOT_RETENTION_PASS EXE SHA256 $((Get-FileHash $app).Hash)"|Tee-Object -Append proof.txt
} finally {Stop-Vestra}
