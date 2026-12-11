@echo off
rem =========================================================================
rem benchmark.bat - Compare GOON vs Python vs Node.js
rem =========================================================================
rem Runs the same algorithms in GOON, Python and Node.js N times each, then
rem prints a per-algorithm table with the best run and the average.
rem
rem   benchmark.bat        (5 runs)
rem   benchmark.bat 10     (10 runs)
rem
rem Algorithms: fibonacci, bubble sort, matrix multiply, count primes and
rem string concatenation. The benchmark programs live in benchmark\
rem (bench_goon.goon, bench_python.py, bench_node.js, report.goon).
rem =========================================================================

setlocal enabledelayedexpansion
cd /d "%~dp0"

set "GOON_EXE=target\release\goon.exe"
set "RUNS=5"
if not "%~1"=="" set "RUNS=%~1"

if not exist "%GOON_EXE%" (
    echo ERROR: %GOON_EXE% not found. Run build.bat first.
    exit /b 1
)

where python >nul 2>nul
if errorlevel 1 (
    echo ERROR: python not found on PATH.
    exit /b 1
)

where node >nul 2>nul
if errorlevel 1 (
    echo ERROR: node not found on PATH.
    exit /b 1
)

set "PYVER="
for /f "delims=" %%v in ('python --version 2^>^&1') do set "PYVER=%%v"
set "NODEVER="
for /f "delims=" %%v in ('node --version 2^>^&1') do set "NODEVER=%%v"

echo =========================================================================
echo  GOON BENCHMARK
echo -------------------------------------------------------------------------
echo  date    : %DATE% %TIME%
echo  cpu     : %PROCESSOR_IDENTIFIER%
echo  goon    : %GOON_EXE%
echo  python  : !PYVER!
echo  node    : !NODEVER!
echo =========================================================================
echo.

set "TMPD=%TEMP%\goon-bench-%RANDOM%%RANDOM%"
if exist "%TMPD%" rmdir /s /q "%TMPD%"
mkdir "%TMPD%"

copy /y "benchmark\bench_goon.goon" "%TMPD%\bench.goon" >nul
copy /y "benchmark\bench_python.py" "%TMPD%\bench.py" >nul
copy /y "benchmark\bench_node.js" "%TMPD%\bench.js" >nul

type nul > "%TMPD%\goon.txt"
type nul > "%TMPD%\py.txt"
type nul > "%TMPD%\node.txt"

echo Warm-up (not measured)...
"%GOON_EXE%" "%TMPD%\bench.goon" >nul 2>nul
python "%TMPD%\bench.py" >nul 2>nul
node "%TMPD%\bench.js" >nul 2>nul

echo.
echo Running %RUNS% measured runs per language...
for /l %%i in (1,1,%RUNS%) do (
    "%GOON_EXE%" "%TMPD%\bench.goon" >> "%TMPD%\goon.txt" 2>nul
    python "%TMPD%\bench.py" >> "%TMPD%\py.txt" 2>nul
    node "%TMPD%\bench.js" >> "%TMPD%\node.txt" 2>nul
    echo   run %%i/%RUNS%
)

"%GOON_EXE%" "benchmark\report.goon" "%TMPD%" %RUNS%

rmdir /s /q "%TMPD%"

endlocal
exit /b 0
