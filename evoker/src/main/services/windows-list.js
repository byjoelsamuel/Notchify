'use strict';

const { execFile } = require('child_process');

/**
 * The running applications the menu bar's Window and Arrange menus act on.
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

/**
 * Processes that host someone else's window rather than owning one.
 *
 * A packaged app does not run under its own name: Settings, Photos, the Store and the
 * rest are all windows of ApplicationFrameHost, so using the process name labels half
 * a machine's windows identically and uselessly. For these the window title is the
 * only thing that names the actual application.
 */
const HOSTS = new Set(['applicationframehost', 'shellexperiencehost', 'systemsettings']);

/** Our own windows have no business in a list of windows to raise or arrange. */
const SELF = new Set(['evoker', 'electron']);

/**
 * A short label for a window, from the process name where that means something and
 * from the title where it does not.
 *
 * Titles tend to read "document - Application", so the segment after the last dash is
 * usually the application. Where there is no dash the whole title has to serve, cut
 * short, since a menu is no place for a sentence.
 */
function label(proc, title) {
  if (!HOSTS.has(String(proc).toLowerCase())) return proc;
  const text = String(title || '').trim();
  if (!text) return proc;
  const parts = text.split(/\s[-\u2013\u2014]\s/);
  const tail = parts[parts.length - 1].trim();
  const pick = tail.length >= 3 && tail.length <= 40 ? tail : text;
  return pick.length > 32 ? `${pick.slice(0, 31)}\u2026` : pick;
}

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
            rows
              .filter((r) => !SELF.has(String(r.ProcessName).toLowerCase()))
              .map((r) => ({
                id: r.Id,
                hwnd: r.Handle,
                name: label(r.ProcessName, r.MainWindowTitle),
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

module.exports = { list, focus, label };
