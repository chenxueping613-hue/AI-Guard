$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
python -m PyInstaller --noconfirm --clean --console --hide-console hide-early --noupx --name AI-Guard --hidden-import pystray._win32 --hidden-import win32timezone --add-data "assets;assets" --add-data "panel.js;." --add-data "radar.js;." --add-data "radar.css;." --add-data "panel.html;." --add-data "panel.css;." shell_ui.py
if ($LASTEXITCODE) { throw 'PyInstaller failed' }
python bundle_licenses.py
if ($LASTEXITCODE) { throw "License collection failed" }
if (!$env:ISCC) { $env:ISCC = 'ISCC.exe' }
& $env:ISCC setup.iss
if ($LASTEXITCODE) { throw 'Installer build failed' }
