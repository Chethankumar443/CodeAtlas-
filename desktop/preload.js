const { contextBridge, ipcRenderer } = require('electron');

const apiArg = process.argv.find((a) => a.startsWith('--gris-api-base='));
const apiBase = apiArg ? apiArg.split('=')[1] : 'http://127.0.0.1:8000';

contextBridge.exposeInMainWorld('grisDesktop', {
  isElectron: true,
  apiBase,
  minimize: () => ipcRenderer.send('gris:minimize'),
  toggleMaximize: () => ipcRenderer.send('gris:toggle-maximize'),
  close: () => ipcRenderer.send('gris:close'),
});
