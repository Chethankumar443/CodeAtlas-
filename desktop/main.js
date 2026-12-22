const { app, BrowserWindow, ipcMain, dialog } = require('electron');
const path = require('path');
const fs = require('fs');
const http = require('http');
const net = require('net');
const { format: formatUrl } = require('url');
const { spawn } = require('child_process');

let mainWindow = null;
let sidecarProc = null;

function findFreePort(preferred = 8000) {
  return new Promise((resolve) => {
    const server = net.createServer();
    server.unref();
    server.on('error', () => {
      const fallback = net.createServer();
      fallback.unref();
      fallback.listen(0, '127.0.0.1', () => {
        const port = fallback.address().port;
        fallback.close(() => resolve(port));
      });
    });
    server.listen(preferred, '127.0.0.1', () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

function resolveSidecarCommand(port) {
  const commonArgs = ['--no-browser', '--host', '127.0.0.1', '--port', String(port)];

  // 1. Packaged Electron app -> resources/sidecar/git-reverse.exe
  if (app.isPackaged) {
    const packagedExe = path.join(process.resourcesPath, 'sidecar', 'git-reverse.exe');
    if (fs.existsSync(packagedExe)) {
      return { cmd: packagedExe, args: commonArgs, cwd: path.dirname(packagedExe) };
    }
  }

  // 2. Local repo build -> ../dist/git-reverse.exe
  const repoRoot = path.resolve(__dirname, '..');
  const localExe = path.join(repoRoot, 'dist', 'git-reverse.exe');
  if (fs.existsSync(localExe)) {
    return { cmd: localExe, args: commonArgs, cwd: path.dirname(localExe) };
  }

  // 3. Fallback to Python venv or system python running main.py
  const venvPy = path.join(repoRoot, '.venv', 'Scripts', 'python.exe');
  const pythonCmd = fs.existsSync(venvPy) ? venvPy : 'python';
  return {
    cmd: pythonCmd,
    args: [path.join(repoRoot, 'main.py'), ...commonArgs],
    cwd: repoRoot,
  };
}

function waitForHealth(port, timeoutMs = 25000) {
  const start = Date.now();
  return new Promise((resolve, reject) => {
    const check = () => {
      const req = http.get({ hostname: '127.0.0.1', port, path: '/api/health' }, (res) => {
        res.resume();
        if (res.statusCode === 200) return resolve();
        retry();
      });
      req.on('error', retry);
      req.setTimeout(1500, () => { req.destroy(); retry(); });
    };
    const retry = () => {
      if (Date.now() - start > timeoutMs) {
        return reject(new Error(`GRIS sidecar did not become healthy on port ${port} within ${timeoutMs}ms`));
      }
      setTimeout(check, 250);
    };
    check();
  });
}

async function startSidecar() {
  const port = await findFreePort(8000);
  const { cmd, args, cwd } = resolveSidecarCommand(port);
  sidecarProc = spawn(cmd, args, {
    cwd,
    windowsHide: true,
    stdio: 'ignore',
  });
  await waitForHealth(port);
  return port;
}

function stopSidecar() {
  if (sidecarProc && !sidecarProc.killed) {
    try {
      sidecarProc.kill();
    } catch {}
    sidecarProc = null;
  }
}

async function createWindow() {
  try {
    const port = await startSidecar();
    const appUrl = formatUrl({ protocol: 'http', hostname: '127.0.0.1', port });

    mainWindow = new BrowserWindow({
      width: 1360,
      height: 860,
      minWidth: 1024,
      minHeight: 680,
      frame: false,
      backgroundColor: '#090a0d',
      title: 'Git Reverse Intelligence System',
      webPreferences: {
        preload: path.join(__dirname, 'preload.js'),
        contextIsolation: true,
        nodeIntegration: false,
        additionalArguments: [`--gris-api-base=${appUrl}`],
      },
    });

    mainWindow.loadURL(appUrl);
    mainWindow.on('closed', () => { mainWindow = null; });
  } catch (err) {
    dialog.showErrorBox('GRIS Sidecar Startup Failed', String(err.message || err));
    app.quit();
  }
}

ipcMain.on('gris:minimize', () => mainWindow?.minimize());
ipcMain.on('gris:toggle-maximize', () => {
  if (!mainWindow) return;
  if (mainWindow.isMaximized()) mainWindow.unmaximize();
  else mainWindow.maximize();
});
ipcMain.on('gris:close', () => mainWindow?.close());

app.whenReady().then(createWindow);
app.on('before-quit', stopSidecar);
app.on('window-all-closed', () => {
  stopSidecar();
  if (process.platform !== 'darwin') app.quit();
});
