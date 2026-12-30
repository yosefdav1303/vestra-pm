# Run from native/ in the Windows CI job. Stage only locked runtime files, not tests or auth.
$ErrorActionPreference = 'Stop'
$side = Join-Path $PWD 'whatsapp-sidecar'
$stage = Join-Path $PWD 'whatsapp-stage'
if (Test-Path $stage) { throw 'Expected fresh sidecar staging directory' }
if ((& node --version) -ne 'v24.24.0') { throw 'Wrong pinned Node runtime' }
New-Item -ItemType Directory -Path $stage | Out-Null
Copy-Item (Get-Command node.exe).Source (Join-Path $stage 'node.exe')
foreach ($name in @('bridge.mjs','auth.mjs','package.json','package-lock.json','LICENSE-Baileys.txt','LICENSE-Node-24.24.0.txt')) {
  Copy-Item (Join-Path $side $name) (Join-Path $stage $name)
}
Copy-Item (Join-Path $side 'node_modules') $stage -Recurse
# Upstream core distribution has Rust third-party notices but no top-level LICENSE file;
# include the actual Baileys project license explicitly in the runtime bundle.
if (-not (Test-Path (Join-Path $stage 'node_modules\baileys-core\THIRD_PARTY_LICENSES.md'))) { throw 'Missing upstream Rust/WASM notices' }
if ((Get-FileHash (Join-Path $stage 'LICENSE-Node-24.24.0.txt') -Algorithm SHA256).Hash.ToLowerInvariant() -ne '0d3371e921ea91519c5fb046f169eb2fb3ac3a9cee53d06a7e87604425dc491b') { throw 'Pinned Node license hash mismatch' }
$manifest = @(Get-ChildItem $stage -Recurse -File -Force | Sort-Object FullName | ForEach-Object {
  [ordered]@{ path=$_.FullName.Substring($stage.Length+1).Replace('\','/'); sha256=(Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant(); size=$_.Length }
})
$manifest | ConvertTo-Json -Depth 3 | Set-Content (Join-Path $stage 'bundle.sha256.json') -Encoding utf8
"Staged $($manifest.Count) files, Node SHA $((Get-FileHash (Join-Path $stage 'node.exe') -Algorithm SHA256).Hash)"
