[CmdletBinding()]
param(
    [ValidateSet('Quick', 'Full', 'Release')]
    [string] $Mode = 'Quick',
    [switch] $Offline
)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$originalPath = $env:Path
$originalCargo = $env:CARGO_HOME
$originalRustup = $env:RUSTUP_HOME
$originalOffline = $env:CARGO_NET_OFFLINE
$originalPnpmOffline = $env:npm_config_offline

function Invoke-Check([string] $Name, [scriptblock] $Command) {
    Write-Host "Checking $Name"
    $timer = [Diagnostics.Stopwatch]::StartNew()
    & $Command
    if ($LASTEXITCODE -ne 0) { throw "$Name failed ($LASTEXITCODE)" }
    Write-Host "$Name passed in $($timer.Elapsed.TotalSeconds.ToString('F1')) s"
}

Push-Location $root
try {
    if (Test-Path '.tools/cargo/bin/rustup.exe') {
        . "$PSScriptRoot/local-rust.ps1"
    }
    if ($Offline) {
        $env:CARGO_NET_OFFLINE = 'true'
        $env:npm_config_offline = 'true'
    }
    $node = node --version
    $pnpm = pnpm --version
    $package = Get-Content package.json -Raw | ConvertFrom-Json
    if ($node -ne "v$(Get-Content .node-version)" -or "pnpm@$pnpm" -ne $package.packageManager) {
        throw "Tool version mismatch: Node $node, pnpm $pnpm"
    }
    Write-Host "Node $node, pnpm $pnpm"
    Invoke-Check 'Rust' { rustc -Vv }
    Invoke-Check 'Formatting' { cargo fmt --all -- --check }
    Invoke-Check 'Clippy' { cargo clippy --workspace --all-targets --locked -- -D warnings }
    Invoke-Check 'TypeScript' { pnpm --filter @telecom-toolbox/desktop run typecheck }
    if ($Mode -ne 'Quick') {
        Invoke-Check 'Knowledge' { node --test scripts/knowledge/knowledge.test.mjs }
        Invoke-Check 'Dependency boundaries' { node scripts/boundaries.mjs }
        Invoke-Check 'Rust tests' { cargo test --workspace --locked }
        Invoke-Check 'React' { pnpm --filter @telecom-toolbox/desktop run test }
        Invoke-Check 'Frontend build' { pnpm --filter @telecom-toolbox/desktop run build }
        Invoke-Check 'Desktop build' { cargo build --workspace --locked --features custom-protocol }
    }
    if ($Mode -eq 'Release') {
        Invoke-Check 'Installer' { pnpm --filter @telecom-toolbox/desktop exec tauri build -- --locked }
        throw 'Release blocked pending Phase 7 Windows 10/11 offline installation evidence.'
    }
} finally {
    Pop-Location
    $env:Path = $originalPath
    $env:CARGO_HOME = $originalCargo
    $env:RUSTUP_HOME = $originalRustup
    $env:CARGO_NET_OFFLINE = $originalOffline
    $env:npm_config_offline = $originalPnpmOffline
}
