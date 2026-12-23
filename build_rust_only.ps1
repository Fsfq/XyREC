$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$OutDir = Join-Path $Root "dist_rust"
$CargoTarget = Join-Path $env:LOCALAPPDATA "recx_cargo_target"

$WinLibsBin = "C:\Users\ezik0\AppData\Local\Microsoft\WinGet\Packages\BrechtSanders.WinLibs.POSIX.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\mingw64\bin"
$LlvmMinGwBin = "C:\Users\ezik0\AppData\Local\Microsoft\WinGet\Packages\MartinStorsjo.LLVM-MinGW.UCRT_Microsoft.Winget.Source_8wekyb3d8bbwe\llvm-mingw-20261020-ucrt-x86_64\bin"

New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$env:PATH = "$WinLibsBin;$env:PATH"
$env:CARGO_TARGET_DIR = $CargoTarget
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = "$LlvmMinGwBin\x86_64-w64-mingw32-clang.exe"

Write-Host "[1/1] Building full-Rust XyREC (xyrec.exe)..."
Push-Location (Join-Path $Root "rust\xyrec_app")
& cargo build --release --target x86_64-pc-windows-gnullvm
if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
Pop-Location

Copy-Item -Force "$CargoTarget\x86_64-pc-windows-gnullvm\release\xyrec.exe" "$OutDir\xyrec.exe"
Write-Host "Build complete: $OutDir\xyrec.exe"
Get-ChildItem $OutDir | Format-Table Name, Length -AutoSize
