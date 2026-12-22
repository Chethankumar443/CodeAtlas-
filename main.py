"""
Git Reverse Intelligence System — Application Entrypoint
Launches the FastAPI server and opens the desktop UI in the default browser (or runs as an Electron sidecar).
"""
import sys
import os
import socket
import logging
import argparse
import webbrowser
import threading
import time
from pathlib import Path

# Ensure project root / frozen bundle root is in python path
if getattr(sys, "frozen", False):
    _BASE_DIR = getattr(sys, "_MEIPASS", os.path.dirname(sys.executable))
else:
    _BASE_DIR = os.path.dirname(os.path.abspath(__file__))

if _BASE_DIR not in sys.path:
    sys.path.insert(0, _BASE_DIR)


def _configure_safe_stdio() -> Path | None:
    """
    In PyInstaller windowed executables (console=False), sys.stdout and sys.stderr are None.
    Redirect them to a local log file (or os.devnull) so print() and uvicorn logging never crash
    with AttributeError: 'NoneType' object has no attribute 'isatty'.
    """
    if sys.stdout is not None and sys.stderr is not None:
        return None

    log_dir = Path(os.getenv("LOCALAPPDATA") or os.path.expanduser("~")) / "GitReverse" / "logs"
    try:
        log_dir.mkdir(parents=True, exist_ok=True)
        log_file = log_dir / "gris.log"
        stream = open(log_file, "a", encoding="utf-8", buffering=1)
        if sys.stdout is None:
            sys.stdout = stream
        if sys.stderr is None:
            sys.stderr = stream
        return log_file
    except Exception:
        devnull = open(os.devnull, "w", encoding="utf-8")
        if sys.stdout is None:
            sys.stdout = devnull
        if sys.stderr is None:
            sys.stderr = devnull
        return None


_LOG_FILE = _configure_safe_stdio()

from app._version import __version__, __app_name__


def _find_available_port(host: str, preferred_port: int) -> int:
    """Returns preferred_port if available, otherwise allocates a free ephemeral port."""
    if preferred_port > 0:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            try:
                s.bind((host, preferred_port))
                return preferred_port
            except OSError:
                pass
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind((host, 0))
        return s.getsockname()[1]


def parse_args():
    parser = argparse.ArgumentParser(
        prog="gitreverse",
        description="Git Reverse Intelligence System (GRIS) — Repository Intelligence Platform",
    )
    parser.add_argument(
        "-v", "--version", action="version", version=f"{__app_name__} v{__version__}"
    )
    parser.add_argument(
        "--reset-setup",
        action="store_true",
        help="Reset first-run onboarding wizard preferences",
    )
    parser.add_argument(
        "--host",
        default="127.0.0.1",
        help="Host to bind the server to (default: 127.0.0.1)",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=8000,
        help="Port to bind the server to (default: 8000; 0 = auto-select free port)",
    )
    parser.add_argument(
        "--no-browser",
        action="store_true",
        help="Don't open browser automatically (used by Electron sidecar mode)",
    )
    return parser.parse_args()


def open_browser_when_ready(host: str, port: int, delay: float = 1.5):
    """Opens the app in the default browser after the server starts."""
    time.sleep(delay)
    webbrowser.open(f"http://{host}:{port}")


def main():
    args = parse_args()

    if args.reset_setup:
        from app.services.secrets import SecretsManager
        config = SecretsManager.load_config()
        config["first_run_complete"] = False
        SecretsManager.save_config(config)
        print("First-run onboarding state reset successfully.", flush=True)
        return

    from app.api.main_router import create_app
    import uvicorn

    app = create_app()

    host = args.host
    port = _find_available_port(host, args.port)

    print(f"\n{'='*56}", flush=True)
    print(f"  {__app_name__} v{__version__}", flush=True)
    print(f"  Repository Intelligence System", flush=True)
    print(f"  Server: http://{host}:{port}", flush=True)
    print(f"  API Docs: http://{host}:{port}/api/docs", flush=True)
    print(f"GRIS_PORT={port}", flush=True)
    print(f"{'='*56}\n", flush=True)

    # Open browser in background thread after server starts
    if not args.no_browser:
        t = threading.Thread(
            target=open_browser_when_ready,
            args=(host, port),
            daemon=True,
        )
        t.start()

    # Disable uvicorn's TTY-dependent default logging config when running as a windowed exe
    log_config = None if getattr(sys, "frozen", False) else uvicorn.config.LOGGING_CONFIG
    if getattr(sys, "frozen", False):
        logging.basicConfig(level=logging.WARNING, format="%(asctime)s %(levelname)s %(name)s: %(message)s")

    uvicorn.run(
        app,
        host=host,
        port=port,
        log_level="warning",
        access_log=False,
        log_config=log_config,
    )


if __name__ == "__main__":
    main()
