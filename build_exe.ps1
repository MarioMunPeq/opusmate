param(
    [switch]$Force,
    [switch]$OneDir
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $root
try {
    $python = Join-Path $root ".venv\Scripts\python.exe"
    if (-not (Test-Path $python)) {
        $python = "python"
    }

    Write-Host "Usando intérprete: $python"
    & $python -m pip install --upgrade pip
    & $python -m pip install -e ".[build]"
    if ($LASTEXITCODE -ne 0) {
        throw "No se pudieron instalar las dependencias de compilación."
    }

    $scriptArgs = @()
    if ($Force) { $scriptArgs += "--force" }
    if ($OneDir) { $scriptArgs += "--onedir" }
    & $python build_exe.py @scriptArgs
    if ($LASTEXITCODE -ne 0) {
        throw "build_exe.py terminó con código $LASTEXITCODE."
    }
}
finally {
    Pop-Location
}
