$toolRoot = Join-Path (Split-Path $PSScriptRoot) '.tools'
if (!(Test-Path "$toolRoot/cargo/bin/rustup.exe")) {
    throw 'Project-local rustup is missing. Use the system Rust installation instead.'
}
$env:CARGO_HOME = "$toolRoot\cargo"
$env:RUSTUP_HOME = "$toolRoot\msvc"
$env:Path = "$toolRoot\cargo\bin;$env:Path"
if (Test-Path "$toolRoot/mirror/config.toml") {
    $env:CARGO_HOME = "$toolRoot\mirror"
}
