'use strict';

const { execFile } = require('child_process');

/**
 * The running applications the dock shows.
 *
 * PowerShell rather than a native addon, for the same reason as the rest of the bridge:
 * no build toolchain on the user's machine. Only windows with a title and a visible
 * main window count, which is the same rule Alt-Tab uses and keeps background host
 * processes out of the row.
 */

const DEMO = [
  { id: 1, hwnd: 101, name: 'Browser', title: 'Example page' },
  { id: 2, hwnd: 102, name: 'Code Editor', title: 'evoker — main.js' },
  { id: 3, hwnd: 103, name: 'Chat App', title: 'General' },
  { id: 4, hwnd: 104, name: 'Media Player', title: 'Library' },
  { id: 5, hwnd: 105, name: 'File Manager', title: 'Downloads' },
];

function list() {
  if (process.platform !== 'win32') return Promise.resolve(DEMO);

  const ps = `
    Get-Process |
      Where-Object { $_.MainWindowHandle -ne 0 -and $_.MainWindowTitle -ne '' } |
      Select-Object -First 24 Id, ProcessName, MainWindowTitle, @{ Name = 'Handle'; Expression = { [int64]$_.MainWindowHandle } } |
      ConvertTo-Json -Compress
  `;
  return new Promise((resolve) => {
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', ps],
      { windowsHide: true, timeout: 5000 },
      (error, stdout) => {
        if (error || !stdout) return resolve([]);
        try {
          const parsed = JSON.parse(stdout);
          // ConvertTo-Json collapses a one-element array to a bare object.
          const rows = Array.isArray(parsed) ? parsed : [parsed];
          resolve(
            rows.map((r) => ({
              id: r.Id,
              hwnd: r.Handle,
              name: r.ProcessName,
              title: r.MainWindowTitle,
            }))
          );
        } catch {
          resolve([]);
        }
      }
    );
  });
}

function focus(id) {
  if (process.platform !== 'win32') return Promise.resolve(false);
  // AppActivate takes the process id and does the foreground dance for us, including
  // the case where the window is minimised.
  const ps = `
    $w = New-Object -ComObject WScript.Shell;
    $w.AppActivate(${Number(id)}) | Out-Null
  `;
  return new Promise((resolve) => {
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', ps],
      { windowsHide: true, timeout: 4000 },
      (error) => resolve(!error)
    );
  });
}

module.exports = { list, focus };
