[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string]$Subscription,
    [Parameter(Mandatory)] [string]$Registry,
    [Parameter(Mandatory)]
    [ValidatePattern('^[A-Za-z0-9_][A-Za-z0-9_.-]{0,127}$')] [string]$Tag,
    [string]$LocalImage = 'hart-office-demo:local'
)

$ErrorActionPreference = 'Stop'
$platform = docker image inspect $LocalImage --format '{{.Os}}/{{.Architecture}}'
if ($LASTEXITCODE -ne 0 -or $platform -ne 'linux/amd64') {
    throw 'Build the local Linux amd64 Hart Office image first.'
}

$server = az acr show --subscription $Subscription --name $Registry --query loginServer -o tsv --only-show-errors
if ($LASTEXITCODE -ne 0 -or -not $server) { throw 'Could not read the ACR login server.' }
az acr login --subscription $Subscription --name $Registry --only-show-errors | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'ACR login failed.' }

$artifact = "hart-office-demo:$Tag"
$image = "$server/$artifact"
docker tag $LocalImage $image
if ($LASTEXITCODE -ne 0) { throw 'Could not tag the local Hart Office image.' }
docker push $image | Tee-Object -Variable pushed | Out-Host
if ($LASTEXITCODE -ne 0) { throw 'Could not push the Hart Office image.' }
$summary = [regex]::Match(($pushed -join [Environment]::NewLine), '(?m)\bdigest: (sha256:[a-f0-9]{64})\b')
if (!$summary.Success) { throw 'Docker push did not report a manifest digest.' }
$digest = az acr manifest show-metadata --subscription $Subscription --registry $Registry --name $artifact --query digest -o tsv --only-show-errors
if ($LASTEXITCODE -ne 0 -or $digest -ne $summary.Groups[1].Value) {
    throw 'Could not verify the pushed image digest in ACR.'
}

"$server/hart-office-demo@$digest"
