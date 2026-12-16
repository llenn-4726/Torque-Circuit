@echo off
rem Torque Circuit: lets other computers on the local network join a game
rem hosted on this PC (inbound TCP port 47820, private networks only).
rem Run it once; it asks for administrator rights. Undo: run it with "remove".

net session >nul 2>&1
if errorlevel 1 (
    if "%~1"=="" (
        powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    ) else (
        powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -ArgumentList '%~1' -Verb RunAs"
    )
    exit /b
)

netsh advfirewall firewall delete rule name="Torque Circuit" >nul 2>&1
if /i "%~1"=="remove" (
    echo Regle "Torque Circuit" supprimee.
    pause
    exit /b
)
netsh advfirewall firewall add rule name="Torque Circuit" dir=in action=allow protocol=TCP localport=47820 profile=private,domain
if errorlevel 1 (
    echo Echec : la regle de pare-feu n'a pas pu etre ajoutee.
) else (
    echo Pare-feu ouvert : port TCP 47820, reseaux prives.
    echo Les autres joueurs du reseau local peuvent rejoindre vos parties.
)
pause
