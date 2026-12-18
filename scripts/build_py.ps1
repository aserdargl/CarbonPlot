param(
    [string]$Python = "python",
    [switch]$Debug
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
$oldPython = $env:PYO3_PYTHON
$oldTarget = $env:CARGO_TARGET_DIR
try {
    $testOutput = 'D:\Temp_Test\CarbonPlot_test\temp_test\test_x\carbonplot_x'
    $target = if ($oldTarget) { $oldTarget } else { Join-Path $testOutput 'cargo_target_x' }
    $destination = if ($env:CARBONPLOT_PY_DIR) { $env:CARBONPLOT_PY_DIR } else { Join-Path $testOutput 'python_native_x' }
    if (![IO.Path]::IsPathRooted($target)) { $target = Join-Path $root $target }
    if (![IO.Path]::IsPathRooted($destination)) { $destination = Join-Path $root $destination }
    $env:CARGO_TARGET_DIR = $target
    $env:PYO3_PYTHON = (& $Python -I -c "import sys; print(sys.executable)")
    if ($LASTEXITCODE -ne 0) { throw "Python interpreter lookup failed" }
    $buildArgs = @("build", "--locked", "-p", "carbonplot-py", "--features", "extension-module")
    $profile = "debug"
    if (-not $Debug) { $buildArgs += "--release"; $profile = "release" }
    & cargo @buildArgs
    if ($LASTEXITCODE -ne 0) { throw "CarbonPlot extension build failed" }
    New-Item -ItemType Directory -Force -Path $destination | Out-Null
    $extension = Join-Path $destination 'carbonplot_native.pyd'
    Copy-Item -LiteralPath (Join-Path $target "$profile/carbonplot_native.dll") -Destination $extension -Force
    Write-Output $extension
} finally {
    $env:PYO3_PYTHON = $oldPython
    $env:CARGO_TARGET_DIR = $oldTarget
    Pop-Location
}
