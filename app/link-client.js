'use strict';

/**
 * K17 局域网 FIIO Link 客户端（只实现已验证的最小协议）。
 *
 * 已验证（K17，TCP 12100）：
 *  - 05 99 00 0c 00 00  -> a5 99 00 0C 03 02（握手）
 *  - 05 01 00 08        -> a5 01 01 83 + JSON（读设备设置/音量）
 *  - 06 57 00 0c 00 VV  -> a6 0a 00 0C 00 0C（设置音量，随后推送 a6 07 00 0C 00 VV）
 *
 * 协议报文头是 ASCII 十六进制：
 *   [type 2 hex][cmd 2 hex][total length 4 hex][payload]
 * JSON/封面等大帧的 payload 是原始字节，length 为整帧字节数。
 * 这里只解析 a501 设置帧，避免对未知命令做假设。
 */

const net = require('node:net');

const DEFAULT_TIMEOUT = 4000;

class LinkClient {
  constructor({ log = () => {} } = {}) {
    this.log = log;
    this.socket = null;
    this.buffer = Buffer.alloc(0);
    this.connected = false;
    this.host = '';
    this.settings = null;
    this.lastVolumeAt = 0;
    this.lastError = '';
    this.connecting = null;
  }

  isConnected() {
    return this.connected && this.socket && !this.socket.destroyed;
  }

  snapshot() {
    const s = this.settings || {};
    return {
      connected: this.isConnected(),
      host: this.host,
      currentVolume: Number.isFinite(s.currentVolume) ? s.currentVolume : null,
      maxVolume: Number.isFinite(s.maxVolume) ? s.maxVolume : null,
      muteMode: Number.isFinite(s.muteMode) ? s.muteMode : null,
      error: this.lastError,
    };
  }

  async connect(host, timeout = DEFAULT_TIMEOUT) {
    if (this.isConnected() && this.host === host) return this.snapshot();
    await this.disconnect();
    this.connecting = new Promise((resolve, reject) => {
      const socket = new net.Socket();
      this.socket = socket;
      this.buffer = Buffer.alloc(0);
      this.lastError = '';
      let done = false;
      const timer = setTimeout(() => finish(new Error('连接超时')), timeout);

      const finish = (err) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        if (err) {
          this.lastError = err.message;
          try { socket.destroy(); } catch {}
          if (this.socket === socket) {
            this.socket = null;
            this.connected = false;
          }
          reject(err);
        } else {
          resolve();
        }
      };

      socket.setNoDelay(true);
      socket.setKeepAlive(true, 5000);
      socket.once('connect', () => {
        this.connected = true;
        this.host = host;
        this.log(`FIIO Link 已连接 ${host}:12100`);
        this._send('0599000c0000');
        this._waitFrame('a599', timeout)
          .then((frame) => {
            this.log(`FIIO Link 握手 ${frame.toString('ascii')}`);
            return this.readSettings();
          })
          .then(() => finish(null))
          .catch(finish);
      });
      socket.on('data', (chunk) => {
        if (this.buffer.length < 2 * 1024 * 1024) this.buffer = Buffer.concat([this.buffer, chunk]);
      });
      socket.once('error', (err) => finish(err));
      socket.once('close', () => {
        const wasConnected = this.connected;
        this.connected = false;
        this.buffer = Buffer.alloc(0);
        if (this.socket === socket) this.socket = null;
        if (wasConnected) this.log('FIIO Link 连接已关闭');
      });
      socket.connect(12100, host);
    }).finally(() => {
      this.connecting = null;
    });
    await this.connecting;
    return this.snapshot();
  }

  async readSettings(timeout = DEFAULT_TIMEOUT) {
    if (!this.isConnected()) throw new Error('未连接 K17');
    this.buffer = Buffer.alloc(0);
    this._send('05010008');
    const frame = await this._waitFrame('a501', timeout);
    const json = frame.subarray(8).toString('utf8');
    const settings = JSON.parse(json);
    this.settings = settings;
    return this.snapshot();
  }

  async setVolume(value, timeout = DEFAULT_TIMEOUT, host = '') {
    if (host) this.host = host;
    const now = Date.now();
    if (this.lastVolumeAt && now - this.lastVolumeAt < 8000) {
      throw new Error('音量写入过于频繁，请等待 8 秒后再试');
    }
    this.lastVolumeAt = now;
    const max = Number(this.settings && this.settings.maxVolume);
    const limit = Number.isFinite(max) && max > 0 ? max : 70;
    const volume = Math.max(0, Math.min(limit, Math.round(Number(value))));
    if (!Number.isFinite(volume)) throw new Error('音量值无效');
    const hex = volume.toString(16).padStart(4, '0');

    for (let attempt = 0; attempt < 1; attempt += 1) {
      try {
        if (!this.isConnected()) await this.connect(this.host, timeout);
        this.log(`FIIO Link 设置音量 ${volume}/${limit}`);
        // K17 在刚完成握手/读设置后需要短暂稳定时间，否则可能只回 a60a 而不推送 a607。
        await new Promise((resolve) => setTimeout(resolve, 700));
        this.buffer = Buffer.alloc(0);
        this._send('0657000c' + hex);
        // 设备先回 a60a ack，约 1 秒后再推 a607 音量事件；以 a607 的最后一字节为准。
        const raw = await this._waitRaw('a607', 3200);
        const applied = Number.parseInt(raw.slice(-2), 16);
        if (Number.isFinite(applied) && this.settings) this.settings.currentVolume = applied;
        return this.snapshot();
      } catch (err) {
        // 设备可能在命令后重启 12100 监听；绝不自动重连刷命令，避免把设备拖入重启循环。
        throw err;
      }
    }
    return this.snapshot();
  }

  async disconnect() {
    const socket = this.socket;
    this.socket = null;
    this.connected = false;
    this.buffer = Buffer.alloc(0);
    this.settings = null;
    if (socket && !socket.destroyed) {
      try { socket.end(); } catch {}
      setTimeout(() => { try { socket.destroy(); } catch {} }, 250);
    }
  }

  _send(text) {
    if (!this.isConnected()) throw new Error('未连接 K17');
    this.socket.write(Buffer.from(text, 'ascii'));
  }

  _waitRaw(prefix, timeout = DEFAULT_TIMEOUT) {
    return new Promise((resolve, reject) => {
      const started = Date.now();
      const tick = () => {
        if (!this.isConnected()) {
          reject(new Error(this.lastError || '连接已关闭'));
          return;
        }
        const idx = this.buffer.toString('latin1').indexOf(prefix);
        if (idx >= 0 && this.buffer.length >= idx + 12) {
          const raw = this.buffer.subarray(idx, idx + 12).toString('ascii');
          this.buffer = this.buffer.subarray(idx + 12);
          resolve(raw);
          return;
        }
        if (Date.now() - started > timeout) {
          reject(new Error('等待设备音量事件超时'));
          return;
        }
        setTimeout(tick, 20);
      };
      tick();
    });
  }

  _waitFrame(prefix, timeout = DEFAULT_TIMEOUT) {
    return new Promise((resolve, reject) => {
      const started = Date.now();
      const tick = () => {
        if (!this.isConnected()) {
          reject(new Error(this.lastError || '连接已关闭'));
          return;
        }
        const text = this.buffer.toString('latin1');
        const idx = text.indexOf(prefix);
        if (idx >= 0) {
          if (this.buffer.length >= idx + 8) {
            const lenHex = this.buffer.subarray(idx + 4, idx + 8).toString('ascii');
            const total = Number.parseInt(lenHex, 16);
            if (Number.isFinite(total) && total >= 8 && total <= 2 * 1024 * 1024) {
              if (this.buffer.length >= idx + total) {
                const frame = this.buffer.subarray(idx, idx + total);
                this.buffer = this.buffer.subarray(idx + total);
                resolve(frame);
                return;
              }
            } else {
              // 不认识的帧头，丢掉一个字节继续找，避免死循环。
              this.buffer = this.buffer.subarray(idx + 1);
              setTimeout(tick, 10);
              return;
            }
          }
        }
        if (Date.now() - started > timeout) {
          reject(new Error('等待设备响应超时'));
          return;
        }
        setTimeout(tick, 20);
      };
      tick();
    });
  }
}

module.exports = { LinkClient };
