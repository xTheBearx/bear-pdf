# Installs Bear PDF for the current user and offers it for PDF files.
param([string]$Binary)
$ErrorActionPreference = 'Stop'
if (-not $PSBoundParameters.ContainsKey('Binary')) {
    # In the ZIP the executable is beside the integration folder.
    $Binary = Join-Path $PSScriptRoot '..\bear-pdf.exe'
    if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
        $Binary = Join-Path $PSScriptRoot '..\target\release\bear-pdf.exe'
    }
}
if (-not (Test-Path -LiteralPath $Binary -PathType Leaf)) {
    throw "Cannot find the Bear PDF program at $Binary"
}
$dir = Join-Path $env:LOCALAPPDATA 'Programs\Bear PDF'
$exe = Join-Path $dir 'bear-pdf.exe'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
Copy-Item -LiteralPath $Binary -Destination $exe -Force

function Set-BearValue([string]$Path, [string]$Name, [string]$Value) {
    $key = [Microsoft.Win32.Registry]::CurrentUser.CreateSubKey($Path)
    try { $key.SetValue($Name, $Value) } finally { $key.Dispose() }
}

$classes = 'Software\Classes'
$prog = "$classes\BearPDF.Document"
$cap = 'Software\BearPDF\Capabilities'
Set-BearValue $prog '' 'PDF document'
Set-BearValue "$prog\DefaultIcon" '' ('"{0}",0' -f $exe)
Set-BearValue "$prog\shell\open\command" '' ('"{0}" "%1"' -f $exe)
Set-BearValue "$classes\.pdf\OpenWithProgids" 'BearPDF.Document' ''
Set-BearValue $cap 'ApplicationName' 'Bear PDF'
Set-BearValue $cap 'ApplicationDescription' 'View and edit PDF files'
Set-BearValue "$cap\FileAssociations" '.pdf' 'BearPDF.Document'
Set-BearValue 'Software\RegisteredApplications' 'Bear PDF' $cap

$menu = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut(
    (Join-Path $menu 'Bear PDF.lnk'))
$link.TargetPath = $exe
$link.Save()
Write-Host ("Installed $exe. " +
    'To open PDF files with it, choose Bear PDF in Default apps.')
