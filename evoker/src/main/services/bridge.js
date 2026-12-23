'use strict';

const { spawn, execFile } = require('child_process');
const path = require('path');
const { EventEmitter } = require('events');

/**
 * Windows system state, over one long-lived PowerShell process.
 *
 * Electron exposes none of this: there is no media session API, no volume, no
 * brightness. A native addon would mean a build toolchain on every machine, so this
 * takes the other route and talks to the shell Windows already ships. One process,
 * reading a JSON line per second, rather than a spawn per sample.
 *
 * Off Windows it emits a demo feed instead, which is what makes the whole interface
 * developable and reviewable on a machine that is not Windows.
 */

const DEMO_TRACKS = [
  { title: 'Midnight Arcana', artist: 'Test Signal', album: 'Demo Feed', duration: 243000 },
  { title: 'Tower Ascent', artist: 'Test Signal', album: 'Demo Feed', duration: 227000 },
  { title: 'Blue Hour', artist: 'Test Signal', album: 'Demo Feed', duration: 268000 },
];

class SystemBridge extends EventEmitter {
  constructor() {
    super();
    this.child = null;
    this.buffer = '';
    this.state = { media: null, battery: null, network: null, brightness: null };
    this.demoTimer = null;
    this.demoStart = Date.now();
    this.demoIndex = 0;
  }

  start() {
    if (process.platform !== 'win32') return this.startDemo();

    const script = path.join(__dirname, '..', 'ps', 'bridge.ps1');
    try {
      this.child = spawn(
        'powershell.exe',
        ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', script],
        { windowsHide: true }
      );
    } catch {
      return this.startDemo();
    }

    this.child.stdout.setEncoding('utf8');
    this.child.stdout.on('data', (chunk) => this.consume(chunk));
    // A failing bridge must not take the overlay with it; the clock still works.
    this.child.on('error', () => this.emit('error', 'bridge failed to start'));
    this.child.on('exit', () => {
      this.child = null;
      this.emit('error', 'bridge exited');
    });
  }

  consume(chunk) {
    this.buffer += chunk;
    // ConvertTo-Json -Compress writes one object per line, so lines are the frame
    // boundary. Anything that does not parse is a warning the shell slipped in.
    let newline;
    while ((newline = this.buffer.indexOf('\n')) !== -1) {
      const line = this.buffer.slice(0, newline).trim();
      this.buffer = this.buffer.slice(newline + 1);
      if (!line) continue;
      try {
        this.state = JSON.parse(line);
        this.emit('state', this.state);
      } catch {
        /* not our line */
      }
    }
    if (this.buffer.length > 1_000_000) this.buffer = '';
  }

  startDemo() {
    const tick = () => {
      const track = DEMO_TRACKS[this.demoIndex % DEMO_TRACKS.length];
      const elapsed = Date.now() - this.demoStart;
      if (elapsed > track.duration) {
        this.demoStart = Date.now();
        this.demoIndex += 1;
      }
      this.state = {
        media: {
          ...track,
          playing: true,
          position: elapsed % track.duration,
          updated: Date.now(),
          appId: 'demo',
        },
        battery: { percent: 62, charging: false },
        network: { kind: 'wifi', name: 'Home network', online: true },
        brightness: 70,
      };
      this.emit('state', this.state);
    };
    tick();
    this.demoTimer = setInterval(tick, 900);
  }

  /** Transport control. Windows has no command line for this, so it is a keystroke. */
  media(command) {
    if (process.platform !== 'win32') {
      if (command === 'next') this.demoIndex += 1;
      if (command === 'previous') this.demoIndex -= 1;
      this.demoStart = Date.now();
      return;
    }
    // The media keys are what every player listens for, including ones with no API.
    const keys = { playpause: 0xb3, next: 0xb0, previous: 0xb1 };
    const vk = keys[command];
    if (!vk) return;
    const ps = `
      $sig = '[DllImport("user32.dll")] public static extern void keybd_event(byte b, byte s, uint f, System.IntPtr e);';
      $t = Add-Type -MemberDefinition $sig -Name K -Namespace N -PassThru;
      $t::keybd_event(${vk}, 0, 0, [System.IntPtr]::Zero);
      $t::keybd_event(${vk}, 0, 2, [System.IntPtr]::Zero);
    `;
    execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], {
      windowsHide: true,
    });
  }

  setVolume(delta) {
    if (process.platform !== 'win32') return;
    const vk = delta > 0 ? 0xaf : 0xae;
    const times = Math.min(Math.abs(delta), 10);
    const ps = `
      $sig = '[DllImport("user32.dll")] public static extern void keybd_event(byte b, byte s, uint f, System.IntPtr e);';
      $t = Add-Type -MemberDefinition $sig -Name V -Namespace N -PassThru;
      for ($i = 0; $i -lt ${times}; $i++) {
        $t::keybd_event(${vk}, 0, 0, [System.IntPtr]::Zero);
        $t::keybd_event(${vk}, 0, 2, [System.IntPtr]::Zero);
      }
    `;
    execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], {
      windowsHide: true,
    });
  }

  setBrightness(percent) {
    if (process.platform !== 'win32') return;
    const value = Math.max(0, Math.min(100, Math.round(percent)));
    const ps = `(Get-CimInstance -Namespace root/WMI -ClassName WmiMonitorBrightnessMethods).WmiSetBrightness(1, ${value})`;
    execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', ps], {
      windowsHide: true,
    });
  }

  /** Shortcuts the control centre offers. Each one is a documented shell command. */
  power(action) {
    if (process.platform !== 'win32') return;
    const commands = {
      lock: ['rundll32.exe', ['user32.dll,LockWorkStation']],
      sleep: ['rundll32.exe', ['powrprof.dll,SetSuspendState', '0,1,0']],
      settings: ['cmd.exe', ['/c', 'start', 'ms-settings:']],
      bluetooth: ['cmd.exe', ['/c', 'start', 'ms-settings:bluetooth']],
      wifi: ['cmd.exe', ['/c', 'start', 'ms-settings:network-wifi']],
      airplane: ['cmd.exe', ['/c', 'start', 'ms-settings:network-airplanemode']],
    };
    const entry = commands[action];
    if (entry) execFile(entry[0], entry[1], { windowsHide: true });
  }

  stop() {
    if (this.demoTimer) clearInterval(this.demoTimer);
    if (this.child) this.child.kill();
  }
}

module.exports = { SystemBridge };
