'use strict';

const fs = require('node:fs');
const path = require('node:path');

const DEFAULTS = {
  mode: 'local', // local | online
  firstRun: true,
  zoomFactor: 1,
  windowBounds: { width: 1360, height: 900 },
  lastHid: null, // { vendorId, productId, name }
  lastSerial: null, // { portName, displayName }
};

class Config {
  constructor(file) {
    this.file = file;
    this.data = { ...DEFAULTS };
    this.load();
  }

  load() {
    try {
      const raw = JSON.parse(fs.readFileSync(this.file, 'utf8'));
      this.data = { ...DEFAULTS, ...raw };
      if (typeof this.data.windowBounds !== 'object' || !this.data.windowBounds) {
        this.data.windowBounds = { ...DEFAULTS.windowBounds };
      }
    } catch (err) {
      if (err.code !== 'ENOENT') console.error('读取配置失败:', err);
    }
  }

  get(key) {
    return this.data[key];
  }

  set(key, value) {
    this.data[key] = value;
    this.save();
  }

  save() {
    try {
      fs.mkdirSync(path.dirname(this.file), { recursive: true });
      const tmp = this.file + '.tmp';
      fs.writeFileSync(tmp, JSON.stringify(this.data, null, 2), 'utf8');
      fs.renameSync(tmp, this.file);
    } catch (err) {
      console.error('保存配置失败:', err);
    }
  }
}

module.exports = { Config, DEFAULTS };
