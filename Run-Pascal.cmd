@echo off
setlocal
rem ---------------------------------------------------------------
rem  Pascal (GTX 10) launcher for this package.
rem
rem  First time:  Run-Pascal.cmd "F:\Games\YourGameFolder"
rem  After that:  Run-Pascal.cmd            (the folder is remembered)
rem
rem  Everything below is optional; the defaults are experimental for a
rem  GTX 1070. Edit the values, not the commands.
rem ---------------------------------------------------------------

set "GAME=%~1"
set "LARP_RESOLUTION=%~2"

rem A folder, or the executable itself, or nothing (use the imported one).
if defined GAME (
    if exist "%GAME%\" (
        set "GAMEDIR=%GAME%"
    ) else (
        set "GAMEDIR=%~dp1"
    )
) else (
    if exist "%~dp0game-path.txt" (
        for /f "usebackq delims=" %%p in (`powershell -NoProfile -Command "(Get-Content '%~dp0game-path.txt' -Raw | ConvertFrom-Json).folder"`) do set "GAMEDIR=%%p"
    )
)

if not defined GAMEDIR (
    echo.
    echo   Usage: Run-Pascal.cmd "F:\Games\YourGameFolder"
    echo          or:  Run-Pascal.cmd "F:\Games\YourGameFolder\game_scarlett_master.exe"
    echo          or:  .\scripts\import-game.ps1 "F:\Games\YourGameFolder"   ^(once^)
    echo.
    pause
    exit /b 1
)

set "GAME_EXE=%GAMEDIR%\game_scarlett_master.exe"
if not exist "%GAME_EXE%" (
    echo   No game_scarlett_master.exe in "%GAMEDIR%"
    echo   Point this at the folder that holds it, or run .\scripts\import-game.ps1
    pause
    exit /b 1
)

if "%LARP_RESOLUTION%"=="" set "LARP_RESOLUTION=1920x1080"

rem --- runtimes beside the exe -------------------------------------
if exist "%~dp0fsr\amd_fidelityfx_loader_dx12.dll" set "LARP_FSR_PATH=%~dp0fsr"
if exist "%~dp0dlss\sl.interposer.dll" set "LARP_DLSS_PATH=%~dp0dlss"
if exist "%~dp0streamline\sl.interposer.dll" set "LARP_STREAMLINE_DIR=%~dp0streamline"

rem --- picture -----------------------------------------------------
rem  GTX 1070 Balanced. Measure the rendered rate before enabling 2x.
set "LARP_UPSCALER=fsr"
set "LARP_UPSCALER_SCALE=0.58"
set "LARP_SHARPENING=0.4"
set "LARP_TEXTURE_DETAIL=0"
set "LARP_SUBRENDER_WORKERS=5"
set "LARP_IN_WORLD_PIPELINE_WORKERS=1"
set "LARP_HOST_RAM_FLOOR_MB=2048"
set "LARP_DRAW_SCALE=90%%"
set "LARP_CROWD_DENSITY=50%%"
set "LARP_TRAFFIC_DENSITY=50%%"
set "LARP_MVFG_PREWARM=1"
set "LARP_FRAME_GENERATOR=mvfg"
set "LARP_FRAME_GENERATION=off"
set "LARP_FG_HUDLESS=1"
set "LARP_FG_TURN_RESET=8"
rem  Distant shadow cascades drop their mesh draws: free frames (measured).
set "LARP_SKIP_SHADOW_MESH=far"
set "LARP_FRAME_RATE=30"
set "LARP_REFLEX=on"
set "LARP_DISPLAY_MODE=borderless"
set "LARP_PROMPTS=xbox"
set "LARP_FIRST_PERSON=0"

rem --- light -------------------------------------------------------
rem  The indirect-light stand-in. Without these three the resolve never runs
rem  and interiors go dark (and a CPU-read water target can abort the layer).
set "LARP_AMBIENT=0.8"
set "LARP_AMBIENT_ASIDE=1"
if exist "%~dp0ambient-live.txt" set "LARP_AMBIENT_LIVE=%~dp0ambient-live.txt"

rem --- no ray-tracing hardware ---------------------------------------
rem  On a card below ray-tracing tier 1.1 the layer makes every substituted
rem  ray-tracing site miss by itself, so the lighting passes still run. These
rem  three indirect-light programs walk structures nothing builds: skipping
rem  them avoids the white grain they leave indoors.
set "LARP_SKIP_PIPELINES=f22a76fcb967ee59,b58eb3ca6ee46427,f607780aa8e502d0"

rem --- intro -------------------------------------------------------
rem  Straight to the menu: the intro movie is skipped, story cutscenes
rem  are not. Set to 0 to watch the intro. LARP_SKIP_BINK=1 would skip
rem  every movie, including cutscenes.
set "LARP_SKIP_INTRO=1"

rem --- diagnostics -------------------------------------------------
set "LARP_HITCH_MS=70"

"%~dp0vodka.exe" run "%GAME_EXE%" --execute --console series-s
exit /b %ERRORLEVEL%
