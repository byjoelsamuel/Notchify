'use strict';

const { execFile } = require('child_process');
const { screen } = require('electron');

/**
 * Window arranging: snap a running window into a region of the work area.
 *
 * Windows has Snap, but it is driven by dragging to an edge or by a keyboard shortcut
 * that applies to whatever happens to be focused. This lets a layout be picked for a
 * named window from the panel, which is the part Snap has no answer for.
 *
 * Coordinates are the catch. Electron reports the work area in device-independent
 * pixels, while SetWindowPos takes physical ones, so every figure is multiplied by the
 * display's scale factor and the helper marks itself DPI aware before it runs.
 * Without both halves, a window lands at two thirds of its intended size on a 150%
 * display, which is most laptops.
 */

/** Each zone is [x, y, width, height] as fractions of the work area. */
const ZONES = {
  left: [0, 0, 0.5, 1],
  right: [0.5, 0, 0.5, 1],
  'top-left': [0, 0, 0.5, 0.5],
  'top-right': [0.5, 0, 0.5, 0.5],
  'bottom-left': [0, 0.5, 0.5, 0.5],
  'bottom-right': [0.5, 0.5, 0.5, 0.5],
  'third-left': [0, 0, 1 / 3, 1],
  'third-centre': [1 / 3, 0, 1 / 3, 1],
  'third-right': [2 / 3, 0, 1 / 3, 1],
  'two-thirds-left': [0, 0, 2 / 3, 1],
  'two-thirds-right': [1 / 3, 0, 2 / 3, 1],
  centre: [0.16, 0.08, 0.68, 0.84],
  full: [0, 0, 1, 1],
};

const SW_RESTORE = 9;
const SWP_NOZORDER = 0x0004;
const SWP_NOACTIVATE = 0x0010;

function targetRect(zone, point) {
  const spec = ZONES[zone];
  if (!spec) return null;

  // Arrange on the display the window is on, not always the primary one.
  const display = point
    ? screen.getDisplayNearestPoint(point)
    : screen.getPrimaryDisplay();
  const { x, y, width, height } = display.workArea;
  const scale = display.scaleFactor || 1;

  return {
    x: Math.round((x + spec[0] * width) * scale),
    y: Math.round((y + spec[1] * height) * scale),
    w: Math.round(spec[2] * width * scale),
    h: Math.round(spec[3] * height * scale),
  };
}

function arrange(hwnd, zone, point) {
  if (process.platform !== 'win32') return Promise.resolve(false);
  const rect = targetRect(zone, point);
  if (!rect || !hwnd) return Promise.resolve(false);

  const ps = `
    $sig = @'
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
'@
    $t = Add-Type -MemberDefinition $sig -Name Arrange -Namespace Evoker -PassThru
    [void]$t::SetProcessDPIAware()
    $h = [IntPtr]${Number(hwnd)}
    # A maximized window ignores SetWindowPos, so restore it down first.
    [void]$t::ShowWindow($h, ${SW_RESTORE})
    [void]$t::SetWindowPos($h, [IntPtr]::Zero, ${rect.x}, ${rect.y}, ${rect.w}, ${rect.h}, ${SWP_NOZORDER | SWP_NOACTIVATE})
  `;

  return new Promise((resolve) => {
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-Command', ps],
      { windowsHide: true, timeout: 5000 },
      (error) => resolve(!error)
    );
  });
}

/**
 * Lay several windows out at once: the first takes the large region, the rest share
 * what is left. Two windows side by side, three as one plus a stacked pair, four as
 * quarters. Beyond four there is no arrangement worth the name, so the extras are left
 * where they are rather than shrunk into unusable slivers.
 */
async function tile(hwnds, point) {
  const windows = (hwnds || []).slice(0, 4);
  const layouts = {
    1: ['full'],
    2: ['left', 'right'],
    3: ['left', 'top-right', 'bottom-right'],
    4: ['top-left', 'top-right', 'bottom-left', 'bottom-right'],
  };
  const plan = layouts[windows.length];
  if (!plan) return false;
  for (const [index, hwnd] of windows.entries()) {
    // Sequentially: Windows drops some moves when several arrive at once.
    await arrange(hwnd, plan[index], point);
  }
  return true;
}

module.exports = { arrange, tile, ZONES: Object.keys(ZONES) };
