# Running Torus

## Prerequisites

- Rust toolchain with `cargo` and `rustup`
- SQLite is bundled through `rusqlite`
- MSYS2 with the Mingw64 toolchain so Cargo can use the `x86_64-pc-windows-gnu` target

## Install Rust On Windows

`cargo` is not installed through `pip`. Install the Rust toolchain instead:

```powershell
winget install Rustlang.Rustup
```

If `winget` is unavailable, install Rust from <https://rustup.rs/> and reopen PowerShell after the installer finishes.

To satisfy the Windows linker requirement, install MSYS2 and the Mingw64 toolchain:

```powershell
winget install MSYS2.MSYS2
```

Then install the Mingw toolchain inside MSYS2:

```powershell
& 'C:\msys64\usr\bin\bash.exe' -lc 'pacman -S --noconfirm --needed mingw-w64-x86_64-toolchain'
```

Verify the install:

```powershell
cargo --version
rustup --version
```

If you want to skip PATH setup entirely in the current window, run the tool by full path:

```powershell
& "$env:USERPROFILE\.cargo\bin\cargo.exe" build
```

## Build

```powershell
cargo build
```

## Run

```powershell
cargo run -p torus -- --help
cargo run -p torus -- init
cargo run -p torus -- index .
cargo run -p torus -- search "authentication middleware"
cargo run -p torus -- explain src/main.rs
cargo run -p torus -- ask "how does the retry logic work?"
```

## PowerShell helper

```powershell
.\scripts\run.ps1 -- --help
```
