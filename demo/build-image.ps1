[CmdletBinding(DefaultParameterSetName = 'Local')]
param(
    [string]$Image = 'hart-office-demo:local',
    [Parameter(ParameterSetName = 'Local')] [string]$WasmPath,
    [Parameter(ParameterSetName = 'Download', Mandatory)] [uri]$WasmUrl,
    [Parameter(ParameterSetName = 'Download', Mandatory)]
    [Parameter(ParameterSetName = 'Local')]
    [ValidatePattern('^[A-Fa-f0-9]{64}$')] [string]$WasmSha256
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$work = Join-Path $root ('.work/hart-office-demo-' + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work -Force | Out-Null

if ($WasmUrl) {
    if ($WasmUrl.Scheme -ne 'https') { throw 'Use an HTTPS URL for the Wasm artifact.' }
    $WasmPath = Join-Path $work 'calc.wasm'
    Invoke-WebRequest -Uri $WasmUrl -OutFile $WasmPath
} elseif (-not $WasmPath) {
    $WasmPath = Join-Path $root 'calc/web/calc.wasm'
}
$WasmPath = (Resolve-Path -LiteralPath $WasmPath).Path
if ($WasmSha256 -and (Get-FileHash -LiteralPath $WasmPath -Algorithm SHA256).Hash -ine $WasmSha256) {
    throw 'The Calc Wasm SHA-256 did not match the supplied digest.'
}

$context = Join-Path $work 'image'
node (Join-Path $PSScriptRoot 'build.mjs') $context $WasmPath
if ($LASTEXITCODE -ne 0) { throw 'Hart Office site assembly failed.' }
docker build --platform linux/amd64 --tag $Image $context
if ($LASTEXITCODE -ne 0) { throw 'Hart Office image build failed.' }
