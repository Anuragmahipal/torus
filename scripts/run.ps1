param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$Args
)

Set-Location (Split-Path -Parent $PSScriptRoot)
cargo run -p torus -- $Args
