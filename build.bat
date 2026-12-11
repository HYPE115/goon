@echo off
rem =========================================================================
rem build.bat - Build the GOON project and copy artifacts to build/
rem =========================================================================
rem Artifacts, named with their platform and architecture:
rem
rem   build\goon-setup-windows-x64.exe   (64-bit)
rem   build\goon-setup-windows-x32.exe   (32-bit, i686)
rem   build\goon-setup-linux-x64
rem   build\goon-setup-linux-x32
rem
rem The compiler binaries are built first (the installers embed them) and stay
rem in target\; build\ only receives the four setup executables.
rem
rem The Linux binaries are cross-compiled for musl with rust-lld. They are
rem fully static (no loader, no shared library), so they run on every
rem distribution: Debian, Gentoo, Arch, Alpine, Fedora, openSUSE, NixOS, ...
rem
rem The Linux step is skipped when the target is not installed:
rem
rem   rustup target add x86_64-unknown-linux-musl
rem
rem NOTE: the website is NOT regenerated here. Build it separately.
rem =========================================================================

setlocal enabledelayedexpansion
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
    echo ERROR: cargo not found on PATH.
    echo Install Rust from https://rustup.rs/ and try again.
    exit /b 1
)

if exist "build" rmdir /s /q "build"
mkdir "build"

rem ---------------------------------- Windows ------------------------------

echo ================================================================
echo [1/8] Building goon.exe - Windows x64
echo ================================================================
cargo build --profile release --target x86_64-pc-windows-msvc
if errorlevel 1 (
    echo ERROR: goon.exe x64 build failed.
    exit /b 1
)

echo ================================================================
echo [2/8] Building goon.exe - Windows x32
echo ================================================================
cargo build --profile release_win32 --target i686-pc-windows-msvc
if errorlevel 1 (
    echo ERROR: goon.exe x86 build failed.
    exit /b 1
)

echo ================================================================
echo [3/8] Building goon-setup.exe - Windows x64
echo ================================================================
cargo build --profile release --manifest-path installer\Cargo.toml --target x86_64-pc-windows-msvc
if errorlevel 1 (
    echo ERROR: goon-setup.exe x64 build failed.
    exit /b 1
)
copy /y "installer\target\x86_64-pc-windows-msvc\release\goon-setup.exe" "build\goon-setup-windows-x64.exe" >nul

echo ================================================================
echo [4/8] Building goon-setup.exe - Windows x32
echo ================================================================
cargo build --profile release_win32 --manifest-path installer\Cargo.toml --target i686-pc-windows-msvc
if errorlevel 1 (
    echo ERROR: goon-setup.exe x86 build failed.
    exit /b 1
)
copy /y "installer\target\i686-pc-windows-msvc\release_win32\goon-setup.exe" "build\goon-setup-windows-x32.exe" >nul

rem ----------------------------------- Linux -------------------------------

echo ================================================================
echo [5/8] Building goon - Linux x64
echo ================================================================
rustup target list --installed 2>nul | findstr "x86_64-unknown-linux-musl" >nul
if errorlevel 1 (
    echo SKIP: x86_64-unknown-linux-musl is not installed.
    echo       rustup target add x86_64-unknown-linux-musl
) else (
    cargo build --profile release_linux --target x86_64-unknown-linux-musl
    if errorlevel 1 (
        echo ERROR: goon Linux build failed.
        exit /b 1
    )
)

echo ================================================================
echo [6/8] Building goon-setup - Linux x64
echo ================================================================
rustup target list --installed 2>nul | findstr "x86_64-unknown-linux-musl" >nul
if errorlevel 1 (
    echo SKIP: x86_64-unknown-linux-musl is not installed.
) else (
    cargo build --profile release_linux --manifest-path installer\Cargo.toml --target x86_64-unknown-linux-musl
    if errorlevel 1 (
        echo ERROR: goon-setup Linux build failed.
        exit /b 1
    )
    copy /y "installer\target\x86_64-unknown-linux-musl\release_linux\goon-setup" "build\goon-setup-linux-x64" >nul
)

echo ================================================================
echo [7/8] Building goon - Linux x32
echo ================================================================
rustup target list --installed 2>nul | findstr "i686-unknown-linux-musl" >nul
if errorlevel 1 (
    echo SKIP: i686-unknown-linux-musl is not installed.
    echo       rustup target add i686-unknown-linux-musl
) else (
    cargo build --profile release_linux --target i686-unknown-linux-musl
    if errorlevel 1 (
        echo ERROR: goon Linux x32 build failed.
        exit /b 1
    )
)

echo ================================================================
echo [8/8] Building goon-setup - Linux x32
echo ================================================================
rustup target list --installed 2>nul | findstr "i686-unknown-linux-musl" >nul
if errorlevel 1 (
    echo SKIP: i686-unknown-linux-musl is not installed.
) else (
    cargo build --profile release_linux --manifest-path installer\Cargo.toml --target i686-unknown-linux-musl
    if errorlevel 1 (
        echo ERROR: goon-setup Linux x32 build failed.
        exit /b 1
    )
    copy /y "installer\target\i686-unknown-linux-musl\release_linux\goon-setup" "build\goon-setup-linux-x32" >nul
)
echo.
echo ================================================================
echo BUILD COMPLETE
echo ================================================================
echo.
echo  Artifacts available at: %CD%\build\
dir /b "build"

endlocal
exit /b 0
