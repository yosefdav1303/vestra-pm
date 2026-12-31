# Exact installed Windows synthetic receipt OCR UAT. Never a user workspace or real document.
$ErrorActionPreference='Stop'
if(-not $env:GITHUB_ACTIONS){throw 'Synthetic fixture restricted to GitHub Actions'}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms,System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices; using System.Text; using System.Collections.Generic; public static class ReceiptPointer {
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x,int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags,uint dx,uint dy,uint data,UIntPtr extra);
private delegate bool InspectWindow(IntPtr hwnd,IntPtr data);
[DllImport("user32.dll")] private static extern bool EnumWindows(InspectWindow inspect,IntPtr data);
[DllImport("user32.dll")] private static extern bool IsWindowVisible(IntPtr hwnd);
[DllImport("user32.dll")] private static extern bool GetWindowRect(IntPtr hwnd,out Rect rect);
[DllImport("user32.dll")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd,out uint pid);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd,int cmd);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hwnd);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] private static extern IntPtr GetWindow(IntPtr hwnd,uint command);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd,StringBuilder name,int max);
[DllImport("user32.dll",CharSet=CharSet.Unicode)] private static extern int GetWindowText(IntPtr hwnd,StringBuilder name,int max);
[DllImport("user32.dll")] private static extern bool EnumChildWindows(IntPtr parent,InspectWindow inspect,IntPtr data);
[DllImport("user32.dll")] private static extern int GetDlgCtrlID(IntPtr hwnd);
[DllImport("user32.dll")] private static extern IntPtr GetParent(IntPtr hwnd);
[DllImport("user32.dll")] private static extern bool IsChild(IntPtr parent,IntPtr child);
[DllImport("user32.dll")] private static extern bool GetGUIThreadInfo(uint thread,ref GuiThreadInfo info);
[DllImport("user32.dll",CharSet=CharSet.Unicode,SetLastError=true)] private static extern IntPtr SendMessageTimeout(IntPtr hwnd,uint message,UIntPtr wparam,StringBuilder text,uint flags,uint timeout,out UIntPtr result);
[StructLayout(LayoutKind.Sequential)] private struct GuiThreadInfo {public uint size,flags;public IntPtr active,focus,capture,menuOwner,moveSize,caret;public Rect caretRect;}
private static bool InFilename(IntPtr w,IntPtr dialog){for(int n=0;n<12&&w!=IntPtr.Zero&&w!=dialog;n++,w=GetParent(w))if(GetDlgCtrlID(w)==1148)return true;return false;}
public static IntPtr FilenameEdit(uint pid,IntPtr dialog){List<IntPtr> found=new List<IntPtr>();EnumChildWindows(dialog,(w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);if(actual==pid&&IsWindowVisible(w)&&ClassOf(w)=="Edit"&&InFilename(w,dialog))found.Add(w);return true;},IntPtr.Zero);return found.Count==1?found[0]:IntPtr.Zero;}
public static IntPtr OpenButton(uint pid,IntPtr dialog){List<IntPtr> found=new List<IntPtr>();EnumChildWindows(dialog,(w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);if(actual==pid&&IsWindowVisible(w)&&ClassOf(w)=="Button"&&GetDlgCtrlID(w)==1)found.Add(w);return true;},IntPtr.Zero);return found.Count==1?found[0]:IntPtr.Zero;}
public static bool NativeHit(uint pid,IntPtr dialog,IntPtr control){uint actual;GetWindowThreadProcessId(control,out actual);Rect r;if(control==IntPtr.Zero||actual!=pid||!IsChild(dialog,control)||!IsWindowVisible(control)||!GetWindowRect(control,out r)||r.right-r.left<4||r.bottom-r.top<4)return false;int x=(r.left+r.right)/2,y=(r.top+r.bottom)/2;SetCursorPos(x,y);IntPtr hit=WindowFromPoint(new Point{x=x,y=y});if(hit!=control&&!IsChild(control,hit))return false;return PidAt(x,y)==pid;}
public static bool ExactFocus(uint pid,IntPtr dialog,IntPtr edit){uint actual;uint thread=GetWindowThreadProcessId(dialog,out actual);GuiThreadInfo info=new GuiThreadInfo();info.size=(uint)Marshal.SizeOf<GuiThreadInfo>();return actual==pid&&GetForegroundWindow()==dialog&&GetGUIThreadInfo(thread,ref info)&&(info.focus==edit||IsChild(edit,info.focus));}
public static string ExactFilename(uint pid,IntPtr dialog,IntPtr edit){if(!ExactFocus(pid,dialog,edit)||FilenameEdit(pid,dialog)!=edit)return null;StringBuilder b=new StringBuilder(2048);UIntPtr chars;IntPtr ok=SendMessageTimeout(edit,0x000D,new UIntPtr(2048u),b,0x0002,1000,out chars);return ok!=IntPtr.Zero&&chars.ToUInt64()<2048?b.ToString():null;}
public static string[] DescribeChildren(uint pid,IntPtr dialog){List<string> rows=new List<string>();EnumChildWindows(dialog,(w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;if(actual==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r))rows.Add(string.Format("hwnd={0} parent={1} class={2} id={3} rect={4},{5},{6},{7}",w,GetParent(w),ClassOf(w),GetDlgCtrlID(w),r.left,r.top,r.right,r.bottom));return true;},IntPtr.Zero);return rows.ToArray();}
private static string ClassOf(IntPtr w){StringBuilder b=new StringBuilder(256);GetClassName(w,b,b.Capacity);return b.ToString();}
private static string TitleOf(IntPtr w){StringBuilder b=new StringBuilder(512);GetWindowText(w,b,b.Capacity);return b.ToString();}
private static bool OwnedBy(IntPtr w,IntPtr main){for(int n=0;n<8;n++){w=GetWindow(w,4);if(w==main)return true;if(w==IntPtr.Zero)return false;}return false;}
public static IntPtr OpenDialog(uint pid,IntPtr main){List<IntPtr> found=new List<IntPtr>();EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);if(actual==pid&&w!=main&&IsWindowVisible(w)&&OwnedBy(w,main)&&ClassOf(w)=="#32770")found.Add(w);return true;},IntPtr.Zero);return found.Count==1?found[0]:IntPtr.Zero;}
public static string[] DescribeOwnWindows(uint pid){List<string> rows=new List<string>();IntPtr foreground=GetForegroundWindow();EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;if(actual==pid&&GetWindowRect(w,out r))rows.Add(string.Format("hwnd={0} owner={1} class={2} title={3} visible={4} foreground={5} rect={6},{7},{8},{9}",w,GetWindow(w,4),ClassOf(w),TitleOf(w),IsWindowVisible(w),w==foreground,r.left,r.top,r.right,r.bottom));return true;},IntPtr.Zero);return rows.ToArray();}

[StructLayout(LayoutKind.Sequential)] private struct Rect {public int left,top,right,bottom;}
[StructLayout(LayoutKind.Sequential)] private struct Point {public int x,y;}
[DllImport("user32.dll")] private static extern IntPtr WindowFromPoint(Point p);
public static uint PidAt(int x,int y){uint pid;GetWindowThreadProcessId(WindowFromPoint(new Point{x=x,y=y}),out pid);return pid;}
public static IntPtr Main(uint pid){IntPtr found=IntPtr.Zero;long largest=0;EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;if(actual==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)){int wide=r.right-r.left,tall=r.bottom-r.top;long area=(long)wide*tall;if(wide>=350&&tall>=250&&area>largest){found=w;largest=area;}}return true;},IntPtr.Zero);return found;}
public static IntPtr Notch(uint pid,int center){IntPtr main=Main(pid),found=IntPtr.Zero;EnumWindows((w,d)=>{uint actual;GetWindowThreadProcessId(w,out actual);Rect r;if(w!=main&&actual==pid&&IsWindowVisible(w)&&GetWindowRect(w,out r)&&r.top==0&&r.bottom>0&&r.left<=center&&center<r.right){found=w;return false;}return true;},IntPtr.Zero);return found;}
}
"@

$base=Join-Path $env:RUNNER_TEMP ('vestra-receipt-ocr-'+[guid]::NewGuid().ToString('N'));$root=Join-Path $base 'workspace';$installed=Join-Path $base 'installed';$out=Join-Path $PWD 'receipt-ocr-shots';$old=$env:VESTRA_WORKSPACE_ROOT;$env:VESTRA_WORKSPACE_ROOT=$root;$script:proc=$null
function Stop-Vestra {if($script:proc -and -not $script:proc.HasExited){Stop-Process -Id $script:proc.Id;$script:proc.WaitForExit()};$script:proc=$null}
function Start-Vestra([string]$argument){$script:proc=Start-Process (Join-Path $installed 'Vestra.exe') -ArgumentList $argument -PassThru;Start-Sleep -Seconds 12;if($script:proc.HasExited){throw 'Exact installed app exited'}}
function Get-Window([bool]$notch){$until=(Get-Date).AddSeconds(20);$screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;do{$handle=if($notch){[ReceiptPointer]::Notch([uint32]$script:proc.Id,[int]($screen.X+$screen.Width/2))}else{[ReceiptPointer]::Main([uint32]$script:proc.Id)};if($handle -ne [IntPtr]::Zero){return [System.Windows.Automation.AutomationElement]::FromHandle($handle)};Start-Sleep -Milliseconds 200}while((Get-Date)-lt $until);throw "Exact visible window missing (Notch=$notch)"}
function Find-Named([string]$name,[bool]$notch=$false){$window=Get-Window $notch;$condition=[System.Windows.Automation.PropertyCondition]::new([System.Windows.Automation.AutomationElement]::NameProperty,$name);@($window.FindAll([System.Windows.Automation.TreeScope]::Descendants,$condition)|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.BoundingRectangle.Width -gt 1 -and $_.Current.BoundingRectangle.Height -gt 1})}
function Wait-Named([string]$name,[bool]$notch=$false){$until=(Get-Date).AddSeconds(15);do{$found=@(Find-Named $name $notch);if($found.Count){return $found};Start-Sleep -Milliseconds 250}while((Get-Date)-lt $until);@()}
function Click-Element($element){if(!$element){throw 'Visible control missing'};$rect=$element.Current.BoundingRectangle;$x=[int]($rect.X+$rect.Width/2);$y=[int]($rect.Y+$rect.Height/2);if(![System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Contains($x,$y)){throw 'Control outside screen'};[ReceiptPointer]::SetCursorPos($x,$y)|Out-Null;Start-Sleep -Milliseconds 250;if([ReceiptPointer]::PidAt($x,$y) -ne [uint32]$script:proc.Id){throw 'Control obscured by another process'};[ReceiptPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 100;[ReceiptPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Seconds 1}
function Snapshot([string]$name,[bool]$notch=$false){$screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$bmp=[System.Drawing.Bitmap]::new($screen.Width,$screen.Height);$g=[System.Drawing.Graphics]::FromImage($bmp);try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bmp.Save((Join-Path $out "$name.png"))}finally{$g.Dispose();$bmp.Dispose()};$window=Get-Window $notch;$nodes=@($window.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition)|ForEach-Object{try{[ordered]@{name=$_.Current.Name;type=$_.Current.ControlType.ProgrammaticName;offscreen=$_.Current.IsOffscreen;rect=$_.Current.BoundingRectangle.ToString()}}catch{}});[ordered]@{pid=$script:proc.Id;window=$window.Current.BoundingRectangle.ToString();nodes=$nodes}|ConvertTo-Json -Depth 5|Set-Content (Join-Path $out "$name-ui.json") -Encoding utf8;return $nodes}

function Click-Named([string]$name){$button=@(Wait-Named $name|Where-Object{$_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button});if(!$button.Count){$null=Snapshot 'control-missing';throw "Visible button missing: $name"};Click-Element $button[0]}
function Make-Receipt([string]$path,[string[]]$lines,[single]$angle=0,[bool]$damaged=$false){$bmp=[Drawing.Bitmap]::new(800,510);$g=[Drawing.Graphics]::FromImage($bmp);$font=[Drawing.Font]::new('Consolas',26,[Drawing.FontStyle]::Regular,[Drawing.GraphicsUnit]::Pixel);try{$g.Clear([Drawing.Color]::White);$g.TextRenderingHint=[Drawing.Text.TextRenderingHint]::AntiAliasGridFit;$g.TranslateTransform(400,255);$g.RotateTransform($angle);$g.TranslateTransform(-400,-255);$y=55;foreach($line in $lines){$g.DrawString($line,$font,[Drawing.Brushes]::Black,45,$y);$y+=64};if($damaged){$g.FillRectangle([Drawing.Brushes]::White,270,180,180,40)};$bmp.Save($path,[Drawing.Imaging.ImageFormat]::Png)}finally{$font.Dispose();$g.Dispose();$bmp.Dispose()}}
function Pick-Image([string]$path){
    $main=[ReceiptPointer]::Main([uint32]$script:proc.Id)
    if($main -eq [IntPtr]::Zero){throw 'Exact visible app missing before file chooser'}
    Click-Named 'Choose image'
    $phase='dialog-'+[IO.Path]::GetFileNameWithoutExtension($path)+'-'+[guid]::NewGuid().ToString('N').Substring(0,8)
    $screen=[System.Windows.Forms.Screen]::PrimaryScreen.Bounds;$bmp=[System.Drawing.Bitmap]::new($screen.Width,$screen.Height);$g=[System.Drawing.Graphics]::FromImage($bmp)
    try{$g.CopyFromScreen($screen.Location,[System.Drawing.Point]::Empty,$screen.Size);$bmp.Save((Join-Path $out "$phase-immediate.png"))}finally{$g.Dispose();$bmp.Dispose()}
    $until=(Get-Date).AddSeconds(20);$handle=[IntPtr]::Zero
    do{$handle=[ReceiptPointer]::OpenDialog([uint32]$script:proc.Id,$main);if($handle -eq [IntPtr]::Zero){Start-Sleep -Milliseconds 150}}while($handle -eq [IntPtr]::Zero -and (Get-Date)-lt $until)
    # Record actual screen and HWND ownership after the physical press, even if UIA cannot find a dialog.
    $null=Snapshot $phase
    [ReceiptPointer]::DescribeOwnWindows([uint32]$script:proc.Id)|Set-Content (Join-Path $out "$phase-windows.txt") -Encoding utf8
    if($handle -eq [IntPtr]::Zero){throw 'Actual same-process owned native Open dialog not observed; see UI/Win32 evidence'}
    $dialog=[System.Windows.Automation.AutomationElement]::FromHandle($handle)
    $nodes=@($dialog.FindAll([System.Windows.Automation.TreeScope]::Descendants,[System.Windows.Automation.Condition]::TrueCondition))
    $nodes|ForEach-Object{try{[ordered]@{name=$_.Current.Name;id=$_.Current.AutomationId;type=$_.Current.ControlType.ProgrammaticName;offscreen=$_.Current.IsOffscreen;rect=$_.Current.BoundingRectangle.ToString()}}catch{}}|ConvertTo-Json -Depth 4|Set-Content (Join-Path $out "$phase-dialog-uia.json") -Encoding utf8
    # Actual Shell Common Item Dialog on this runner exposes these Windows controls as
    # UIA Pane (not Edit/Button). Verify its observed label/IDs and native child classes.
    [ReceiptPointer]::DescribeChildren([uint32]$script:proc.Id,$handle)|Set-Content (Join-Path $out "$phase-native-children.txt") -Encoding utf8
    $label=@($nodes|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq '1090' -and $_.Current.Name -eq 'File name:'})
    $filenamePanes=@($nodes|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq '1148' -and $_.Current.BoundingRectangle.Width -gt 10})
    $openPane=@($nodes|Where-Object{-not $_.Current.IsOffscreen -and $_.Current.AutomationId -eq '1' -and $_.Current.Name -eq 'Open'})
    $edit=[ReceiptPointer]::FilenameEdit([uint32]$script:proc.Id,$handle);$open=[ReceiptPointer]::OpenButton([uint32]$script:proc.Id,$handle)
    if($label.Count -ne 1 -or $filenamePanes.Count -eq 0 -or $openPane.Count -ne 1 -or $edit -eq [IntPtr]::Zero -or $open -eq [IntPtr]::Zero){throw 'Actual native filename Edit descendant of ID1148 / Open Button ID1 not both verified; see diagnostic child controls'}
    [ReceiptPointer]::SetForegroundWindow($handle)|Out-Null
    function Native-Click([IntPtr]$control){
        if([ReceiptPointer]::GetForegroundWindow() -ne $handle -or ![ReceiptPointer]::NativeHit([uint32]$script:proc.Id,$handle,$control)){throw 'Native chooser control is not the exact visible physical hit target'}
        [ReceiptPointer]::mouse_event(2,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 80;[ReceiptPointer]::mouse_event(4,0,0,0,[UIntPtr]::Zero);Start-Sleep -Milliseconds 200
    }
    Native-Click $edit
    if(![ReceiptPointer]::ExactFocus([uint32]$script:proc.Id,$handle,$edit)){throw 'Exact filename edit not focused; refusing to type'}
    [System.Windows.Forms.SendKeys]::SendWait('^a');[System.Windows.Forms.SendKeys]::SendWait($path)
    $value=[ReceiptPointer]::ExactFilename([uint32]$script:proc.Id,$handle,$edit)
    if($value -cne $path){throw 'Native filename edit did not contain the exact synthetic path; refusing Open'}
    Native-Click $open
    if(@(Wait-Named 'Recognize locally').Count -eq 0 -or @(Wait-Named (Split-Path $path -Leaf)).Count -eq 0){$null=Snapshot "$phase-selection-missing";throw 'Exact selected image was not reflected in native preview'}
}
function Oracle { $v=python -c "import sqlite3,sys,json;c=sqlite3.connect(sys.argv[1]);print(json.dumps([c.execute('select count(*) from '+x).fetchone()[0] for x in ('notes','tasks','file_assets')]))" $db;if($LASTEXITCODE -ne 0){throw 'Workspace oracle failed'};return ($v|Out-String).Trim() }
function Recognize([string]$path,[string]$phase,[bool]$valid){$before=(Get-FileHash $path).Hash;$state=Oracle;Pick-Image $path;$timer=[Diagnostics.Stopwatch]::StartNew();Click-Named 'Recognize locally';$expected=if($valid){'Check this OCR preview against the original before use. Nothing was saved.'}else{'Manual review required. No reliable complete receipt total was extracted. Nothing was saved.'};if(@(Wait-Named $expected).Count -eq 0){$null=Snapshot "$phase-failed";throw "Actual OCR expected state missing: $expected"};$timer.Stop();$nodes=@(Snapshot $phase);$visible=(@($nodes|Where-Object{-not $_.offscreen}|ForEach-Object{$_.name}) -join '|');if($valid){foreach($part in @('TOKO MATERIAL DEMO','Date: 30/12/2026','SEMEN','PASIR','100000','25000','Total: 125000')){if(!$visible.Contains($part)){throw "Exact visible extraction missing: $part"}}}else{if(@(Find-Named 'Total: 125000').Count){throw 'Uncertain receipt displayed a reliable structured total'}};if((Oracle) -ne $state -or (Get-FileHash $path).Hash -ne $before){throw 'Preview changed source or workspace records'};"$phase actual visible preview $($timer.Elapsed.TotalSeconds) s; unchanged DB and source"|Tee-Object -FilePath (Join-Path $out 'receipt-ocr-uat.txt') -Append;if($timer.Elapsed.TotalSeconds -gt 15){throw 'Synthetic receipt preview exceeded 15-second target'}}
try {
    New-Item -ItemType Directory -Path $out,$base -Force|Out-Null
    $setup=@(Get-ChildItem native\Vestra_*_x64-setup.exe);if($setup.Count -ne 1){throw 'Exact installer missing'};$install=Start-Process $setup[0].FullName -ArgumentList "/S /D=$installed" -PassThru -Wait;if($install.ExitCode -ne 0){throw 'Installer failed'}
    $built='native\target\release\vestra-native.exe';$app=Join-Path $installed 'Vestra.exe';if((Get-FileHash $app).Hash -ne (Get-FileHash $built).Hash){throw 'Installed executable differs from exact build'}
    $bundle=Join-Path $installed 'receipt-ocr';$manifest=Get-Content "$bundle\manifest.json" -Raw|ConvertFrom-Json;$manifestHash=(Get-FileHash "$bundle\manifest.json").Hash.ToLowerInvariant();if($manifestHash -ne $env:VESTRA_OCR_MANIFEST_SHA256){throw 'Installed manifest differs from app compile-time pin'}
    foreach($entry in $manifest.files){$file=Join-Path $bundle $entry.path;if((Get-Item $file).Length -ne $entry.bytes -or (Get-FileHash $file).Hash.ToLowerInvariant() -ne $entry.sha256){throw "Installed bundle mismatch: $($entry.path)"}}
    Copy-Item "$bundle\manifest.json","$bundle\source.json" $out
    "OS $([Environment]::OSVersion.VersionString); setup bytes $($setup[0].Length); setup SHA256 $((Get-FileHash $setup[0].FullName).Hash); app SHA256 $((Get-FileHash $app).Hash); manifest SHA256 $manifestHash; OCR bytes $(($manifest.files|Measure-Object -Property bytes -Sum).Sum)"|Tee-Object -FilePath (Join-Path $out 'bundle-verification.txt')
    $lines=@('TOKO MATERIAL DEMO','TANGGAL 30/12/2026','SEMEN 2 X 50000 100000','PASIR 1 X 25000 25000','TOTAL 125000');$clean=Join-Path $base 'clean.png';$rotated=Join-Path $base 'rotated.png';$negative=Join-Path $base 'negative-4.png';$small=Join-Path $base 'positive-1.5.png';$cropped=Join-Path $base 'missing-total.png';$ambiguous=Join-Path $base 'ambiguous.png';$damaged=Join-Path $base 'damaged.png';Make-Receipt $clean $lines;Make-Receipt $rotated $lines 3;Make-Receipt $negative $lines -4;Make-Receipt $small $lines 1.5;Make-Receipt $cropped $lines[0..3];Make-Receipt $ambiguous ($lines+@('TOTAL 999999'));Make-Receipt $damaged $lines 0 $true
    # Actual installed static CLI measure (separate from the actual app UI test below).
    $watch=[Diagnostics.Stopwatch]::StartNew();$worker=Start-Process "$bundle\tesseract.exe" -ArgumentList @('stdin','stdout','--tessdata-dir',"`"$bundle\tessdata`"",'-l','ind+eng','--oem','1','--psm','6','-c','tessedit_create_tsv=1') -RedirectStandardInput $clean -RedirectStandardOutput (Join-Path $base 'clean.tsv') -RedirectStandardError (Join-Path $base 'cli.stderr') -PassThru -NoNewWindow;$peak=0L
    do{try{$worker.Refresh();$peak=[Math]::Max($peak,$worker.PeakWorkingSet64)}catch{};if($watch.Elapsed.TotalSeconds -ge 10 -and !$worker.HasExited){$worker.Kill();throw 'Installed OCR CLI exceeded bound'};Start-Sleep -Milliseconds 20}while(!$worker.HasExited)
    $watch.Stop();if($worker.ExitCode -ne 0 -or $peak -le 0){throw 'Actual installed source-built OCR CLI or peak memory evidence unavailable'};$tsv=Get-Content (Join-Path $base 'clean.tsv');if($tsv[0] -cne "level`tpage_num`tblock_num`tpar_num`tline_num`tword_num`tleft`ttop`twidth`theight`tconf`ttext" -or !($tsv[-1].EndsWith("`t125000"))){throw 'Actual source-built TSV missing expected exact header/total'}
    "Installed offline source-built CLI: $($watch.Elapsed.TotalSeconds) s, observed peak working set $peak bytes (20 ms sampling, lower bound) (synthetic clean fixture)"|Tee-Object -FilePath (Join-Path $out 'receipt-ocr-uat.txt')
    foreach($folder in @('Notes','Projects','Files','Exports','.vestra')){New-Item -ItemType Directory (Join-Path $root $folder) -Force|Out-Null};$db=Join-Path $root '.vestra\workspace.db';python -c "import sqlite3,sys;sqlite3.connect(sys.argv[1]).close()" $db;Start-Vestra '--autostart';Stop-Vestra
    $seed=@'
import sqlite3,sys,json
c=sqlite3.connect(sys.argv[1]); assert c.execute('select max(version) from schema_migrations').fetchone()[0]>0
for k,v in [('native.onboarded','1'),('native.name','Synthetic Receipt UAT'),('native.language','en'),('notch.hidden','false'),('native.morning-brief.config',json.dumps(dict(enabled=False,minute=0,catchup_end=1439,quiet_start=0,quiet_end=0,weekdays=False)))]:c.execute('insert into settings(key,value,updated_at) values(?,?,0) on conflict(key) do update set value=excluded.value',(k,v))
c.commit()
'@;python -c $seed $db;if($LASTEXITCODE -ne 0){throw 'Synthetic seed failed'}
    Start-Vestra 'files';$main=[ReceiptPointer]::Main([uint32]$script:proc.Id);if($main -eq [IntPtr]::Zero){throw 'Main HWND missing'};[ReceiptPointer]::ShowWindow($main,3)|Out-Null;[ReceiptPointer]::SetForegroundWindow($main)|Out-Null;Start-Sleep -Seconds 2
    Click-Named 'Files';Click-Named 'PDF tools';Click-Named 'Receipt OCR';$null=Snapshot 'actual-ocr-entry'
    Recognize $clean 'clean-verified' $true;Recognize $rotated 'rotated-verified' $true;Recognize $negative 'negative-4-verified' $true;Recognize $small 'positive-1.5-verified' $true;Recognize $cropped 'missing-total-hold' $false;Recognize $ambiguous 'conflicting-total-hold' $false;Recognize $damaged 'occluded-item-hold' $false
    # Remove a copy of the pinned manifest ONLY inside this disposable installed fixture; real UI must fail closed.
    Move-Item "$bundle\manifest.json" "$base\manifest.hold";try{Pick-Image $clean;Click-Named 'Recognize locally';if(@(Wait-Named 'Verified local OCR bundle is unavailable.').Count -eq 0){$null=Snapshot 'missing-manifest-failed';throw 'Missing manifest did not fail closed'};$null=Snapshot 'missing-manifest-hold'}finally{Move-Item "$base\manifest.hold" "$bundle\manifest.json"}
    Set-Content "$bundle\unexpected.txt" 'synthetic unknown asset';try{Pick-Image $clean;Click-Named 'Recognize locally';if(@(Wait-Named 'Verified local OCR bundle is unavailable.').Count -eq 0){$null=Snapshot 'unexpected-asset-failed';throw 'Unexpected bundle asset did not fail closed'};$null=Snapshot 'unexpected-asset-hold'}finally{Remove-Item "$bundle\unexpected.txt"}
    if((Get-FileHash "$bundle\manifest.json").Hash.ToLowerInvariant() -ne $manifestHash -or (Oracle) -ne '[0, 0, 0]' -or @(Get-ChildItem (Join-Path $root 'Files') -Recurse -File).Count){throw 'Preview created a workspace record or changed install bundle'}
    "Actual Windows installed source-built local OCR: explicit physical Files/PDF tools/photo picker, clean, +3°, -4°, +1.5° exact receipts, missing/conflicting total and occluded item held, missing manifest unavailable, no DB writes or source modifications. Synthetic only, no real phone/ASR/Win10 client. PASS"|Tee-Object -FilePath (Join-Path $out 'receipt-ocr-uat.txt') -Append
}finally{Stop-Vestra;$env:VESTRA_WORKSPACE_ROOT=$old}
