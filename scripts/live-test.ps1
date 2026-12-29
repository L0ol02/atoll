# Installs, updates, opens, closes and removes a small sample app with the real Atoll.exe.
# Changes the current user's profile: run it only on a disposable machine.
param([Parameter(Mandatory)][string]$Atoll, [string]$Pictures = 'qa-out')
$ErrorActionPreference = 'Stop'
if (-not $env:CI) { throw 'Run this only on a disposable machine.' }
$Atoll = (Resolve-Path $Atoll).Path
$work = Join-Path $env:RUNNER_TEMP 'atoll-live'
New-Item -ItemType Directory -Force $work, $Pictures | Out-Null

function Assert($what, $ok) {
    if (-not $ok) { throw "FAILED: $what" }
    Write-Host "ok  $what"
}
function Atoll([string[]]$arguments) {
    $quoted = $arguments | ForEach-Object { "`"$_`"" }
    $p = Start-Process $Atoll $quoted -PassThru -RedirectStandardError "$work\error.txt"
    $null = $p.Handle # without it Windows PowerShell loses the exit code
    if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "Timeout: $arguments" }
    Get-Content "$work\error.txt" | Write-Host
    Write-Host "    $arguments -> $($p.ExitCode)"
    $p.ExitCode
}
# The sample waits until a second launch with --exit asks it to close.
$source = @'
using System.Threading;
static class Sample {
    static void Main(string[] a) {
        var bell = new EventWaitHandle(false, EventResetMode.ManualReset, "AtollSampleExit");
        if (a.Length > 0 && a[0] == "--exit") bell.Set();
        else { bell.Reset(); bell.WaitOne(); }
    }
}
'@
Set-Content "$work\sample.cs" $source
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$work\Sample.exe" "$work\sample.cs"
Assert 'the sample app was compiled' ($LASTEXITCODE -eq 0)

function Catalog($version, $files, [switch]$Damaged) {
    $folder = "$work\Sample-$version"
    New-Item -ItemType Directory -Force "$folder\docs" | Out-Null
    Copy-Item "$work\Sample.exe" $folder
    'portable' | Set-Content "$folder\portable.txt"
    foreach ($file in $files) { $version | Set-Content "$folder\docs\$file" }
    $zip = "$work\Sample-$version-portable.zip"
    Compress-Archive "$folder\*" $zip -Force
    $hash = (Get-FileHash $zip -Algorithm SHA256).Hash.ToLower()
    if ($Damaged) { $hash = '0' * 64 }
    $app = @{
        id = 'sample'; name = 'Sample'; version = $version; exe = 'Sample.exe'; run = 'Sample'
        about = @{ it = 'Prova'; en = 'Test' }; close = @{ argument = '--exit' }
        portable = @{ url = (Split-Path $zip -Leaf); size = (Get-Item $zip).Length; sha256 = $hash }
    }
    $path = "$work\catalog-$version$Damaged.json"
    @{ schema = 1; apps = @($app) } | ConvertTo-Json -Depth 6 | Set-Content $path
    $path
}
$programs = "$env:LOCALAPPDATA\Programs"
$home1 = "$programs\Sample"
$keys = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Sample.lnk"
$one = Catalog '1.0' @('a.txt')
$two = Catalog '1.1' @('b.txt')
$bad = Catalog '1.2' @('c.txt') -Damaged

Assert 'install' ((Atoll @('--catalog', $one, '--install', 'sample')) -eq 0)
Assert 'files, without portable.txt' ((Test-Path "$home1\docs\a.txt") -and -not (Test-Path "$home1\portable.txt"))
Assert 'registered in Windows' ((Get-ItemPropertyValue "$keys\Atoll.sample" DisplayVersion) -eq '1.0')
Assert 'Start menu shortcut' ((New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -eq "$home1\Sample.exe")
Assert 'Atoll keeps itself' (Test-Path "$programs\Atoll\Atoll.exe")

'mine' | Set-Content "$home1\notes.txt"
New-Item $run -Force -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty $run Sample "`"$home1\Sample.exe`""
$before = (Start-Process "$home1\Sample.exe" -PassThru).Id
Start-Sleep 1
Assert 'update while open' ((Atoll @('--catalog', $two, '--install', 'sample')) -eq 0)
Start-Sleep 2
$after = Get-Process Sample -ErrorAction SilentlyContinue
Assert 'closed and opened again' ($after -and $after.Id -ne $before)
Assert 'old files gone, own files kept' (-not (Test-Path "$home1\docs\a.txt") -and (Test-Path "$home1\docs\b.txt") -and (Test-Path "$home1\notes.txt"))
Assert 'new version registered' ((Get-ItemPropertyValue "$keys\Atoll.sample" DisplayVersion) -eq '1.1')

Assert 'a wrong hash is refused' ((Atoll @('--catalog', $bad, '--install', 'sample')) -eq 1)
Assert 'and changes nothing' ((Get-ItemPropertyValue "$keys\Atoll.sample" DisplayVersion) -eq '1.1')
Assert 'portable ZIP' ((Atoll @('--catalog', $two, '--zip', 'sample', $work)) -eq 0)

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
# Windows Server keeps animations off, and Atoll follows it. Turn them on as on a normal PC.
Add-Type -Namespace Native -Name System -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint action, uint value, IntPtr on, uint flags);
'@
Assert 'animations turned on' ([Native.System]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 0))
# Started from the installed copy, because a download hands over to it.
$window = Start-Process "$programs\Atoll\Atoll.exe" '--catalog', $one -PassThru
foreach ($n in 1..4) {
    Start-Sleep -Milliseconds $(if ($n -eq 1) { 300 } else { 1500 })
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
    $image.Save((Join-Path (Resolve-Path $Pictures) "live-$n.png"))
}
Assert 'the background moves' ((Get-FileHash "$Pictures\live-3.png").Hash -ne (Get-FileHash "$Pictures\live-4.png").Hash)
$window.Refresh()
Assert 'the window is open and answers' (-not $window.HasExited -and $window.Responding)
$cpu = $window.TotalProcessorTime.TotalSeconds
Start-Sleep 5
$window.Refresh()
Write-Host ("moving background: {0:N1}% of one processor" -f (($window.TotalProcessorTime.TotalSeconds - $cpu) / 5 * 100))
$null = Atoll @('--exit')
Assert '--exit closes it' ($window.WaitForExit(5000))

Assert 'remove while open' ((Atoll @('--catalog', $two, '--remove', 'sample')) -eq 0)
Assert 'only the user''s file stays' (((Get-ChildItem $home1 -Recurse -File -Force).Name -join ',') -eq 'notes.txt')
Assert 'nothing left in Windows' (-not (Test-Path "$keys\Atoll.sample") -and -not (Test-Path $link) -and -not (Get-ItemProperty $run).PSObject.Properties['Sample'])

# An old download updates Atoll with a real click, and must not ask again when it is reopened.
Add-Type -Namespace Native -Name Pointer -ReferencedAssemblies System.Drawing -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string name, string title);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern void mouse_event(uint what, uint x, uint y, uint data, IntPtr extra);
'@
$own = "$programs\Atoll\Atoll.exe"
function Close-Atoll { Start-Process $own '--exit' -Wait; Start-Sleep 2 }
function Opened { Start-Sleep 4; (Get-Process Atoll* | Where-Object MainWindowHandle -ne 0 | Select-Object -First 1).Path }
$mine = (Get-FileHash $Atoll).Hash
$place = "$work\somewhere else"
New-Item -ItemType Directory -Force $place | Out-Null
$number = (Get-Item $Atoll).VersionInfo.ProductVersion
Copy-Item $Atoll "$work\Atoll-new.exe"
$app = Get-Content $one -Raw | ConvertFrom-Json
$app | Add-Member atoll @{ version = $number; package = @{ url = 'Atoll-new.exe'; size = (Get-Item $Atoll).Length; sha256 = $mine.ToLower() } }
$offer = "$work\offer.json"
$app | ConvertTo-Json -Depth 6 | Set-Content $offer
foreach ($old in '0.1.0', '0.2.0') {
    $file = "$place\Atoll $old.exe"
    Invoke-WebRequest "https://github.com/L0ol02/atoll/releases/download/atoll-$old/Atoll.exe" -OutFile $file -UseBasicParsing
    if ($old -eq '0.1.0') {
        # Opened with a double click: Windows starts it in its own folder.
        Start-Process $file '--catalog', $offer -WorkingDirectory $place
    } else {
        # Pinned to Start: only the shortcut tells where it is.
        $pins = "$env:APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\StartMenu"
        New-Item -ItemType Directory -Force $pins | Out-Null
        $pin = (New-Object -ComObject WScript.Shell).CreateShortcut("$pins\Atoll.lnk")
        $pin.TargetPath = $file
        $pin.Save()
        Start-Process $file '--catalog', $offer -WorkingDirectory $env:WINDIR
    }
    Assert "$old is open" ((Opened) -eq $file)
    $window = [Native.Pointer]::FindWindow('Atoll.Main', [NullString]::Value)
    $null = [Native.Pointer]::SetForegroundWindow($window)
    $point = New-Object System.Drawing.Point 90, 175
    $null = [Native.Pointer]::ClientToScreen($window, [ref]$point)
    [System.Windows.Forms.Cursor]::Position = $point
    Start-Sleep -Milliseconds 400
    [Native.Pointer]::mouse_event(2, 0, 0, 0, 0)
    Start-Sleep -Milliseconds 80
    [Native.Pointer]::mouse_event(4, 0, 0, 0, 0)
    Start-Sleep 3
    Assert "Update Atoll in $old opens the new one" ((Opened) -eq $own -and (Get-FileHash $own).Hash -eq $mine)
    Close-Atoll
    Assert "the $old file is renewed" ((Get-FileHash $file).Hash -eq $mine)
    Start-Process $file
    Assert 'and opens the installed copy' ((Opened) -eq $own)
    Close-Atoll
}

# The catalogue that everybody downloads, then this branch's own with its real packages.
foreach ($id in 'winisland', 'winreef') { Assert "public $id" ((Atoll @('--zip', $id, $work)) -eq 0) }
$ours = (Resolve-Path "$PSScriptRoot\..\catalog.json").Path
$version = (Get-Content $ours -Raw -Encoding UTF8 | ConvertFrom-Json).apps[0].version
Assert 'install the public WinIsland' ((Atoll @('--install', 'winisland')) -eq 0)
Assert "WinIsland $version over it" ((Atoll @('--catalog', $ours, '--install', 'winisland')) -eq 0)
Assert 'its version' ((Get-ItemPropertyValue "$keys\{092F542C-8D43-4E49-B6A8-69A03702070D}_is1" DisplayVersion) -eq $version)
$old = (Get-Content $ours -Raw -Encoding UTF8 | ConvertFrom-Json).apps[0].older[0].version
$kept = { (Get-Content "$env:APPDATA\Atoll\settings.json" -Raw | ConvertFrom-Json).kept.winisland }
Assert "back to WinIsland $old" ((Atoll @('--catalog', $ours, '--install', 'winisland', '--version', $old)) -eq 0)
Assert 'the older version is installed and remembered' ((Get-ItemPropertyValue "$keys\{092F542C-8D43-4E49-B6A8-69A03702070D}_is1" DisplayVersion) -eq $old -and (& $kept) -eq $old)
Assert 'an unknown version is refused' ((Atoll @('--catalog', $ours, '--install', 'winisland', '--version', '9.9')) -eq 1)
Assert 'and forward again' ((Atoll @('--catalog', $ours, '--install', 'winisland')) -eq 0 -and -not (& $kept))
function Picture($name) {
    $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $image = New-Object System.Drawing.Bitmap $area.Width, $area.Height
    [System.Drawing.Graphics]::FromImage($image).CopyFromScreen(0, 0, 0, 0, $image.Size)
    $image.Save((Join-Path (Resolve-Path $Pictures) "$name.jpg"), [System.Drawing.Imaging.ImageFormat]::Jpeg)
}
# Every other app: the version before the latest is installed and opened, updated while it is open,
# opened again by Atoll, then closed and removed.
$list = (Get-Content $ours -Raw -Encoding UTF8 | ConvertFrom-Json).apps | Where-Object id -ne 'winisland'
foreach ($app in $list) {
    $folder = "$programs\$($app.name)"
    $first = if ($app.older) { $app.older[0].version } else { $app.version }
    $shown = { Get-ItemPropertyValue "$keys\Atoll.$($app.id)" DisplayVersion }
    $open = { @(Get-Process $app.name -ErrorAction SilentlyContinue | Where-Object Path -eq "$folder\$($app.exe)") }
    Assert "install $($app.id) $first" ((Atoll @('--catalog', $ours, '--install', $app.id, '--version', $first)) -eq 0 -and (& $shown) -eq $first)
    Start-Process "$folder\$($app.exe)"
    Start-Sleep 5
    Assert "$($app.name) $first opens" ((& $open).Count -gt 0)
    Picture "app-$($app.id)-$first"
    if ($first -ne $app.version) {
        Assert "update $($app.id) to $($app.version)" ((Atoll @('--catalog', $ours, '--install', $app.id)) -eq 0 -and (& $shown) -eq $app.version)
        Start-Sleep 5
        Assert "$($app.name) $($app.version) opens again" ((& $open).Count -gt 0)
        Picture "app-$($app.id)-$($app.version)"
    }
    Assert "remove $($app.id)" ((Atoll @('--catalog', $ours, '--remove', $app.id)) -eq 0)
    Assert "$($app.name) was closed" ((& $open).Count -eq 0)
}
Assert 'remove winisland' ((Atoll @('--catalog', $ours, '--remove', 'winisland')) -eq 0)
Write-Host 'LIVE TEST PASSED'
