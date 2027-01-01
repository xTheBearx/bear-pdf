# Run on a disposable Windows release runner before the fresh-install tests.
# Check an in-place installer upgrade without starting a graphical session.
param(
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
    [Parameter(Mandatory)][version]$Version
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Use a clean, hosted Windows runner for the installation test.'
}

# Digests of the two official setup programs from the v0.1.4 release.
$previous = '0.1.4'
$digests = @{
    x64 = 'f17f7da4cf7f7d0f50a1cf989c996e652cbcf2d0eb8f5d758176d44a9045679f'
    arm64 = 'bf8e213e2a863482e7dce02aeca67970965fe1f683912fe4bffa232ad8086f6f'
}
if ($Version -le [version]$previous) {
    throw 'The candidate must be newer than the upgrade fixture.'
}

$dir = "$env:LOCALAPPDATA\Programs\Bear PDF"
$exe = "$dir\bear-pdf.exe"
$settings = "$env:APPDATA\bear-pdf\data\app.ron"
$draft = "$env:LOCALAPPDATA\bear-pdf\recovery\0123456789abcdef.pdf"
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\BearPDF'
$classes = 'HKCU:\Software\Classes'
$offers = "$classes\.pdf\OpenWithProgids"
$other = 'UpgradeTest.Document'
$explorer = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer'
$choice = "$explorer\FileExts\.pdf\UserChoice"

function Get-PdfDefault {
    if (Test-Path -LiteralPath $choice) {
        return (Get-Item -LiteralPath $choice).GetValue('ProgId')
    }
}

function Install-BearSetup([string]$File, [string]$Expected) {
    $run = Start-Process -FilePath $File -ArgumentList '/S' -Wait -PassThru
    if ($run.ExitCode) { throw "Setup failed with exit code $($run.ExitCode)" }
    $installed = (Get-Item -LiteralPath $uninstall).GetValue('DisplayVersion')
    if ($installed -ne $Expected) {
        throw "Expected $Expected, found $installed"
    }
    $open = Get-Item -LiteralPath "$classes\BearPDF.Document\shell\open\command"
    $command = '"{0}" "%1"' -f $exe
    if ($open.GetValue('') -ne $command) { throw 'Wrong PDF command' }
    $names = (Get-Item -LiteralPath $offers).GetValueNames()
    if ($names -notcontains 'BearPDF.Document') {
        throw 'Missing PDF registration'
    }
    if ((Get-PdfDefault) -ne $defaultHandler) { throw 'PDF default changed' }
}

function Test-Preserved {
    if ((Get-FileHash -LiteralPath $settings).Hash -ne $settingsHash) {
        throw 'Settings changed'
    }
    if ((Get-FileHash -LiteralPath $draft).Hash -ne $draftHash) {
        throw 'Recovery data changed'
    }
    if ((Get-Item -LiteralPath $offers).GetValueNames() -notcontains $other) {
        throw 'The other PDF handler was removed'
    }
    if ((Get-PdfDefault) -ne $defaultHandler) { throw 'PDF default changed' }
}

foreach ($path in $dir, $uninstall, $settings, $draft) {
    if (Test-Path -LiteralPath $path) { throw "Not a clean runner at $path" }
}
$defaultHandler = Get-PdfDefault
$current = "bear-pdf-$Version-windows-$Arch"
$setup = Get-Item -LiteralPath "files\$current-setup.exe"
$name = "bear-pdf-$previous-windows-$Arch-setup.exe"
$downloads = 'https://github.com/xTheBearx/bear-pdf/releases/download'
$url = "$downloads/v$previous/$name"
$old = Join-Path $env:RUNNER_TEMP $name
$retry = @{ MaximumRetryCount = 2; RetryIntervalSec = 5 }
Invoke-WebRequest -Uri $url -OutFile $old @retry
$digest = (Get-FileHash -LiteralPath $old -Algorithm SHA256).Hash
if ($digest -ne $digests[$Arch]) {
    throw 'Unexpected v0.1.4 installer digest'
}

Install-BearSetup $old $previous
$oldHash = (Get-FileHash -LiteralPath $exe).Hash
# Seed real eframe settings and a local recovery PDF after the old install.
New-Item -ItemType Directory -Force -Path (Split-Path $settings) | Out-Null
New-Item -ItemType Directory -Force -Path (Split-Path $draft) | Out-Null
$preferences = '{"theme":"dark","two-up":"yes"}'
Set-Content -LiteralPath $settings -Value $preferences -Encoding utf8
Copy-Item -LiteralPath "$PSScriptRoot\sample.pdf" -Destination $draft
$settingsHash = (Get-FileHash -LiteralPath $settings).Hash
$draftHash = (Get-FileHash -LiteralPath $draft).Hash
$handler = @{ Path = $offers; Name = $other; PropertyType = 'String' }
New-ItemProperty @handler -Value '' | Out-Null

# No uninstall between the two versions. A same-version reinstall cannot pass.
# /UPDATE would also launch the GUI and could rewrite app.ron. The hosted
# runner may have no graphics driver, so exercise the in-place setup with /S.
Install-BearSetup $setup.FullName ($Version.ToString())
$currentHash = (Get-FileHash -LiteralPath $exe).Hash
if ($currentHash -eq $oldHash) {
    throw 'Upgrade left the previous executable in place'
}
$zip = Get-Item -LiteralPath "files\$current.zip"
$archive = [IO.Compression.ZipFile]::OpenRead($zip.FullName)
try {
    $stream = $archive.GetEntry("$current/bear-pdf.exe").Open()
    try { $expectedHash = (Get-FileHash -InputStream $stream).Hash }
    finally { $stream.Dispose() }
}
finally { $archive.Dispose() }
if ($currentHash -ne $expectedHash) { throw 'Wrong program after upgrade' }
Test-Preserved

$remove = "$dir\uninstall.exe"
$run = Start-Process -FilePath $remove -ArgumentList '/S' -Wait -PassThru
if ($run.ExitCode) { throw "Uninstall failed with exit code $($run.ExitCode)" }
$limit = [Diagnostics.Stopwatch]::StartNew()
while (Test-Path -LiteralPath $dir) {
    if ($limit.Elapsed.TotalSeconds -ge 30) {
        throw 'Upgraded program remains installed'
    }
    Start-Sleep -Milliseconds 250
}
if (Test-Path -LiteralPath $uninstall) { throw 'Uninstall entry remains' }
Test-Preserved
Remove-ItemProperty -LiteralPath $offers -Name $other
Remove-Item -LiteralPath $settings, $draft, $old
Write-Host "Windows $Arch upgrade from $previous to $Version passed."
