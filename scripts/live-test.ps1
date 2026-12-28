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
$window = Start-Process $Atoll '--catalog', $one -PassThru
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
foreach ($id in 'winreef', 'winboard') { Assert "install $id" ((Atoll @('--catalog', $ours, '--install', $id)) -eq 0) }
foreach ($id in 'winisland', 'winreef', 'winboard') { Assert "remove $id" ((Atoll @('--catalog', $ours, '--remove', $id)) -eq 0) }
Write-Host 'LIVE TEST PASSED'
