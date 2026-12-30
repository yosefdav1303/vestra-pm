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
function Ask([string]$words) {
  $script:askCount++
  $all=Dump-Controls ("before-input-"+$script:askCount)
  $edits=@($all | Where-Object { -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 70 -and
    ($_.Current.AutomationId -eq "chat-input" -or $_.Current.Name -like "Ask a follow-up*" -or $_.Current.Name -like "Write work for*") })
  if ($edits.Count -eq 0) {
    $edits=@($all | Where-Object { -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 100 -and
        $_.Current.ControlType.ProgrammaticName -eq "ControlType.Edit" } | Sort-Object { $_.Current.BoundingRectangle.Width } -Descending)
  }
  if ($edits.Count -gt 0) { Click-Rect $edits[0].Current.BoundingRectangle }
  else {
    $sendBefore=@($all | Where-Object { -not $_.Current.IsOffscreen -and $_.Current.Name -eq "Send" -and $_.Current.BoundingRectangle.Width -gt 8 })
    if ($sendBefore.Count -gt 0) {
      $r=$sendBefore[0].Current.BoundingRectangle
      Press ([int]($r.X-180-$script:x)) ([int]($r.Y+$r.Height/2-$script:y))
    } else { throw "no real composer/edit or Send control" }
  }
  [System.Windows.Forms.SendKeys]::SendWait($words); Start-Sleep -Milliseconds 600
  Shot ("skill-input-"+$script:askCount)
  $all=Dump-Controls ("after-input-"+$script:askCount)
  $send=@($all | Where-Object { -not $_.Current.IsOffscreen -and $_.Current.Name -eq "Send" -and $_.Current.BoundingRectangle.Width -gt 8 })
  if ($send.Count -eq 0) { throw "no visible Send button after typing" }
  Click-Rect $send[0].Current.BoundingRectangle
  Start-Sleep -Seconds 3
}

function Wait-Turn([string]$needle, [int]$most) {
  $from = Get-Date
  while (((Get-Date) - $from).TotalSeconds -lt $most) {
    [int]$found = python -c "import json,sqlite3,sys; rows=sqlite3.connect(sys.argv[1]).execute('SELECT value FROM settings WHERE key=? OR key LIKE ?',('native.chats','native.chats.bot.%')).fetchall(); print(int(any(not mine and sys.argv[2] in words for (raw,) in rows for c in json.loads(raw).get('chats',[]) for mine,words in c['turns'])))" $db $needle
    if ($found -eq 1) { Start-Sleep -Seconds 3; return }
    Start-Sleep -Seconds 2
  }
  Shot "skill-timeout"; Dump-Controls "timeout" | Out-Null; throw "Timed out waiting for synthetic reply: $needle"
}


function Check([string]$phase) {
  python check/skill-safety.py $db $phase
  if ($LASTEXITCODE -ne 0) { throw "skill assertion failed: $phase" }
}
function Talk([string]$words,[string]$reply) {
  Ask $words
  Wait-Turn $reply 60
}

Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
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
function Create-Bot([string]$name) {
  Press-Name "Add bot"
  # The real Add Bot panel focuses its Bot name input.
  [System.Windows.Forms.SendKeys]::SendWait($name)
  Start-Sleep -Milliseconds 600
  Press-Name ("Create "+$name)
  Start-Sleep -Seconds 3
}

$env:VESTRA_LANG="en"
Install $Setup
Start-Process $app; Start-Sleep -Seconds 12; Stop-Vestra
Check "seed"
$model=Start-Process python -ArgumentList "check/skill-model.py" -PassThru -RedirectStandardOutput skill-model.txt -RedirectStandardError skill-model-errors.txt -WindowStyle Hidden
try {
  Start-Sleep -Seconds 2
  Open "assistant"; Shot "skill-start"
  Talk "/valid qa" "QA VALID RESPONSE"
  Talk "/bad qa" "QA BAD RESPONSE"
  Talk "/alias qa" "QA ALIAS RESPONSE"
  Check "paths"; Shot "skill-paths"
  Talk "Summarize vendor meeting" "QA EXPLICIT DRAFT"
  Talk "always use exactly 3 bullets" "QA EXPLICIT FIX C"
  Check "explicit_pending"; Shot "skill-explicit-pending"
  function Click-Named([string]$pattern) {
    $all=Dump-Controls ("click-"+($pattern -replace '[^a-zA-Z0-9]','-'))
    $found=@($all | Where-Object { $_.Current.Name -match $pattern -and $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button -and -not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Height -gt 8 })
    if($found.Count -eq 0) { return $false }
    Click-Rect $found[0].Current.BoundingRectangle
    return $true
  }
  if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){
    if(-not (Click-Named "^(About Vestra|Tentang Vestra|About this bot|Tentang bot ini|Show bot panel|Hide bot panel)$")){ throw "About this bot panel button not found" }
    if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){throw "Bot settings button not found"}
  }
  $shown=$false
  foreach($i in 1..8){
    $all=Dump-Controls "reviewer-profile-$i"
    Shot "skill-reviewer-profile-$i"
    if(Select-String -Path "skill-controls-reviewer-profile-$i.txt" -Pattern "Independent skill reviewer|Peninjau skill independen" -Quiet) {
      if(Select-String -Path "skill-controls-reviewer-profile-$i.txt" -Pattern "Choose a distinct authorized reviewer before testing|Pilih model peninjau berbeda yang diizinkan sebelum menguji" -Quiet){$shown=$true;break}
    }
    [W]::SetCursorPos($script:x+840,$script:y+500) | Out-Null
    [W]::mouse_event(0x800,0,0,[uint32]4294966936,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 700
  }
  if(-not $shown){throw "reviewer consent gate not visible in actual profile UI"}
  Stop-Vestra; Open "assistant"; Check "explicit_restart"
  Stop-Vestra; Check "manual"; Open "assistant"
  Talk "Write a poem about rain" "QA AUTO DRAFT A"
  Talk "use short lines instead" "QA AUTO FIX A"
  Talk "Write a poem about the sea" "QA AUTO DRAFT B"
  Talk "use plain words, never rhymes" "QA AUTO FIX B"
  Check "ask_wait"; Shot "skill-ask-two"
  Ask "yes please"; Start-Sleep -Seconds 8; Check "ask_approved"; Shot "skill-approved"
  Check "canonical_initial"; Shot "skill-canonical-initial"
  Check "disk_edit"
  Talk "Write a poem about rain after disk edit" "QA CANONICAL DISK EDIT RESPONSE"
  Check "disk_verify"; Shot "skill-canonical-edit"
  Check "sensitive_edit"
  Talk "Write a poem about the sea after sensitive edit" "QA CANONICAL SENSITIVE RESPONSE"
  Check "sensitive_verify"; Shot "skill-canonical-rejected"
  Check "restore_approved"
  Stop-Vestra; Open "assistant"; Check "canonical_restart"
  Talk "Write a poem about winter after restart" "QA CANONICAL RESTART RESPONSE"
  Check "canonical_final"; Shot "skill-canonical-restart"
  # Exact sensitive metadata through the actual editor and actual Notch controls.
  Check "permission_before"
  function Scroll-Skill([bool]$up=$false) {
    [W]::SetCursorPos($script:x+840,$script:y+500)|Out-Null
    $delta=if($up){[uint32]360}else{[uint32]4294966936}
    [W]::mouse_event(0x800,0,0,$delta,[UIntPtr]::Zero)
    Start-Sleep -Milliseconds 700
  }
  function Press-SkillControl([string]$key,[string]$name) {
    foreach($i in 1..14){
      $all=Dump-Controls ("skill-control-"+$key+"-"+$i)
      $found=@($all|Where-Object{$_.Current.AutomationId -eq $key -or ($_.Current.Name -eq $name -and $_.Current.ControlType.ProgrammaticName -eq "ControlType.Button")})
      if($found.Count -gt 0){
        $box=$found[0].Current.BoundingRectangle
        $cy=$box.Y+$box.Height/2-$script:y
        $limit=if($key -match '^bot-skill-[0-9]+
      }else{Scroll-Skill}
    }
    Shot ("skill-control-missing-"+$key)
    throw ("actual skill editor control missing: "+$key)
  }
  function Open-SkillProfile {
    if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){
      if(-not (Click-Named "^(About Vestra|Tentang Vestra|About this bot|Tentang bot ini|Show bot panel|Hide bot panel)$")){throw "skill profile control missing"}
      if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){throw "Bot settings unavailable"}
    }
    $id=python -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_skills WHERE bot=0 AND active IS NOT NULL').fetchone()[0])" $db
    if ($LASTEXITCODE -ne 0 -or -not $id){throw "could not identify exact synthetic approved skill"}
    Press-SkillControl ("bot-skill-"+$id) ("Skill:"+$id)
    $detail=Dump-Controls "actual-skill-detail"
    if(-not @($detail|Where-Object{$_.Current.AutomationId -eq "bot-skill-back"}).Count){throw "actual skill detail did not open"}
  }
  function Stage-Permission([string]$word) {
    $path=python -c "import sqlite3,pathlib,sys; p=pathlib.Path(sys.argv[1]); i=sqlite3.connect(p).execute('SELECT id FROM bot_skills WHERE bot=0 AND active IS NOT NULL').fetchone()[0]; print(p.parent.parent/'bots'/'0'/'skills'/('vestra-managed-'+str(i))/'SKILL.md')" $db
    $raw=[IO.File]::ReadAllText($path)
    if(-not $raw.Contains("permissions: []")){throw "approved raw has unexpected declaration"}
    $draft=$raw.Replace("permissions: []",("permissions: ["+$word+"]"))
    Press-SkillControl "bot-skill-edit" "Edit Markdown"
    # Change only the exact permission line in the real focused Markdown editor;
    # do not normalize the rest through the Windows clipboard.
    $editor=Dump-Controls "permission-editor-$word"
    if(-not @($editor|Where-Object{$_.Current.AutomationId -eq "bot-skill-markdown"}).Count){throw "actual Markdown editor missing"}
    Set-Clipboard -Value ("permissions: ["+$word+"]")
    [System.Windows.Forms.SendKeys]::SendWait("^{HOME}{DOWN 4}{HOME}+{END}")
    [System.Windows.Forms.SendKeys]::SendWait("^v")
    Start-Sleep -Milliseconds 850
    Shot ("skill-permission-edit-"+$word); Dump-Controls ("permission-edit-"+$word)|Out-Null
    Press-SkillControl "bot-skill-markdown-save" "Save"
    Start-Sleep -Seconds 4
    Check ("permission_pending_"+$word)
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
  Open-SkillProfile
  Stage-Permission "delete"
  Notch-Decision "Reject" "notch-skill-permission-reject"
  Check "permission_rejected"
  Place
  Stage-Permission "send"
  Notch-Decision "Accept" "notch-skill-permission-accept"
  Check "permission_accepted"
  Stop-Vestra;Open "assistant"
  Check "permission_restart"
  Talk "Write a poem about clouds after permission declaration" "QA SENSITIVE HOST RESPONSE"
  Check "permission_host_gate"
  Shot "skill-permission-restart"
  Create-Bot "Former owner"; Check "former_created"; Shot "skill-former"
  Talk "/orphan qa former" "QA FORMER ORPHAN RESPONSE"
  Talk "/owner-only qa former" "QA FORMER OWNER RESPONSE"
  Check "former_read"
  Right-Name "Former owner"
  Press-Name "Delete bot"
  Press-Name "Delete bot"
  Start-Sleep -Seconds 3; Check "former_deleted"; Shot "skill-deleted"
  Create-Bot "New owner"; Shot "skill-new-owner"
  Talk "/owner-only qa fresh" "QA NEW OWNER RESPONSE"
  Check "new_owner"; Shot "skill-identity"
  Write-Host "INSTALLED_REVIEWED_SKILL_UAT_PASS"
} finally {
  Stop-Vestra
  if (!$model.HasExited) { Stop-Process -Id $model.Id -Force }
}
){540}else{660}
        Write-Host "Skill control $key observed rect=$box relative center=$cy limit=$limit"
        if($box.Width -gt 8 -and $cy -gt 75 -and $cy -lt $limit){
          Click-Rect $box
          return
        }
        Scroll-Skill ($box.Width -gt 8 -and $cy -lt 75)
      }else{Scroll-Skill}
    }
    Shot ("skill-control-missing-"+$key)
    throw ("actual skill editor control missing: "+$key)
  }
  function Open-SkillProfile {
    if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){
      if(-not (Click-Named "^(About Vestra|Tentang Vestra|About this bot|Tentang bot ini|Show bot panel|Hide bot panel)$")){throw "skill profile control missing"}
      if(-not (Click-Named "^(Bot settings|Pengaturan bot)$")){throw "Bot settings unavailable"}
    }
    $id=python -c "import sqlite3,sys; print(sqlite3.connect(sys.argv[1]).execute('SELECT id FROM bot_skills WHERE bot=0 AND active IS NOT NULL').fetchone()[0])" $db
    if ($LASTEXITCODE -ne 0 -or -not $id){throw "could not identify exact synthetic approved skill"}
    Press-SkillControl ("bot-skill-"+$id) ("Skill:"+$id)
    $detail=Dump-Controls "actual-skill-detail"
    if(-not @($detail|Where-Object{$_.Current.AutomationId -eq "bot-skill-back"}).Count){throw "actual skill detail did not open"}
  }
  function Stage-Permission([string]$word) {
    $path=python -c "import sqlite3,pathlib,sys; p=pathlib.Path(sys.argv[1]); i=sqlite3.connect(p).execute('SELECT id FROM bot_skills WHERE bot=0 AND active IS NOT NULL').fetchone()[0]; print(p.parent.parent/'bots'/'0'/'skills'/('vestra-managed-'+str(i))/'SKILL.md')" $db
    $raw=[IO.File]::ReadAllText($path)
    if(-not $raw.Contains("permissions: []")){throw "approved raw has unexpected declaration"}
    $draft=$raw.Replace("permissions: []",("permissions: ["+$word+"]"))
    Press-SkillControl "bot-skill-edit" "Edit Markdown"
    # Change only the exact permission line in the real focused Markdown editor;
    # do not normalize the rest through the Windows clipboard.
    $editor=Dump-Controls "permission-editor-$word"
    if(-not @($editor|Where-Object{$_.Current.AutomationId -eq "bot-skill-markdown"}).Count){throw "actual Markdown editor missing"}
    Set-Clipboard -Value ("permissions: ["+$word+"]")
    [System.Windows.Forms.SendKeys]::SendWait("^{HOME}{DOWN 4}{HOME}+{END}")
    [System.Windows.Forms.SendKeys]::SendWait("^v")
    Start-Sleep -Milliseconds 850
    Shot ("skill-permission-edit-"+$word); Dump-Controls ("permission-edit-"+$word)|Out-Null
    Press-SkillControl "bot-skill-markdown-save" "Save"
    Start-Sleep -Seconds 4
    Check ("permission_pending_"+$word)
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
  Open-SkillProfile
  Stage-Permission "delete"
  Notch-Decision "Reject" "notch-skill-permission-reject"
  Check "permission_rejected"
  Place
  Stage-Permission "send"
  Notch-Decision "Accept" "notch-skill-permission-accept"
  Check "permission_accepted"
  Stop-Vestra;Open "assistant"
  Check "permission_restart"
  Talk "Write a poem about clouds after permission declaration" "QA SENSITIVE HOST RESPONSE"
  Check "permission_host_gate"
  Shot "skill-permission-restart"
  Create-Bot "Former owner"; Check "former_created"; Shot "skill-former"
  Talk "/orphan qa former" "QA FORMER ORPHAN RESPONSE"
  Talk "/owner-only qa former" "QA FORMER OWNER RESPONSE"
  Check "former_read"
  Right-Name "Former owner"
  Press-Name "Delete bot"
  Press-Name "Delete bot"
  Start-Sleep -Seconds 3; Check "former_deleted"; Shot "skill-deleted"
  Create-Bot "New owner"; Shot "skill-new-owner"
  Talk "/owner-only qa fresh" "QA NEW OWNER RESPONSE"
  Check "new_owner"; Shot "skill-identity"
  Write-Host "INSTALLED_REVIEWED_SKILL_UAT_PASS"
} finally {
  Stop-Vestra
  if (!$model.HasExited) { Stop-Process -Id $model.Id -Force }
}
