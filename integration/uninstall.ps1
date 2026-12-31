# Removes what install.ps1 added. Settings and recovery copies are kept.
$ErrorActionPreference = 'Stop'
if (-not $env:LOCALAPPDATA -or -not $env:APPDATA) {
    throw 'The user folders are not set'
}
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Bear PDF'
# This fails while Bear PDF is running, before anything else is changed.
foreach ($name in @('bear-pdf.exe', 'uninstall.exe',
        'Inter-LICENSE.txt', 'JetBrainsMono-OFL.txt', 'OCR-MODELS.md')) {
    $file = Join-Path $dir $name
    if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file -Force }
}
if ((Test-Path -LiteralPath $dir) -and -not (Get-ChildItem -LiteralPath $dir)) {
    Remove-Item -LiteralPath $dir
}
$menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
Remove-Item -LiteralPath (Join-Path $menu 'Bear PDF.lnk') -ErrorAction Ignore

$user = [Microsoft.Win32.Registry]::CurrentUser
$classes = 'Software\Classes'
$offers = $user.OpenSubKey("$classes\.pdf\OpenWithProgids", $true)
if ($offers) {
    try { $offers.DeleteValue('BearPDF.Document', $false) }
    finally { $offers.Dispose() }
}
foreach ($path in @("$classes\BearPDF.Document", 'Software\BearPDF',
        'Software\Microsoft\Windows\CurrentVersion\Uninstall\BearPDF')) {
    $user.DeleteSubKeyTree($path, $false)
}
$apps = $user.OpenSubKey('Software\RegisteredApplications', $true)
if ($apps) {
    try { $apps.DeleteValue('Bear PDF', $false) } finally { $apps.Dispose() }
}
Write-Host 'Bear PDF removed. Settings and recovery copies were kept.'
