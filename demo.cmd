@echo off
if exist "%ProgramFiles%\LOQ-Verse\loq-verse.exe" (
    start "" "%ProgramFiles%\LOQ-Verse\loq-verse.exe" --demo
) else if exist "%~dp0target\release\loq-verse.exe" (
    start "" "%~dp0target\release\loq-verse.exe" --demo
) else (
    echo Install LOQ-Verse or build the release from source first.
    exit /b 1
)
