# -*- mode: python ; coding: utf-8 -*-

import os
from pathlib import Path

block_cipher = None

ROOT = Path(SPECPATH).resolve()
FRONTEND_DIST = ROOT / "frontend" / "dist"
if not (FRONTEND_DIST / "index.html").exists():
    raise FileNotFoundError(
        f"Missing built Astro frontend at {FRONTEND_DIST}. "
        "Run 'npm run build' inside frontend/ (or run scripts/build_release.py) before PyInstaller."
    )

datas = [
    ('app', 'app'),
    ('frontend/dist', 'frontend/dist'),
]

# Include optional assets only if present
for opt_src, opt_dst in [('.agents', '.agents'), ('DESIGN-vercel.md', '.')]:
    if (ROOT / opt_src).exists():
        datas.append((opt_src, opt_dst))

hiddenimports = [
    'app._version',
    'app.api.main_router',
    'app.api.analysis',
    'app.api.sessions',
    'app.api.chat',
    'app.api.config',
    'app.api.health',
    'app.api.export',
    'app.core.analysis_runner',
    'app.core.taxonomy',
    'fastapi',
    'uvicorn',
    'uvicorn.logging',
    'uvicorn.loops',
    'uvicorn.loops.auto',
    'uvicorn.protocols',
    'uvicorn.protocols.http',
    'uvicorn.protocols.http.auto',
    'uvicorn.protocols.http.h11_impl',
    'uvicorn.protocols.http.httptools_impl',
    'uvicorn.protocols.websockets',
    'uvicorn.protocols.websockets.auto',
    'uvicorn.protocols.websockets.websockets_impl',
    'uvicorn.lifespan',
    'uvicorn.lifespan.on',
    'starlette',
    'starlette.applications',
    'starlette.routing',
    'starlette.staticfiles',
    'starlette.responses',
    'anyio',
    'anyio._backends._asyncio',
    'pydantic',
    'multipart',
    'h11',
    'httptools',
    'websockets',
    'openai',
    'requests',
    'sqlalchemy',
    'keyring',
    'keyring.backends',
    'keyring.backends.Windows',
    'win32ctypes',
    'jinja2',
    'sqlite3',
    'webbrowser',
    'asyncio',
]

icon_candidate = ROOT / '.agents' / 'skills' / 'favicon (1)' / 'favicon.ico'
if not icon_candidate.exists():
    icon_candidate = ROOT / 'frontend' / 'public' / 'favicon.ico'
icon_arg = str(icon_candidate) if icon_candidate.exists() else None

a = Analysis(
    ['main.py'],
    pathex=['.'],
    binaries=[],
    datas=datas,
    hiddenimports=hiddenimports,
    hookspath=[],
    hooksconfig={},
    runtime_hooks=[],
    excludes=['PySide6', 'PyQt5', 'tkinter'],
    win_no_prefer_redirects=False,
    win_private_assemblies=False,
    cipher=block_cipher,
    noarchive=False,
)

pyz = PYZ(a.pure, a.zipped_data, cipher=block_cipher)

exe = EXE(
    pyz,
    a.scripts,
    a.binaries,
    a.zipfiles,
    a.datas,
    [],
    name='git-reverse',
    debug=False,
    bootloader_ignore_signals=False,
    strip=False,
    upx=False,
    upx_exclude=[],
    runtime_tmpdir=None,
    console=False,
    icon=icon_arg,
    disable_windowed_traceback=False,
    target_arch=None,
    codesign_identity=None,
    entitlements_file=None,
)
