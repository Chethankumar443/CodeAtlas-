import os
import sys
import subprocess
import shutil
import hashlib
from pathlib import Path

ROOT_DIR = Path(__file__).resolve().parent.parent
if str(ROOT_DIR) not in sys.path:
    sys.path.insert(0, str(ROOT_DIR))

DIST_DIR = ROOT_DIR / "dist"
FRONTEND_DIR = ROOT_DIR / "frontend"
FRONTEND_DIST = FRONTEND_DIR / "dist"
SPEC_FILE = ROOT_DIR / "git_reverse.spec"
ISS_FILE = ROOT_DIR / "setup.iss"

from app._version import __version__


def ensure_frontend_built():
    """Builds the Astro static frontend into frontend/dist before PyInstaller packages it."""
    index_html = FRONTEND_DIST / "index.html"
    if index_html.exists():
        print(f"Found built Astro frontend at {FRONTEND_DIST}")
        return

    npm_cmd = shutil.which("npm.cmd") or shutil.which("npm")
    if not npm_cmd:
        print("Error: npm not found on PATH. Cannot build Astro frontend.")
        sys.exit(1)

    if not (FRONTEND_DIR / "node_modules").exists():
        print("Installing frontend npm dependencies...")
        res = subprocess.run([npm_cmd, "install"], cwd=str(FRONTEND_DIR))
        if res.returncode != 0:
            print("Error: npm install failed in frontend/!")
            sys.exit(res.returncode)

    print("Building Astro static frontend (npm run build)...")
    res = subprocess.run([npm_cmd, "run", "build"], cwd=str(FRONTEND_DIR))
    if res.returncode != 0 or not index_html.exists():
        print("Error: Astro frontend build failed!")
        sys.exit(res.returncode or 1)
    print("Astro frontend built successfully.")


def create_desktop_shortcut(target_path: Path, shortcut_name: str = "Git Reverse.lnk"):
    """Creates a Windows Desktop Shortcut pointing to the target executable (using embedded exe icon)."""
    desktop = Path(os.path.expanduser("~/Desktop"))
    if not desktop.exists():
        print(f"Notice: Desktop directory not found at {desktop}; skipping shortcut.")
        return

    shortcut_path = desktop / shortcut_name
    t_path = str(target_path).replace("'", "''")
    t_dir = str(target_path.parent).replace("'", "''")
    s_path = str(shortcut_path).replace("'", "''")

    powershell_cmd = (
        f"$WshShell = New-Object -ComObject WScript.Shell; "
        f"$Shortcut = $WshShell.CreateShortcut('{s_path}'); "
        f"$Shortcut.TargetPath = '{t_path}'; "
        f"$Shortcut.WorkingDirectory = '{t_dir}'; "
        f"$Shortcut.IconLocation = '{t_path},0'; "
        f"$Shortcut.Description = 'Git Reverse Intelligence System Desktop Application'; "
        f"$Shortcut.Save()"
    )

    print(f"Creating Desktop Shortcut: {shortcut_path} -> {target_path}")
    result = subprocess.run(["powershell", "-NoProfile", "-Command", powershell_cmd], capture_output=True, text=True)
    if result.returncode == 0:
        print("Desktop Shortcut created successfully.")
    else:
        print(f"Warning: Failed to create desktop shortcut: {result.stderr}")


def generate_sha256_checksum(target_path: Path):
    """Calculates and writes SHA256 checksum for the release executable artifact."""
    if not target_path.exists():
        return
    sha256 = hashlib.sha256()
    with open(target_path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            sha256.update(chunk)
    digest = sha256.hexdigest()
    sums_file = DIST_DIR / "SHA256SUMS.txt"
    with open(sums_file, "a", encoding="utf-8") as sf:
        sf.write(f"{digest}  {target_path.name}\n")
    print(f"Checksum generated for {target_path.name}: {digest}")


def try_compile_inno_installer():
    """Compiles setup.iss with Inno Setup if ISCC.exe is available."""
    iscc_paths = [
        "iscc",
        r"C:\Program Files (x86)\Inno Setup 6\ISCC.exe",
        r"C:\Program Files\Inno Setup 6\ISCC.exe",
    ]
    for iscc in iscc_paths:
        try:
            res = subprocess.run([iscc, str(ISS_FILE)], cwd=str(ROOT_DIR), capture_output=True, text=True)
            if res.returncode == 0:
                print("Inno Setup Installer compiled successfully: dist/GitReverse-Setup.exe")
                setup_exe = DIST_DIR / "GitReverse-Setup.exe"
                if setup_exe.exists():
                    generate_sha256_checksum(setup_exe)
                return True
        except Exception:
            continue
    print("Notice: Inno Setup (ISCC.exe) not found. Skipping setup installer compilation.")
    return False


def build():
    """Builds Astro frontend + PyInstaller executable bundle and generates release package."""
    print(f"=== Building Git Reverse Release Package v{__version__} ===")
    print(f"Project Root: {ROOT_DIR}")

    # 1. Ensure Astro frontend is built into frontend/dist
    ensure_frontend_built()

    # Reset SHA256SUMS file
    if DIST_DIR.exists():
        sums_file = DIST_DIR / "SHA256SUMS.txt"
        if sums_file.exists():
            sums_file.unlink()

    # 2. Run PyInstaller
    cmd = [sys.executable, "-m", "PyInstaller", "--clean", "--noconfirm", str(SPEC_FILE)]
    print(f"Running command: {' '.join(cmd)}")
    res = subprocess.run(cmd, cwd=str(ROOT_DIR))
    if res.returncode != 0:
        print("Error: PyInstaller build failed!")
        sys.exit(res.returncode)

    # Check output executable
    exe_path = DIST_DIR / "git-reverse.exe"

    if exe_path.exists():
        print(f"Build Success! Binary output: {exe_path}")
        generate_sha256_checksum(exe_path)
        try_compile_inno_installer()
    else:
        print("Build finished, checking dist folder contents:")
        for item in DIST_DIR.glob("*"):
            print(f" - {item}")


if __name__ == "__main__":
    build()
