param(
  [string]$OutputPath
)

$ErrorActionPreference = "Stop"

$projectRoot = Split-Path -Parent $PSScriptRoot
if ([string]::IsNullOrWhiteSpace($OutputPath)) {
  $OutputPath = Join-Path $projectRoot "src-tauri\resources\tgws\TgWsProxy_headless.exe"
}
$OutputPath = [System.IO.Path]::GetFullPath($OutputPath)

$python = Get-Command "py.exe" -ErrorAction SilentlyContinue
$pythonArgs = @()
if ($python) {
  $pythonArgs = @("-3.12")
}
else {
  $python = Get-Command "python.exe" -ErrorAction SilentlyContinue
}
if (!$python) {
  throw "Python 3.12 is required to build the headless TGWS module"
}

$workRoot = Join-Path $projectRoot ".build\tgws-headless"
$venvRoot = Join-Path $workRoot "venv"
$venvPython = Join-Path $venvRoot "Scripts\python.exe"
$buildPython = $venvPython
$vendoredSource = Join-Path $projectRoot "src-tauri\resources\tgws\source"
$distRoot = Join-Path $workRoot "dist"
$buildRoot = Join-Path $workRoot "pyinstaller-build"
$specRoot = Join-Path $workRoot "pyinstaller-spec"

New-Item -ItemType Directory -Force $workRoot | Out-Null
if (!(Test-Path $venvPython)) {
  & $python.Source @pythonArgs -m venv $venvRoot
  if ($LASTEXITCODE -ne 0 -or !(Test-Path $venvPython)) {
    # The embeddable CPython distribution does not ship the venv module.
    # It is still a valid isolated build runtime when pip is available.
    & $python.Source @pythonArgs -m pip --version | Out-Null
    if ($LASTEXITCODE -ne 0) {
      throw "Failed to create the Python build environment"
    }
    Write-Warning "Python venv is unavailable; using the selected isolated runtime directly"
    $buildPython = $python.Source
  }
}

& $buildPython -m pip install --disable-pip-version-check `
  "pyinstaller==6.16.0" `
  "cryptography==46.0.5" `
  "httpx[http2]==0.28.1" `
  "pywin32-ctypes==0.2.3" `
  "setuptools==80.9.0"
if ($LASTEXITCODE -ne 0) {
  throw "Failed to install TGWS build dependencies"
}

if (!(Test-Path (Join-Path $vendoredSource "proxy\cf_h2.py"))) {
  throw "Missing vendored TGWS v1.12.0 sources"
}
$tgwsSource = $vendoredSource
$wrapper = Join-Path $PSScriptRoot "tgws_headless.py"

New-Item -ItemType Directory -Force $distRoot, $buildRoot, $specRoot | Out-Null
& $buildPython -m PyInstaller `
  --noconfirm `
  --clean `
  --onefile `
  --console `
  --name "TgWsProxy_headless" `
  --paths $tgwsSource `
  --distpath $distRoot `
  --workpath $buildRoot `
  --specpath $specRoot `
  $wrapper
if ($LASTEXITCODE -ne 0) {
  throw "PyInstaller failed to build TGWS"
}

$builtExe = Join-Path $distRoot "TgWsProxy_headless.exe"
if (!(Test-Path $builtExe) -or (Get-Item $builtExe).Length -lt 1MB) {
  throw "Built TGWS executable is missing or incomplete"
}

New-Item -ItemType Directory -Force (Split-Path -Parent $OutputPath) | Out-Null
Copy-Item -LiteralPath $builtExe -Destination $OutputPath -Force
Write-Host "Built headless TGWS: $OutputPath"
