# Hart Office demo

[Open office.harten.io](https://office.harten.io/) · [Calc](https://office.harten.io/apps/calc/) · [Writer](https://office.harten.io/apps/writer/) · [Repository guide](../README.md)

The public demo serves the app launcher and both editors from a static image.
Build the image on the workstation, push it to Azure Container Registry (ACR)
and deploy the verified digest to Azure Container Apps.
The container serves static files on port 8080 and responds to GET /healthz.

## Optional Calc PWA

The [offline setup page](https://office.harten.io/apps/calc/offline/) registers
its service worker only after the user enables offline access. Its scope
is limited to that directory. The build generates an exact list of seven
assets and their SHA-256 integrity values. The service worker installs the
set as one cache operation. A failed update keeps the working version.
Opening an existing workbook never triggers a worker refresh or reload.

The cached editor has inline JavaScript and WebAssembly from the same
build as the regular editor. Its policy allows the local manifest and
blocks outgoing connections. The service worker never caches documents.
Browser-managed storage can be cleared or evicted. Check readiness after
an update and keep separate copies of your workbooks.

The setup page also offers a [standalone editor](https://office.harten.io/apps/calc/download.html)
for browsers that cannot register a service worker. It is the original
single-file bundle. This separate download is outside the worker scope.

## Verify offline launch and recovery

After assembling a fresh image context, run `python demo/check-offline.py <context>`
with Playwright for Python and Chromium available. The check uses a temporary
browser profile on loopback. It exercises the opt-in boundary, rejects an
incomplete upgrade, activates a corrected release, verifies an unsaved
cell survives, stops the server and opens the editor in a new offline
browser process. It also checks removal of the app cache.

## Build locally

Run these commands from the repository root with PowerShell, Node.js and Docker.

```powershell
./demo/build-image.ps1 -Image hart-office-demo:local
docker run --rm -p 127.0.0.1:8080:8080 hart-office-demo:local
```

Open [the local landing page](http://127.0.0.1:8080/). The default build uses the
compiled Calc binary in `calc/web/calc.wasm`. To package a locally built or
downloaded binary, pass `-WasmPath` and its `-WasmSha256`. The script also
supports downloading a pinned HTTPS artifact with `-WasmUrl` and `-WasmSha256`.

The hosted apps load separate, content-addressed Wasm files. Each bootstrap
blocks further network requests before the editor starts handling files.
The [Calc guide](../calc/README.md#build) covers rebuilding the spreadsheet engine.
The local image build uses `writer/web/package.wasm` for Writer. The
[Writer build instructions](../writer/README.md) cover rebuilding it and
generating the standalone `writer/dist/writer.html` file.
`node calc/bundle.mjs` still produces the standalone offline `calc/dist/calc.html`,
with CSS, JavaScript, and Base64-encoded Wasm embedded in that one file.

## Publish from the workstation

Sign in to Azure CLI with access to the selected ACR and Container App.
Use a unique release tag, then deploy the digest printed by the publish script.

```powershell
$image = ./demo/publish-image.ps1 -Subscription $subscription -Registry $registry -Tag $releaseTag
az containerapp update --subscription $subscription --resource-group $group --name $app --image $image
```

The Container App needs ingress on port 8080 and an identity allowed to pull
from that registry. Azure ingress handles HTTPS. Bind the public hostname in
Cloudflare after the Azure revision is healthy and its origin is verified.
