# Exercise signed upgrades on a clean, disposable Windows release runner.
param(
    [Parameter(Mandatory)][ValidateSet('x64', 'arm64')][string]$Arch,
    [Parameter(Mandatory)][version]$Version
)
$ErrorActionPreference = 'Stop'
if (-not $IsWindows -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted') {
    throw 'Use a clean, hosted Windows runner for the installation test.'
}

$previous = '0.1.5'
$digests = @{
    x64 = 'f1472d04a3f8f53af071e1256918a3c3fa178987c22506ccb2170acfb4ad2bca'
    arm64 = 'd72f94874176d6ae8202699bf10a632ea8cb56140170f38390bacf8171e2877d'
}
if ($Version -le [version]$previous) {
    throw 'The candidate must be newer than the upgrade fixture.'
}

$dir = "$env:LOCALAPPDATA\Programs\Bear PDF"
$exe = "$dir\bear-pdf.exe"
$remove = "$dir\uninstall.exe"
$settings = "$env:APPDATA\bear-pdf\data\app.ron"
$entries = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall'
$uninstall = "$entries\BearPDF"
$classes = 'HKCU:\Software\Classes'
$current = "bear-pdf-$Version-windows-$Arch"
$setup = (Get-Item -LiteralPath "files\$current-setup.exe").FullName
$pin = Join-Path $PSScriptRoot '..\packaging\Bear-Windows.cer'
$pinHash = (Get-FileHash -LiteralPath $pin).Hash

function Assert-Signed([string]$File) {
    $signature = Get-AuthenticodeSignature -LiteralPath $File
    $sha256 = [Security.Cryptography.HashAlgorithmName]::SHA256
    if ($signature.Status -ne 'Valid' -or
        -not $signature.TimeStamperCertificate -or
        $signature.SignerCertificate.GetCertHashString($sha256) -ne $pinHash) {
        throw "Wrong signer, missing timestamp or invalid signature on $File"
    }
}

function Get-PreviousSetup {
    $name = "bear-pdf-$previous-windows-$Arch-setup.exe"
    $downloads = 'https://github.com/xTheBearx/bear-pdf/releases/download'
    $old = Join-Path $env:RUNNER_TEMP $name
    $retry = @{ MaximumRetryCount = 2; RetryIntervalSec = 5 }
    Invoke-WebRequest -Uri "$downloads/v$previous/$name" -OutFile $old @retry
    if ((Get-FileHash -LiteralPath $old).Hash -ne $digests[$Arch]) {
        throw "Unexpected v$previous $Arch installer digest"
    }
    return $old
}

function Get-PortableHash {
    $zip = Get-Item -LiteralPath "files\$current.zip"
    $archive = [IO.Compression.ZipFile]::OpenRead($zip.FullName)
    try {
        $stream = $archive.GetEntry("$current/bear-pdf.exe").Open()
        try { return (Get-FileHash -InputStream $stream).Hash }
        finally { $stream.Dispose() }
    }
    finally { $archive.Dispose() }
}

function Assert-Version([string]$Expected) {
    $actual = (Get-Item -LiteralPath $uninstall).GetValue('DisplayVersion')
    if ($actual -ne $Expected) { throw "Expected $Expected, found $actual" }
    if (Test-Path -LiteralPath "$dir\.setup") {
        throw 'Setup left a staging folder'
    }
    Assert-Registered
}

function Start-Setup([string]$File, [string]$Options = '/S', [int]$Code = 0) {
    # Wait for just the installer. /UPDATE also starts the GUI.
    $run = Start-Process -FilePath $File -ArgumentList $Options -PassThru
    try {
        if (-not $run.WaitForExit(90000)) { throw 'Setup timed out' }
        if ($run.ExitCode -ne $Code) {
            throw "Expected exit $Code, got $($run.ExitCode) for $File"
        }
        return $run.Id
    }
    finally { $run.Dispose() }
}

function Uninstall-App {
    $run = Start-Process -FilePath $remove -ArgumentList '/S' -Wait -PassThru
    if ($run.ExitCode) { throw "Uninstall failed with $($run.ExitCode)" }
    $limit = [Diagnostics.Stopwatch]::StartNew()
    while (Test-Path -LiteralPath $dir) {
        if ($limit.Elapsed.TotalSeconds -ge 30) {
            throw 'Upgraded program remains installed'
        }
        Start-Sleep -Milliseconds 250
    }
    if (Test-Path -LiteralPath $uninstall) { throw 'Uninstall entry remains' }
}

function Test-Rollback {
    $before = Get-ChildItem -LiteralPath $dir -File | Get-FileHash
    # Interrupt setup after replacing a support file. Recovery must run first,
    # even if the next attempt fails while switching the program.
    $stage = New-Item -ItemType Directory -Path "$dir\.setup"
    $backup = "$stage\old-LICENSE.txt"
    Copy-Item -LiteralPath "$dir\LICENSE.txt" -Destination $backup
    New-Item -ItemType File -Path "$stage\pending" | Out-Null
    Set-Content -LiteralPath "$dir\LICENSE.txt" -Value 'interrupted'

    # Permit backup but deny the last rename, after the uninstaller changed.
    $lock = [IO.File]::Open($exe, 'Open', 'Read', 'Read')
    try { $null = Start-Setup $setup -Code 2 }
    finally { $lock.Dispose() }
    foreach ($file in $before) {
        if ((Get-FileHash -LiteralPath $file.Path).Hash -ne $file.Hash) {
            throw "Rollback changed $($file.Path)"
        }
    }
    Assert-Version $previous
}

function Test-Restart {
    # A second real upgrade keeps GUI writes out of the profile checks.
    # Observe creation even if no graphics driver is available.
    $null = Start-Setup $old
    Assert-Version $previous
    $id = 'BearSetupRestart'
    $query = "SELECT * FROM Win32_ProcessStartTrace WHERE " +
        "ProcessName = 'bear-pdf.exe'"
    Register-CimIndicationEvent -Query $query -SourceIdentifier $id | Out-Null
    try {
        $installer = Start-Setup $setup '/S /UPDATE'
        $event = Wait-Event -SourceIdentifier $id -Timeout 15
        $started = $event.SourceEventArgs.NewEvent
        if (-not $started -or $started.ParentProcessID -ne $installer) {
            throw 'The updater did not restart the installed app'
        }
        $app = Get-Process -Id $started.ProcessID -ErrorAction SilentlyContinue
        if ($app -and -not $app.HasExited) {
            if ($app.Path -ne $exe) { throw 'Wrong program restarted' }
            if (-not $app.WaitForExit(3000)) {
                $app.Kill()
                $app.WaitForExit()
            }
        }
    }
    finally {
        Unregister-Event -SourceIdentifier $id
        Remove-Event -SourceIdentifier $id -ErrorAction SilentlyContinue
    }
    Assert-Candidate
    Uninstall-App
}

function Assert-Candidate {
    Assert-Version ($Version.ToString())
    if ((Get-FileHash -LiteralPath $exe).Hash -ne $expectedHash) {
        throw 'Wrong program after upgrade'
    }
    Assert-Signed $exe
    Assert-Signed $remove
}

function Assert-Preserved {
    foreach ($file in $saved) {
        if ((Get-FileHash -LiteralPath $file.Path).Hash -ne $file.Hash) {
            throw "Changed user data at $($file.Path)"
        }
    }
    Assert-Associations
}

$draft = "$env:LOCALAPPDATA\bear-pdf\recovery\0123456789abcdef.pdf"
$sidecar = [IO.Path]::ChangeExtension($draft, '.path')
$extraPaths = @($draft, $sidecar)
$offers = "$classes\.pdf\OpenWithProgids"
$other = 'UpgradeTest.Document'
$explorer = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer'
$choice = "$explorer\FileExts\.pdf\UserChoice"

function Get-PdfDefault {
    if (Test-Path -LiteralPath $choice) {
        return (Get-Item -LiteralPath $choice).GetValue('ProgId')
    }
}
$defaultHandler = Get-PdfDefault

function Assert-Registered {
    $open = Get-Item -LiteralPath "$classes\BearPDF.Document\shell\open\command"
    $command = '"{0}" "%1"' -f $exe
    if ($open.GetValue('') -ne $command) { throw 'Wrong PDF command' }
    $names = (Get-Item -LiteralPath $offers).GetValueNames()
    if ($names -notcontains 'BearPDF.Document') {
        throw 'Missing PDF registration'
    }
    if ((Get-PdfDefault) -ne $defaultHandler) { throw 'PDF default changed' }
}

function Assert-Associations {
    if ((Get-Item -LiteralPath $offers).GetValueNames() -notcontains $other) {
        throw 'The other PDF handler was removed'
    }
    if ((Get-PdfDefault) -ne $defaultHandler) { throw 'PDF default changed' }
}

function New-UserData {
    foreach ($file in $settings, $draft) {
        New-Item -ItemType Directory -Force -Path (Split-Path $file) | Out-Null
    }
    $preferences = '{"theme":"dark","two-up":"yes"}'
    Set-Content -LiteralPath $settings -Value $preferences -Encoding utf8
    $original = "$PSScriptRoot\sample.pdf"
    Copy-Item -LiteralPath $original -Destination $draft
    Set-Content -LiteralPath $sidecar -Value $original -NoNewline
    $handler = @{ Path = $offers; Name = $other; PropertyType = 'String' }
    New-ItemProperty @handler -Value '' | Out-Null
    Get-FileHash -LiteralPath $settings, $draft, $sidecar
}

function Remove-UserData {
    Remove-ItemProperty -LiteralPath $offers -Name $other
    Remove-Item -LiteralPath $settings, $draft, $sidecar
}

foreach ($path in (@($dir, $uninstall, $settings) + $extraPaths)) {
    if (Test-Path -LiteralPath $path) { throw "Not a clean runner at $path" }
}
$old = Get-PreviousSetup
$expectedHash = Get-PortableHash

# Trust the checked-in self-signed leaf only on this disposable runner while
# Windows validates the Authenticode signatures and timestamps.
$certificate = Get-PfxCertificate -FilePath $pin
$trusted = "Cert:\LocalMachine\Root\$($certificate.Thumbprint)"
$addPin = -not (Test-Path -LiteralPath $trusted)
try {
    if ($addPin) {
        $root = 'Cert:\LocalMachine\Root'
        Import-Certificate -FilePath $pin -CertStoreLocation $root | Out-Null
    }
    Assert-Signed $setup
    $null = Start-Setup $old
    Assert-Version $previous
    if ((Get-FileHash -LiteralPath $exe).Hash -eq $expectedHash) {
        throw 'Upgrade fixture already has the new executable'
    }
    $saved = New-UserData
    Test-Rollback
    Assert-Preserved
    $null = Start-Setup $setup
    Assert-Candidate
    Assert-Preserved
    Uninstall-App
    Assert-Preserved
    Remove-UserData
    Test-Restart
}
finally {
    if ($addPin -and (Test-Path -LiteralPath $trusted)) {
        Remove-Item -LiteralPath $trusted
    }
}
Remove-Item -LiteralPath $old
Write-Host "Windows $Arch upgrade from $previous to $Version passed."
