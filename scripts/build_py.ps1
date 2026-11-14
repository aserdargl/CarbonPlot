param(
    [string]$Python = "python",
    [switch]$Debug
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$oldPython = $env:PYO3_PYTHON
try {
    $env:PYO3_PYTHON = (& $Python -I -c "import sys; print(sys.executable)")
    if ($LASTEXITCODE -ne 0) { throw "Python interpreter lookup failed" }
    $buildArgs = @("build", "--locked", "-p", "carbonplot-py", "--features", "extension-module")
    $profile = "debug"
    if (-not $Debug) { $buildArgs += "--release"; $profile = "release" }
    & cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "CarbonPlot extension build failed" }
    $destination = Join-Path $root "target/python"
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    Copy-Item -LiteralPath "target/$profile/carbonplot_native.dll" -Destination "$destination/carbonplot_native.pyd" -Force
    Write-Output "$destination/carbonplot_native.pyd"
} finally {
    $env:PYO3_PYTHON = $oldPython
    Pop-Location
}
