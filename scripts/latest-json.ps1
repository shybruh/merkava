# Writes latest.json, which tells Merkava's updater about a release: the version, the notes, and for
# each kind of copy the file to download and its signature.
#   ./scripts/latest-json.ps1 -Version v0.4.0 -Notes notes/release.md -Setup out/Merkava_0.4.0_x64-setup.exe -Portable out/Merkava.exe -Out out/latest.json
# Each file needs its .sig next to it (made by `tauri build` with createUpdaterArtifacts, or `tauri signer sign`).
param(
  [Parameter(Mandatory)][string]$Version,
  [Parameter(Mandatory)][string]$Notes,
  [Parameter(Mandatory)][string]$Setup,
  [Parameter(Mandatory)][string]$Portable,
  [Parameter(Mandatory)][string]$Out,
  [string]$Repo = "shybruh/merkava"
)
$ErrorActionPreference = "Stop"
$tag = "v" + ($Version -replace '^v', '')

function Entry([string]$file) {
  $sig = "$file.sig"
  if (-not (Test-Path $sig)) { throw "$sig is missing. Is TAURI_SIGNING_PRIVATE_KEY set?" }
  $name = Split-Path $file -Leaf
  [ordered]@{
    signature = (Get-Content $sig -Raw).Trim()
    url       = "https://github.com/$Repo/releases/download/$tag/$([uri]::EscapeDataString($name))"
  }
}

$json = [ordered]@{
  version   = $tag.Substring(1)
  notes     = (Get-Content $Notes -Raw -Encoding utf8).Trim()
  pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = [ordered]@{
    # Installed copies: run the new setup
    "windows-x86_64"          = Entry $Setup
    # Portable copies: swap in the new Merkava.exe (see src-tauri/src/app_update.rs)
    "windows-x86_64-portable" = Entry $Portable
  }
}
# UTF-8 without a BOM, in Windows PowerShell 5 too
$path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
[IO.File]::WriteAllText($path, ($json | ConvertTo-Json -Depth 5), [Text.UTF8Encoding]::new($false))
Get-Content $Out
