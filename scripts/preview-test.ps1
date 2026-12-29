# Uses the preview ZIP as a person would, on a real desktop: opens it, points, clicks, resizes,
# minimizes, installs, turns the mascot off, and measures it. Run it only on a disposable machine.
param([Parameter(Mandatory)][string]$Zip, [string]$Pictures = 'preview-out')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Run this only on a disposable machine.' }
New-Item -ItemType Directory -Force $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path
$place = Join-Path $env:RUNNER_TEMP 'clean folder'
Expand-Archive $Zip $place
$exe = "$place\Atoll.exe"
$data = "$place\Atoll-prova-dati"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace N -Name U -ReferencedAssemblies System.Drawing -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string name, string title);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint flags);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, IntPtr extra);
[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action, uint value, IntPtr on, uint flags);
'@
# Counts the different pictures on an area of the screen: PowerShell alone is too slow for it.
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System; using System.Diagnostics; using System.Drawing; using System.Drawing.Imaging; using System.Runtime.InteropServices;
public static class Eye {
    public static string Watch(Point at, int w, int h, double seconds) {
        int looked = 0, seen = 0; int[] last = new int[w * h], now = new int[w * h];
        using (var image = new Bitmap(w, h, PixelFormat.Format32bppArgb)) using (var g = Graphics.FromImage(image)) {
            var clock = Stopwatch.StartNew();
            while (clock.Elapsed.TotalSeconds < seconds) {
                g.CopyFromScreen(at, Point.Empty, image.Size);
                var bits = image.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
                Marshal.Copy(bits.Scan0, now, 0, now.Length); image.UnlockBits(bits);
                bool same = true; for (int i = 0; i < now.Length && same; i++) same = now[i] == last[i];
                if (!same) { seen++; var t = last; last = now; now = t; }
                looked++;
            }
        }
        return string.Format("{0:N1} frames a second seen, {1:N1} looked at", seen / seconds, looked / seconds);
    }
}
'@
function Assert($what, $ok) {
    if (-not $ok) { throw "FAILED: $what" }
    Write-Host "ok  $what"
}
function Window { [N.U]::FindWindow('Atoll.Preview', [NullString]::Value) }
function Spot($x, $y) {
    $p = New-Object System.Drawing.Point $x, $y
    $null = [N.U]::ClientToScreen((Window), [ref]$p)
    $p
}
function Point-At($x, $y) { [System.Windows.Forms.Cursor]::Position = Spot $x $y }
function Click($x, $y) {
    Point-At $x $y
    Start-Sleep -Milliseconds 60
    [N.U]::mouse_event(2, 0, 0, 0, 0)
    Start-Sleep -Milliseconds 40
    [N.U]::mouse_event(4, 0, 0, 0, 0)
}
function Grab($x, $y, $w, $h) {
    $image = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($image)
    $g.CopyFromScreen((Spot $x $y), [System.Drawing.Point]::Empty, $image.Size)
    $g.Dispose()
    $image
}
function Shot($name) {
    $image = Grab 0 0 980 660
    $image.Save("$Pictures\$name.jpg", [System.Drawing.Imaging.ImageFormat]::Jpeg)
    $image.Dispose()
}
function Open([string[]]$arguments) {
    $p = if ($arguments) { Start-Process $exe $arguments -PassThru } else { Start-Process $exe -PassThru }
    $null = $p.Handle
    foreach ($i in 1..100) { if ((Window) -ne [IntPtr]::Zero) { break }; Start-Sleep -Milliseconds 50 }
    $null = [N.U]::SetForegroundWindow((Window))
    $p
}
function Close($p) {
    $null = [N.U]::PostMessage((Window), 0x10, 0, 0)
    Assert 'it closes' ($p.WaitForExit(8000) -and $p.ExitCode -eq 0)
}
# Everything outside the preview's folder that Atoll could touch.
function Outside {
    $files = "$env:APPDATA\Atoll", "$env:LOCALAPPDATA\Atoll", "$env:LOCALAPPDATA\Programs", "$env:APPDATA\Microsoft\Windows\Start Menu\Programs" |
        Where-Object { Test-Path $_ } | ForEach-Object { Get-ChildItem $_ -Recurse -File } | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }
    $keys = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall', 'HKCU\Software\Microsoft\Windows\CurrentVersion\Run' |
        ForEach-Object { cmd /c "reg query $_ /s 2>nul" }
    ($files + $keys | Where-Object { "$_".Trim() }) -join "`n"
}
# A real Atoll is already there, with its own settings.
New-Item -ItemType Directory -Force "$env:APPDATA\Atoll", "$env:LOCALAPPDATA\Programs\Atoll" | Out-Null
'{"language":"en","mascot":false}' | Set-Content "$env:APPDATA\Atoll\settings.json"
Copy-Item $exe "$env:LOCALAPPDATA\Programs\Atoll\Atoll.exe"
$key = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Atoll'
New-Item $key -Force | Out-Null
Set-ItemProperty $key DisplayVersion '0.1.0'
$before = Outside
Assert 'animations turned on' ([N.U]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 0))

# The names of the buttons are Italian from here on, whatever the machine speaks.
New-Item -ItemType Directory $data | Out-Null
'{"language":"it"}' | Set-Content "$data\settings.json"
$chips = @{ Hover = 143; Thinking = 207; Working = 262; Success = 324; Error = 384; Sleeping = 441; Idle = 501 }

# A short film of the first seconds and of every reaction.
$p = Open
$clock = [Diagnostics.Stopwatch]::StartNew()
$plan = @(@(3.5, 'Hover'), @(6, 'Thinking'), @(9.5, 'Working'), @(13, 'Success'), @(15.8, 'Error'), @(18.2, 'Sleeping'), @(22, 'Idle'))
$step = 0
$n = 0
while ($clock.Elapsed.TotalSeconds -lt 24) {
    if ($step -lt $plan.Count -and $clock.Elapsed.TotalSeconds -ge $plan[$step][0]) {
        Click $chips[$plan[$step][1]] 25
        $step++
    }
    $image = Grab 0 0 980 660
    $small = New-Object System.Drawing.Bitmap $image, 735, 495
    $small.Save(("$Pictures\film-{0:000}-{1:00000}.jpg" -f $n, $clock.ElapsedMilliseconds), [System.Drawing.Imaging.ImageFormat]::Jpeg)
    $image.Dispose(); $small.Dispose()
    $n++
    Start-Sleep -Milliseconds 40
}
Write-Host "film: $n pictures"
Point-At 500 640

# The news: they move on by themselves, wait for the pointer, and answer to dots and buttons.
# The sea shows through the banner, so only the white letters of the title are compared.
function Title {
    $image = Grab 146 234 330 26
    $white = foreach ($y in 0..25) { foreach ($x in 0..329) { $c = $image.GetPixel($x, $y); if ([Math]::Min($c.R, [Math]::Min($c.G, $c.B)) -gt 200) { $y * 330 + $x } } }
    $image.Dispose()
    , @($white)
}
function Alike($a, $b) {
    $both = @($a | Where-Object { $b -contains $_ }).Count
    $share = 2 * $both / [Math]::Max(1, $a.Count + $b.Count)
    Write-Host ("titles: {0} and {1} white points, {2:P0} the same" -f $a.Count, $b.Count, $share)
    if ($a.Count -lt 100 -or $b.Count -lt 100) { throw 'FAILED: there is no title to compare' }
    $share -gt 0.9
}
$one = Title; Start-Sleep 7; $two = Title
Assert 'the news move on' (-not (Alike $one $two))
Point-At 420 300; Start-Sleep 2
$one = Title; Shot 'news-held'; Start-Sleep 8; $two = Title
Assert 'and wait while the pointer is on them' (Alike $one $two)
foreach ($n in 1, 2, 3, 4, 5, 0) { Click (860 + 16 * $n) 294; Start-Sleep -Milliseconds 1900; Shot "news-$n" }
Assert 'the pictures are kept' (@(Get-ChildItem "$data\cache\news" -Filter *.png).Count -eq 5)
Click (892 + 48) 294; Start-Sleep 1
Click 905 260
foreach ($i in 1..60) { if (Test-Path "$data\Programs\WinShears\.atoll-version") { break }; Start-Sleep -Milliseconds 250 }
Assert 'the button of the news installs the app' (Test-Path "$data\Programs\WinShears\WinShears.exe")
Start-Sleep 1; Shot 'news-installed'
Click 941 226; Start-Sleep 1
Shot 'news-closed'
Assert 'closing is remembered' ((Get-Content "$data\settings.json" -Raw | ConvertFrom-Json).news_closed -ne '')
Point-At 812 122
Start-Sleep -Milliseconds 700
Shot 'pointer'
Point-At 500 640

# Main function, for real: download, check and unpack WinReef, inside the preview's folder.
Start-Sleep 2
Click 520 360
Start-Sleep -Milliseconds 250
Shot 'installing'
foreach ($i in 1..60) { if (Test-Path "$data\Programs\WinReef\.atoll-version") { break }; Start-Sleep -Milliseconds 250 }
Start-Sleep -Milliseconds 700
Shot 'installed'
Assert 'WinReef is in the folder of the preview' (Test-Path "$data\Programs\WinReef\WinReef.exe")

# Sizes, and minimized.
foreach ($size in @(860, 560), @(1010, 740)) {
    $null = [N.U]::SetWindowPos((Window), 0, 0, 0, $size[0], $size[1], 0x14)
    Start-Sleep 1
    Shot "size-$($size[0])"
}
$null = [N.U]::SetWindowPos((Window), 0, 10, 10, 980, 660, 0x14)
$null = [N.U]::ShowWindow((Window), 3); Start-Sleep 1; Shot 'maximized'
$null = [N.U]::ShowWindow((Window), 9); Start-Sleep 1
Assert 'it answers after resizing' $p.Responding
Click $chips.Success 25
$null = [N.U]::ShowWindow((Window), 6); Start-Sleep 2
$null = [N.U]::ShowWindow((Window), 9); Start-Sleep 1
Shot 'restored'
Close $p

# An error with a real cause: a catalogue that promises another file.
$bad = Get-Content "$PSScriptRoot\..\catalog.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$reef = $bad.apps | Where-Object id -eq 'winreef'
$reef.version = '9.9.9'
$reef.portable.sha256 = '0' * 64
$reef.portable.url = "https://raw.githubusercontent.com/L0ol02/atoll/main/$($reef.portable.url)"
# Without the mark that Windows PowerShell puts at the start of UTF-8 files.
[IO.File]::WriteAllText("$env:RUNNER_TEMP\bad.json", ($bad | ConvertTo-Json -Depth 8))
$p = Open @('--catalog', "`"$env:RUNNER_TEMP\bad.json`"")
Start-Sleep 3
$there = Get-Content "$data\Programs\WinReef\.atoll-version"
Click 530 360
Start-Sleep -Milliseconds 1700
Shot 'failed'
Assert 'it is still in front' (-not (Get-Process WinReef -ErrorAction SilentlyContinue))
Start-Sleep 3
Shot 'after-failure'
Assert 'the version already there stays' ($there -and (Get-Content "$data\Programs\WinReef\.atoll-version") -eq $there)

# Turned off with the switch, and still off after opening again.
Click 841 26
Start-Sleep 1
Shot 'settings'
Click 685 408
Start-Sleep -Milliseconds 500
Assert 'the switch is saved' (-not (Get-Content "$data\settings.json" -Raw | ConvertFrom-Json).mascot)
Close $p
$p = Open
Start-Sleep 3
Shot 'off-after-restart'
Close $p
# Without Windows' animations it stands still.
$null = [N.U]::SystemParametersInfo(0x1043, 0, [IntPtr]0, 0)
'{"language":"it"}' | Set-Content "$data\settings.json"
$p = Open
Start-Sleep 2
$hash = { $i = Grab 752 82 120 80; $m = New-Object IO.MemoryStream; $i.Save($m, [System.Drawing.Imaging.ImageFormat]::Bmp); $i.Dispose(); [Convert]::ToBase64String([Security.Cryptography.SHA256]::Create().ComputeHash($m.ToArray())) }
$one = & $hash; Start-Sleep 1
Assert 'still without Windows animations' ($one -eq (& $hash))
Shot 'still'
Close $p
$null = [N.U]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 0)
# Atoll has one look, whatever Windows' theme.
foreach ($light in 0, 1) {
    $theme = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
    Set-ItemProperty $theme AppsUseLightTheme $light -Type DWord
    $p = Open; Start-Sleep 3; Shot "theme-light-$light"; Close $p
}
$after = Outside
if ($before -ne $after) { Compare-Object ($before -split "`r?`n") ($after -split "`r?`n") | ForEach-Object { Write-Host "changed $($_.SideIndicator) $($_.InputObject)" } }
$changed = $before -ne $after

# The same machine and window, 30 seconds each.
Write-Host ("exe: {0} bytes; {1}, {2} logical processors" -f (Get-Item $exe).Length, (Get-CimInstance Win32_Processor | Select-Object -First 1).Name, $env:NUMBER_OF_PROCESSORS)
function Measure-Atoll($name, $p) {
    Write-Host "    in front: $([N.U]::GetForegroundWindow() -eq (Window))"
    $p.Refresh(); $cpu = $p.TotalProcessorTime.TotalSeconds; $clock = [Diagnostics.Stopwatch]::StartNew()
    Start-Sleep 30
    $p.Refresh(); $used = ($p.TotalProcessorTime.TotalSeconds - $cpu) / $clock.Elapsed.TotalSeconds * 100
    Write-Host ("measure {0}: {1:N2}% of one processor, {2:N1} MB private, {3:N1} MB working set" -f $name, $used, ($p.PrivateMemorySize64 / 1MB), ($p.WorkingSet64 / 1MB))
}
$news = (Get-Content "$PSScriptRoot\..\catalog.json" -Raw -Encoding UTF8 | ConvertFrom-Json).news.id
'{"language":"it"}' | Set-Content "$data\settings.json"
$p = Open
Start-Sleep 6
Point-At 500 640
Measure-Atoll 'with the news' $p
Close $p
foreach ($on in $true, $false) {
    @{ language = 'it'; mascot = $on; news_closed = $news } | ConvertTo-Json | Set-Content "$data\settings.json"
    $p = Open
    Start-Sleep 4
    Point-At 500 640
    Measure-Atoll "mascot=$on in front" $p
    if ($on) {
        Write-Host "measure idle: $([Eye]::Watch((Spot 772 92), 80, 60, 5))"
        Click $chips.Success 25
        Start-Sleep -Milliseconds 150
        Write-Host "measure gesture: $([Eye]::Watch((Spot 772 92), 80, 60, 1.6))"
        Click $chips.Working 25
        Measure-Atoll "mascot=$on working" $p
    }
    $null = [N.U]::ShowWindow((Window), 6)
    Start-Sleep 1
    Measure-Atoll "mascot=$on minimized" $p
    $null = [N.U]::ShowWindow((Window), 9)
    Start-Sleep 1
    Close $p
}
Assert 'nothing changed outside the folder of the preview' (-not $changed)
Write-Host 'PREVIEW TEST PASSED'
# The last question to `reg` leaves its own exit code behind.
exit 0
