'use strict';

const { app } = require('electron');
const fs = require('fs');
const path = require('path');

/**
 * Settings and saved data, as one JSON file written atomically.
 *
 * Everything the app knows lives here and nowhere else: no registry keys, no database,
 * nothing outside the user data folder. Deleting the file is a full reset, which is the
 * behaviour a private local tool should have.
 */

const DEFAULTS = {
  version: 1,
  theme: 'dark-hour',
  accent: '#2f6bff',
  clock24h: true,
  showSeconds: false,
  showDock: true,
  notifications: true,
  quietMode: false,
  // Focus
  pomodoroWork: 25,
  pomodoroBreak: 5,
  pomodoroLongBreak: 15,
  pomodoroCycles: 4,
  // Daily
  waterGoal: 8,
  waterUnitMl: 250,
  tasks: [],
  water: { date: '', count: 0 },
  clipboardLimit: 25,
  mediaStyle: 'vinyl',
  wideHome: false,
  showMenubar: true,
  barStyle: 'classic',
  widgetsOn: ['clock', 'weather', 'greeting'],
  widgets: {},
  shelf: [],
  // Location-driven widgets
  weatherLat: null,
  weatherLon: null,
  weatherPlace: '',
  prayerCity: '',
  prayerCountry: '',
  prayerMethod: 2,
  showPrayer: false,
  // Ask: the user's own key, never bundled, never sent anywhere but the chosen provider
  askProvider: 'anthropic',
  askModel: '',
  askKey: '',
};

class Store {
  constructor() {
    this.dir = app.getPath('userData');
    this.file = path.join(this.dir, 'evoker.json');
    this.data = { ...DEFAULTS };
    this.load();
  }

  load() {
    try {
      const raw = fs.readFileSync(this.file, 'utf8');
      const parsed = JSON.parse(raw);
      // Merge rather than replace, so a file written by an older build keeps working
      // and a key removed by hand falls back to its default instead of undefined.
      if (parsed && typeof parsed === 'object') {
        this.data = { ...DEFAULTS, ...parsed };
      }
    } catch {
      // A missing or corrupt file is not worth refusing to start over.
      this.data = { ...DEFAULTS };
    }
    return this.data;
  }

  save() {
    try {
      fs.mkdirSync(this.dir, { recursive: true });
      const tmp = `${this.file}.tmp`;
      fs.writeFileSync(tmp, JSON.stringify(this.data, null, 2), 'utf8');
      // Rename over the original, so an interrupted write cannot leave a half file.
      fs.renameSync(tmp, this.file);
      return true;
    } catch {
      return false;
    }
  }

  get(key) {
    return key === undefined ? this.data : this.data[key];
  }

  set(patch) {
    this.data = { ...this.data, ...patch };
    this.save();
    return this.data;
  }
}

module.exports = { Store, DEFAULTS };
