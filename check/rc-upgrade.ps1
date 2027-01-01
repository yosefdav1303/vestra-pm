param([string]$NewSetup,[string]$OldSetup)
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

function Check([string]$phase){
  python check/rc-fixture.py $script:root $phase $script:modelPort
  if($LASTEXITCODE -ne 0){throw "RC synthetic oracle failed: $phase"}
}
function Wait-Check([string]$phase,[int]$timeout=20){
  $end=(Get-Date).AddSeconds($timeout)
  do{
    $result=python check/rc-fixture.py $script:root $phase $script:modelPort 2>&1
    if($LASTEXITCODE -eq 0){$result|Tee-Object -Append proof.txt;return}
    Start-Sleep -Milliseconds 350
  }while((Get-Date) -lt $end)
  $result|Out-Host;throw "RC synthetic oracle timeout $phase"
}
function Vault([string]$phase){
  python check/rc-vault.py $phase
  if($LASTEXITCODE -ne 0){throw "Synthetic credential oracle failed $phase"}
}
function Set-Root([string]$new){
  $script:root=$new;$env:VESTRA_WORKSPACE_ROOT=$new;$script:db=Join-Path $new ".vestra\workspace.db"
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
function Enter-Prompt([string]$prompt){
  Press 600 632
  [System.Windows.Forms.SendKeys]::SendWait("^a")
  [System.Windows.Forms.Clipboard]::SetText($prompt)
  [System.Windows.Forms.SendKeys]::SendWait("^v")
  Start-Sleep -Milliseconds 300
  [System.Windows.Forms.SendKeys]::SendWait("{ENTER}")
  Start-Sleep -Milliseconds 450
}
function Verify-VaultUi([string]$label){
  Click-Control "bot-settings" "Settings"
  $found=$null
  foreach($attempt in 1..20){
    foreach($node in (Nodes)){
      try{if($node.Current.Name -eq "Saved; verify again" -and -not $node.Current.IsOffscreen -and $node.Current.BoundingRectangle.Height -gt 0){$found=$node;break}}catch{}
    }
    if($found){break}
    [W]::SetCursorPos($script:x+800,$script:y+530)|Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero);Start-Sleep -Milliseconds 400
  }
  if(-not $found){Texts|Tee-Object -FilePath event-uia.txt;throw "Actual saved credential indicator not visible"}
  Shot "rc-vault-$label"
  Vault check
}
$model=$null;$vaultSeeded=$false;$source=$root;$script:modelPort=""
try{
  foreach($folder in @("Notes","Projects","Files","Exports",".vestra")){New-Item -ItemType Directory -Force (Join-Path $root $folder)|Out-Null}
  Install-Exact $OldSetup "0.12.0-rc.1" "0.12.0.1"
  $oldHash=(Get-FileHash $app).Hash
  if($oldHash -ne "A6D295904C32717F7F81A188BC52BDC3ACC3B2FB6FC6E4E3DE1DF1E4785C1B7A"){throw "Exact old app hash mismatch"}
  Open-Home;Stop-Vestra
  # Old Home initializes core tables, while native bot tables are lazy-loaded by Assistant.
  python -c "import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.executemany('INSERT INTO settings(key,value,updated_at) VALUES(?,?,1) ON CONFLICT(key) DO UPDATE SET value=excluded.value',[('native.onboarded','1'),('native.bot_intro','1'),('native.language','en'),('notch.hidden','true')]);c.commit()" $db
  if($LASTEXITCODE -ne 0){throw "Old onboarding fixture setup failed"}
  Open-App assistant;Wait-Text "*Vestra*" 15;Stop-Vestra
  Db-Check "assert db.execute('SELECT count(*) FROM bots WHERE id=0').fetchone()[0]==1"
  $model=Start-Process python -ArgumentList "check/rc-model.py" -PassThru -RedirectStandardOutput rc-modelstdout.txt -RedirectStandardError rc-modelstderr.txt -WindowStyle Hidden
  for($i=0;$i -lt 40 -and -not(Test-Path rc-model-port.txt);$i++){Start-Sleep -Milliseconds 250}
  if($model.HasExited -or -not(Test-Path rc-model-port.txt)){throw "Synthetic model startup failed"}
  $script:modelPort=(Get-Content rc-model-port.txt -Raw).Trim()
  $tags=Invoke-RestMethod "http://127.0.0.1:$script:modelPort/api/tags" -NoProxy
  if($tags.models[0].name -ne 'rc-fake'){throw 'Wrong synthetic provider'}
  Check seed
  Vault seed;$vaultSeeded=$true
  Open-App assistant
  Verify-ChatMarker "RC_PRIVATE_OLD_MAIN_2" "RC_PRIVATE_OTHER_2" "delivered-main"
  Shot "rc-old-timeline"
  Click-Control "bot-77" "RC synthetic secondary"
  Verify-ChatMarker "RC_PRIVATE_OTHER_2" "RC_PRIVATE_OLD_MAIN_2" "delivered-secondary"
  Shot "rc-old-secondary"
  Click-Control "bot-0" "Vestra"
  Verify-ChatMarker "RC_PRIVATE_OLD_MAIN_2" "RC_PRIVATE_OTHER_2" "delivered-main-return"
  Verify-VaultUi old
  Stop-Vestra;Check before
  $preUpgradeBackup=Join-Path $env:RUNNER_TEMP ("vestra-rc1-preupgrade-copy-"+[guid]::NewGuid())
  Copy-Item -LiteralPath $root -Destination $preUpgradeBackup -Recurse
  Set-Root $preUpgradeBackup;Check after;Set-Root $source
  "Exact pre-upgrade disposable workspace copy verified"|Tee-Object -Append proof.txt
  Install-Exact $NewSetup "0.12.0-rc.1" "0.12.0.1"
  if((Get-FileHash $app).Hash -eq $oldHash){throw "RC did not replace executable"}
  if((Get-FileHash $app).Hash -ne "1EC9BB5AEF31EC9B926382DE1A0CB40203C99D4B1D9CFB512BACA5F503EFBB3B"){throw "Exact fixed RC app hash mismatch"}
  Open-App assistant;Verify-ChatMarker "RC_PRIVATE_OLD_MAIN_2" "RC_PRIVATE_OTHER_2" "integrated-main"
  Check after;Shot "rc-upgraded-timeline"
  Verify-VaultUi rc
  Stop-Vestra;Open-App assistant
  Click-Control "bot-77" "RC synthetic secondary"
  Verify-ChatMarker "RC_PRIVATE_OTHER_2" "RC_PRIVATE_OLD_MAIN_2" "integrated-secondary"
  Check secondary;Shot "rc-secondary-timeline"
  $mainButton=Find-Id "bot-0"
  if(-not $mainButton){throw "Exact main bot control missing"}
  "Actual main bot target id $($mainButton.Current.AutomationId) name $($mainButton.Current.Name) bounds $($mainButton.Current.BoundingRectangle)"|Tee-Object -Append proof.txt
  Click-El $mainButton
  # Assert actual active chat before sending. A UIA coordinate click alone never proves selection.
  $visibleMain=$false
  foreach($attempt in 1..10){
    $names=@(Texts)
    if(@($names|Where-Object{$_ -eq "RC_PRIVATE_OLD_MAIN_2"}).Count -ge 1 -and @($names|Where-Object{$_ -eq "RC_PRIVATE_OTHER_2"}).Count -eq 0){$visibleMain=$true;break}
    Start-Sleep -Milliseconds 300
  }
  Shot "rc-switch-main-observed"
  if(-not $visibleMain){
    "Physical bot-0 click did not prove main active; no model request sent"|Tee-Object -Append proof.txt
    throw "Actual physical switch to main not proven"
  }else{"Physical selection confirmed active main timeline and absence of secondary"|Tee-Object -Append proof.txt}
  Check secondary;Shot "rc-active-main-before-new-prompt"
  Enter-Prompt "Tell me one fact about birds"
  $end=(Get-Date).AddSeconds(15)
  do{if(Test-Path rc-model-wire.jsonl){break};Start-Sleep -Milliseconds 150}while((Get-Date) -lt $end)
  if(-not(Test-Path rc-model-wire.jsonl)){throw "Actual first model request not observed"}
  Enter-Prompt "Tell me one fact about fish"
  Wait-Check queue-wait 15
  # Enqueue's target() persists the in-flight turn; before enqueue it lives in memory.
  # Capture durable first-current-turn provenance now, while the provider is still held.
  Db-Check "keys=['native.chats','native.chats.bot.77']; p='Tell me one fact about birds'; print('Actual current prompt by bot key:',[(k,any(t==[True,p] for ch in json.loads(db.execute('SELECT value FROM settings WHERE key=?',(k,)).fetchone()[0])['chats'] for t in ch['turns'])) for k in keys]); assert any(t==[True,p] for ch in json.loads(db.execute('SELECT value FROM settings WHERE key=?',(keys[0],)).fetchone()[0])['chats'] for t in ch['turns']); assert not any(t==[True,p] for ch in json.loads(db.execute('SELECT value FROM settings WHERE key=?',(keys[1],)).fetchone()[0])['chats'] for t in ch['turns'])"
  Shot "rc-actual-queue"
  New-Item -ItemType File rc-release-first.txt|Out-Null
  Wait-Check queue-done 30;Shot "rc-actual-completed"
  Stop-Vestra;Open-App assistant;Check restart
  Verify-ChatMarker "RC_PRIVATE_OLD_MAIN_2" "RC_PRIVATE_OTHER_2" "restarted-main"
  Click-Control "bot-77" "RC synthetic secondary"
  Verify-ChatMarker "RC_PRIVATE_OTHER_2" "RC_PRIVATE_OLD_MAIN_2" "restarted-secondary"
  Check restart
  Stop-Vestra;Open-App settings
  Click-Control "set-nav-7" "Updates"
  Wait-Text "*0.12.0-rc.1*" 20
  Wait-Text "*Release candidate for testing. Updates are disabled*" 20
  if((Find-Id "set-update-check") -or (Find-Id "update-releases")){throw "RC update control unexpectedly present"}
  Shot "rc-updates-disabled"
  Stop-Vestra;Open-Home;Click-Name "Notes";Wait-Text "*RC synthetic preserved note*" 20;Shot "rc-note"
  Stop-Vestra;Open-Home;Click-Name "Tasks";Wait-Text "*RC synthetic preserved task*" 20;Shot "rc-task"
  Check source-snapshot
  Click-Control "Settings" "Settings"
  Click-Control "set-nav-5" "Backup & restore"
  Click-Control "set-backup-now" "Back up now"
  Click-Control "set-backup-advanced" "Advanced restore, import, and recovery"
  $old=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-")}|ForEach-Object{$_.FullName})
  Click-Control "set-point-restore-0" "Restore"
  $restored=$null
  foreach($i in 1..30){
    $new=@(Get-ChildItem -LiteralPath $source -Directory|Where-Object{$_.Name.StartsWith("Restored-") -and $_.FullName -notin $old}|ForEach-Object{$_.FullName})
    if($new.Count -eq 1){$restored=$new[0];break};Start-Sleep -Milliseconds 500
  }
  if(-not $restored){throw "Actual Settings backup/restore did not create new root"}
  Shot "rc-settings-restored"
  Check source-unchanged;Stop-Vestra
  Set-Root $restored;Open-Home;Check restored;Vault check
  Shot "rc-restored-home"
  Stop-Vestra;Set-Root $source;Check source-unchanged
  "EXACT_DELIVERED_RC1_TO_462_SAME_VERSION_PASS actual delivered RC1 install/open/upgrade, both old chat histories and archived metadata, Notes/version/Tasks/project/settings/assets, original local SKILL.md hashes, and fresh-root canonical approved managed v2 plus deliberate unmanaged exclusion, encrypted Windows Credential Manager fixture retained and absent from workspace, two physical ordered prompts no historical private data, restart, actual RC Updates disabled, actual Settings backup/restore into fresh root, original unchanged"|Tee-Object -Append proof.txt
}finally{
  Stop-Vestra
  if($model -and -not $model.HasExited){Stop-Process -Id $model.Id -Force}
  if(Test-Path rc-model-classification.jsonl){Get-Content rc-model-classification.jsonl|Tee-Object -Append proof.txt}
  if(Test-Path rc-model-error.txt){Get-Content rc-model-error.txt|Tee-Object -Append proof.txt}
  if($vaultSeeded){Vault cleanup}
}
