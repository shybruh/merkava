# Prints one version's section of CHANGELOG.md, for the GitHub release notes.
# Fails if the version has no section, or if it doesn't match the app's version.
#   ./scripts/release-notes.ps1 -Version 0.2.0
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = "Stop"
$Version = $Version -replace '^v', ''
$root = Split-Path $PSScriptRoot -Parent

$app = (Get-Content (Join-Path $root "package.json") -Raw | ConvertFrom-Json).version
if ($app -ne $Version) {
  throw "The tag says $Version but package.json says $app. Bump the version (package.json, src-tauri/Cargo.toml, src-tauri/tauri.conf.json) before tagging."
}

$lines = Get-Content (Join-Path $root "CHANGELOG.md") -Encoding utf8
$start = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match "^## \[$([regex]::Escape($Version))\]") { $start = $i; break }
}
if ($start -lt 0) { throw "CHANGELOG.md has no section for $Version. Add '## [$Version] - YYYY-MM-DD' with what changed." }

$body = @()
for ($i = $start + 1; $i -lt $lines.Count; $i++) {
  if ($lines[$i] -match '^## \[' -or $lines[$i] -match '^\[[^\]]+\]: ') { break }
  $body += $lines[$i]
}
$text = ($body -join "`n").Trim()
if (-not $text) { throw "The $Version section of CHANGELOG.md is empty." }
$text
