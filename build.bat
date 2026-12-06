@echo off
rem Build the GOON installer (goon-setup.exe).
rem
rem   build.bat
rem
rem Builds the release runtime first, then the installer crate that embeds it
rem (with the examples, the standard library and the self-hosted sources), and
rem copies the result to the repository root.

setlocal
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo error: cargo was not found on PATH.
  echo Install Rust from https://rustup.rs/ and try again.
  exit /b 1
)

echo [1/3] building goon.exe ^(release^)...
cargo build --release
if errorlevel 1 (
  echo error: the goon build failed.
  exit /b 1
)

echo [2/3] building goon-setup.exe...
cargo build --release --manifest-path installer\Cargo.toml
if errorlevel 1 (
  echo error: the installer build failed.
  exit /b 1
)

set "SETUP=installer\target\release\goon-setup.exe"
if not exist "%SETUP%" (
  echo error: %SETUP% was not produced.
  exit /b 1
)

echo [3/3] copying the installer to goon-setup.exe...
copy /y "%SETUP%" "goon-setup.exe" >nul
if errorlevel 1 (
  echo error: cannot write goon-setup.exe ^(is it running?^).
  exit /b 1
)

echo done: %CD%\goon-setup.exe
endlocal
