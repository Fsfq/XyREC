$ErrorActionPreference = "Stop"

$Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$Dist = Join-Path $Root "dist"
$DataDir = Join-Path $Dist "data"
$BuildTmp = Join-Path $env:LOCALAPPDATA "recx_build_tmp"
$CargoTarget = Join-Path $env:LOCALAPPDATA "recx_cargo_target"

function Find-ToolchainBin($EnvOverride, $ExeName, $WinGetPattern, $SubPath) {
    if ($EnvOverride -and (Test-Path (Join-Path $EnvOverride $ExeName))) { return $EnvOverride }
    $cmd = Get-Command $ExeName -ErrorAction SilentlyContinue
    if ($cmd) { return (Split-Path -Parent $cmd.Source) }
    $pkgRoot = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
    if (Test-Path $pkgRoot) {
        $match = Get-ChildItem -Path $pkgRoot -Directory -Filter $WinGetPattern -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending |
            ForEach-Object { Join-Path $_.FullName $SubPath } |
            Where-Object { Test-Path (Join-Path $_ $ExeName) } |
            Select-Object -First 1
        if ($match) { return $match }
    }
    return $null
}

$WinLibsBin = Find-ToolchainBin $env:WINLIBS_BIN "gcc.exe" "BrechtSanders.WinLibs*" "mingw64\bin"
$LlvmMinGwBin = Find-ToolchainBin $env:LLVM_MINGW_BIN "clang++.exe" "MartinStorsjo.LLVM-MinGW*" "bin"
if (-not $LlvmMinGwBin) {
    $pkgRoot = Join-Path $env:LOCALAPPDATA "Microsoft\WinGet\Packages"
    $match = Get-ChildItem -Path $pkgRoot -Directory -Filter "MartinStorsjo.LLVM-MinGW*" -ErrorAction SilentlyContinue |
        ForEach-Object { Get-ChildItem -Path $_.FullName -Directory -Filter "llvm-mingw-*" -ErrorAction SilentlyContinue } |
        ForEach-Object { Join-Path $_.FullName "bin" } |
        Where-Object { Test-Path (Join-Path $_ "clang++.exe") } |
        Select-Object -First 1
    if ($match) { $LlvmMinGwBin = $match }
}
if (-not $WinLibsBin) { throw "WinLibs mingw64\bin not found (set WINLIBS_BIN or add gcc to PATH)" }
if (-not $LlvmMinGwBin) { throw "LLVM-MinGW bin not found (set LLVM_MINGW_BIN or add clang++ to PATH)" }

$FlutterRoot = Split-Path -Parent (Split-Path -Parent (Get-Command flutter -ErrorAction Stop).Source)
$FlutterEngineRel = Join-Path $FlutterRoot "bin\cache\artifacts\engine\windows-x64-release"
$FlutterEngineBase = Join-Path $FlutterRoot "bin\cache\artifacts\engine\windows-x64"

if (-not (Test-Path "$LlvmMinGwBin\clang++.exe")) {
    throw "LLVM-MinGW clang++ not found at $LlvmMinGwBin"
}
if (-not (Test-Path "$FlutterEngineRel\flutter_windows.dll")) {
    Write-Host "[0/4] Precaching Flutter Windows release engine..."
    & flutter precache --windows
}

New-Item -ItemType Directory -Force -Path $BuildTmp | Out-Null

Write-Host "[1/4] Building native Rust engine (recx_engine.dll)..."
$origPath = $env:PATH
try {
    $env:PATH = "$WinLibsBin;$origPath"
    $env:CARGO_TARGET_DIR = $CargoTarget
    $env:CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER = "$LlvmMinGwBin\x86_64-w64-mingw32-clang.exe"

    Push-Location (Join-Path $Root "rust\recx_engine")
    try {
        $gnuCargo = "$env:USERPROFILE\.rustup\toolchains\nightly-x86_64-pc-windows-gnu\bin\cargo.exe"
        $gnuRustc = "$env:USERPROFILE\.rustup\toolchains\nightly-x86_64-pc-windows-gnu\bin\rustc.exe"
        $msvcCargo = "$env:USERPROFILE\.rustup\toolchains\nightly-x86_64-pc-windows-msvc\bin\cargo.exe"
        if (Test-Path $gnuCargo) {
            & $gnuCargo build --release --target x86_64-pc-windows-gnullvm
        } else {
            & cargo build --release --target x86_64-pc-windows-gnullvm
        }
        if ($LASTEXITCODE -ne 0 -and (Test-Path $msvcCargo) -and (Test-Path $gnuRustc)) {
            Write-Host "  (fallback: msvc cargo + gnu rustc)"
            $env:RUSTC = $gnuRustc
            & $msvcCargo build --release --target x86_64-pc-windows-gnullvm
        }
        if ($LASTEXITCODE -ne 0) { throw "Rust build failed" }
    } finally {
        Pop-Location
    }
} finally {
    $env:PATH = $origPath
    Remove-Item Env:RUSTC -ErrorAction SilentlyContinue
}

if (Test-Path $Dist) {
    Remove-Item -Recurse -Force $Dist
}
New-Item -ItemType Directory -Force -Path $Dist, $DataDir | Out-Null
Copy-Item -Force "$CargoTarget\x86_64-pc-windows-gnullvm\release\recx_engine.dll" "$Dist\recx_engine.dll"

Write-Host "[2/4] Assembling Flutter AOT release bundle (app.so + flutter_assets)..."
$AssembleOut = Join-Path $BuildTmp "flutter_out"
if (Test-Path $AssembleOut) {
    Remove-Item -Recurse -Force $AssembleOut
}
New-Item -ItemType Directory -Force -Path $AssembleOut | Out-Null

# ASCII-линк
$AsciiLink = Join-Path $env:LOCALAPPDATA "recx_ascii_link"
if (Test-Path $AsciiLink) {
    cmd /c rmdir "$AsciiLink" | Out-Null
}
cmd /c mklink /J "$AsciiLink" "$Root" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "Failed to create ASCII junction at $AsciiLink" }

Push-Location $AsciiLink
& flutter assemble `
    "--output=$AssembleOut" `
    "-dTargetPlatform=windows-x64" `
    "-dTargetFile=lib/main.dart" `
    "-dBuildMode=release" `
    "-dTreeShakeIcons=false" `
    release_bundle_windows-x64_assets
$assembleExit = $LASTEXITCODE
Pop-Location
if ($assembleExit -ne 0) { throw "flutter assemble failed" }

Write-Host "[3/4] Packaging Flutter runtime + assets into dist/..."
Copy-Item -Force "$FlutterEngineRel\flutter_windows.dll" "$Dist\flutter_windows.dll"
Copy-Item -Force "$FlutterEngineBase\icudtl.dat" "$DataDir\icudtl.dat"

$AppSoSrc = Join-Path $AssembleOut "windows\app.so"
if (-not (Test-Path $AppSoSrc)) {
    $AppSoSrc = (Get-ChildItem -Path $AssembleOut -Recurse -Filter "app.so" | Select-Object -First 1).FullName
}
if (-not $AppSoSrc) { throw "app.so not found in $AssembleOut" }
Copy-Item -Force $AppSoSrc "$DataDir\app.so"

$AssetsDst = Join-Path $DataDir "flutter_assets"
if (Test-Path $AssetsDst) { Remove-Item -Recurse -Force $AssetsDst }
Copy-Item -Recurse -Force (Join-Path $AssembleOut "flutter_assets") $AssetsDst

Write-Host "[4/4] Compiling native Win32 Flutter host runner (xyrec.exe) with LLVM-MinGW clang++..."
$env:PATH = "$LlvmMinGwBin;$origPath"
$RunnerSrc = Join-Path $AsciiLink "native_runner\main.cpp"
$RunnerExeTmp = Join-Path $BuildTmp "xyrec.exe"
$RunnerExe = Join-Path $Dist "xyrec.exe"

$RunnerRc = Join-Path $AsciiLink "native_runner\recx.rc"
$RunnerRes = Join-Path $BuildTmp "recx_res.o"
Push-Location (Join-Path $AsciiLink "native_runner")
& "$LlvmMinGwBin\llvm-windres.exe" "$RunnerRc" -O coff -o "$RunnerRes"
$resExit = $LASTEXITCODE
Pop-Location
if ($resExit -ne 0) { throw "windres failed" }

& "$LlvmMinGwBin\clang++.exe" `
    -std=c++17 -O2 -DNDEBUG -ffunction-sections -fdata-sections -municode -mwindows -static "-Wl,--gc-sections" -s `
    "-I$FlutterEngineRel" `
    "$RunnerSrc" `
    "$RunnerRes" `
    "$FlutterEngineRel\flutter_windows.dll.lib" `
    -lgdiplus -ldwmapi -lole32 -lshell32 -luser32 -lgdi32 `
    -o "$RunnerExeTmp"

if ($LASTEXITCODE -ne 0) { throw "clang++ runner build failed" }
Copy-Item -Force "$RunnerExeTmp" "$RunnerExe"

Write-Host "[5/6] Compiling custom monochrome uninstaller (uninstall.exe)..."
$ReleaseDir = Join-Path $Root "release"
New-Item -ItemType Directory -Force -Path $ReleaseDir | Out-Null

$UninstSrc = Join-Path $AsciiLink "installer\uninstaller.cpp"
$UninstTmp = Join-Path $BuildTmp "uninstall.exe"
$UninstExe = Join-Path $Dist "uninstall.exe"

& "$LlvmMinGwBin\clang++.exe" `
    -std=c++17 -O2 -DNDEBUG -ffunction-sections -fdata-sections -municode -mwindows -static "-Wl,--gc-sections" -s `
    "-I$(Join-Path $AsciiLink 'installer')" `
    "$UninstSrc" `
    "$RunnerRes" `
    -lgdiplus -ldwmapi -lole32 -lshell32 -luser32 -lgdi32 -luuid -ladvapi32 `
    -o "$UninstTmp"
if ($LASTEXITCODE -ne 0) { throw "uninstaller build failed" }
Copy-Item -Force "$UninstTmp" "$UninstExe"

$PubspecLine = Select-String -Path (Join-Path $Root "pubspec.yaml") -Pattern "^version:\s*([0-9.]+)" | Select-Object -First 1
$AppVersion = if ($PubspecLine) { $PubspecLine.Matches[0].Groups[1].Value } else { "0.1.6" }

Write-Host "[6/6] Compiling & packing single-file setup v$AppVersion (release/XyREC_Setup.exe)..."
$InstSrc = Join-Path $AsciiLink "installer\installer.cpp"
$InstStubTmp = Join-Path $BuildTmp "setup_stub.exe"
$PackerSrc = Join-Path $AsciiLink "installer\packer.cpp"
$PackerExe = Join-Path $BuildTmp "packer.exe"
$SetupTmp = Join-Path $BuildTmp "XyREC_Setup.exe"
$SetupOut = Join-Path $ReleaseDir "XyREC_Setup.exe"

& "$LlvmMinGwBin\clang++.exe" `
    -std=c++17 -O2 -DNDEBUG -ffunction-sections -fdata-sections -municode -mwindows -static "-Wl,--gc-sections" -s `
    "-DXYREC_VERSION_W=L\`"$AppVersion\`"" `
    "-I$(Join-Path $AsciiLink 'installer')" `
    "$InstSrc" `
    "$RunnerRes" `
    -lgdiplus -ldwmapi -lole32 -lshell32 -luser32 -lgdi32 -luuid -ladvapi32 -lcabinet `
    -o "$InstStubTmp"
if ($LASTEXITCODE -ne 0) { throw "installer stub build failed" }

& "$LlvmMinGwBin\clang++.exe" `
    -std=c++17 -O2 -municode -static `
    "$PackerSrc" `
    -lcabinet `
    -o "$PackerExe"
if ($LASTEXITCODE -ne 0) { throw "packer build failed" }

& "$PackerExe" "$InstStubTmp" "$Dist" "$SetupTmp"
if ($LASTEXITCODE -ne 0) { throw "packer failed" }
Copy-Item -Force "$SetupTmp" "$SetupOut"

Write-Host ""
Write-Host "Build complete!"
Write-Host "  App:       $RunnerExe"
Write-Host "  Setup:     $SetupOut"
Get-ChildItem $Dist | Select-Object Name, Length | Format-Table -AutoSize
Get-ChildItem $ReleaseDir | Select-Object Name, Length | Format-Table -AutoSize
