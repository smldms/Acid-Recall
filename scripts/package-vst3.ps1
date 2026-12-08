param([string]$Profile = 'release')
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$manifest = Join-Path $repo 'plugins/windows-vst3/Cargo.toml'
if ($Profile -notin @('release', 'debug')) { throw 'Profile must be release or debug' }
$arguments = @('build', '--locked', '--manifest-path', $manifest)
if ($Profile -eq 'release') { $arguments += '--release' }
& cargo @arguments
if ($LASTEXITCODE -ne 0) { throw 'VST3 compilation failed' }
$bundle = Join-Path $repo 'dist/vst3/ACID RECALL.vst3'
$binaryDirectory = Join-Path $bundle 'Contents/x86_64-win'
New-Item -ItemType Directory -Force -Path $binaryDirectory | Out-Null
Copy-Item -LiteralPath (Join-Path $repo "plugins/windows-vst3/target/$Profile/acid_recall_vst3.dll") -Destination (Join-Path $binaryDirectory 'ACID RECALL.vst3')
Copy-Item -LiteralPath (Join-Path $repo 'docs/windows-vst3.md') -Destination (Join-Path $repo 'dist/vst3/README.md')
Copy-Item -LiteralPath (Join-Path $repo 'docs/vst3-alpha7-validation.md') -Destination (Join-Path $repo 'dist/vst3/vst3-alpha7-validation.md')
Copy-Item -LiteralPath (Join-Path $repo 'LICENSE') -Destination (Join-Path $repo 'dist/vst3/LICENSE')
Write-Output "Bundle: $bundle"
