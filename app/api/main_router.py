"""
Git Reverse — FastAPI Main Router
Mounts all API sub-routers under the GRIS application and resolves static Astro assets
reliably across source runs, PyInstaller frozen bundles, and Electron sidecar installs.
"""
import os
import sys
from fastapi import FastAPI
from fastapi.middleware.cors import CORSMiddleware
from fastapi.staticfiles import StaticFiles

from app.api.analysis import router as analysis_router
from app.api.sessions import router as sessions_router
from app.api.chat import router as chat_router
from app.api.config import router as config_router
from app.api.health import router as health_router
from app.api.export import router as export_router


def _resolve_frontend_dist() -> str | None:
    """Locate the built Astro frontend/dist directory across source & PyInstaller frozen runs."""
    candidates: list[str] = []

    # 1. PyInstaller onefile / onedir bundle extraction directory
    meipass = getattr(sys, "_MEIPASS", None)
    if meipass:
        candidates.append(os.path.join(meipass, "frontend", "dist"))

    # 2. Next to the frozen executable (supports external override or onedir installs)
    if getattr(sys, "frozen", False):
        exe_dir = os.path.dirname(os.path.abspath(sys.executable))
        candidates.append(os.path.join(exe_dir, "frontend", "dist"))
        candidates.append(os.path.join(exe_dir, "_internal", "frontend", "dist"))

    # 3. Standard source tree relative to app/api/main_router.py
    root_dir = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
    candidates.append(os.path.join(root_dir, "frontend", "dist"))

    for path in candidates:
        if os.path.isdir(path) and os.path.isfile(os.path.join(path, "index.html")):
            return path
    return None


def create_app() -> FastAPI:
    app = FastAPI(
        title="Git Reverse Intelligence System",
        description="Repository intelligence engine — BYOK AI reverse engineering platform",
        version="1.1.0",
        docs_url="/api/docs",
        redoc_url="/api/redoc",
    )

    # CORS — allow any localhost / 127.0.0.1 dev server or dynamic Electron sidecar port
    app.add_middleware(
        CORSMiddleware,
        allow_origins=[
            "http://localhost:3000",
            "http://localhost:4321",
            "http://localhost:8000",
            "http://127.0.0.1:8000",
        ],
        allow_origin_regex=r"^https?://(localhost|127\.0\.0\.1)(:\d+)?$",
        allow_credentials=True,
        allow_methods=["*"],
        allow_headers=["*"],
    )

    # Mount API routers
    app.include_router(analysis_router)
    app.include_router(sessions_router)
    app.include_router(chat_router)
    app.include_router(config_router)
    app.include_router(health_router)
    app.include_router(export_router)

    # Serve built Astro frontend as static files
    frontend_dist = _resolve_frontend_dist()
    if frontend_dist:
        app.mount("/", StaticFiles(directory=frontend_dist, html=True), name="frontend")
    else:
        @app.get("/")
        async def root():
            return {
                "app": "Git Reverse Intelligence System",
                "version": "1.1.0",
                "status": "API only — run 'npm run build' in frontend/ to serve the UI",
                "api_docs": "/api/docs",
            }

    return app
