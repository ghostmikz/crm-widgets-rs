# CRM widgets (Rust)

Rust + Slint rewrite of the PowerShell CRM widgets. Work in progress: only the "Up next" (meetings) widget so far, to measure memory and smoothness before porting the rest.

Reads the same settings as the PowerShell version: `%APPDATA%\CrmWidgets` (or `CRMW_DATA`), the encrypted `key.dat`, `state.json` (`empId`, `caPath`) and the root certificate `RetailLocalCRM-RootCA.pem`.

## Build (from Linux)

    sudo apt install gcc-mingw-w64-x86-64
    rustup target add x86_64-pc-windows-gnu
    cargo build --release --target x86_64-pc-windows-gnu

The exe is `target/x86_64-pc-windows-gnu/release/crm-widgets-rs.exe`.

Uses [Slint](https://slint.dev) under its royalty-free license.
