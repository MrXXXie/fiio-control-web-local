'use strict';

const fs = require('node:fs');
const path = require('node:path');
const util = require('node:util');

let stream = null;
let logFile = null;

function init(logDir) {
  try {
    fs.mkdirSync(logDir, { recursive: true });
    logFile = path.join(logDir, 'main.log');
    try {
      const st = fs.statSync(logFile);
      if (st.size > 5 * 1024 * 1024) {
        fs.renameSync(logFile, path.join(logDir, 'main.old.log'));
      }
    } catch {
      /* 日志文件尚不存在 */
    }
    stream = fs.createWriteStream(logFile, { flags: 'a' });
  } catch (err) {
    console.error('初始化日志失败:', err);
  }
}

function write(level, args) {
  const line = `[${new Date().toISOString()}] [${level}] ${util.format(...args)}`;
  // 开发/命令行启动时保留控制台输出；打包后的 GUI 程序没有控制台也不影响
  if (level === 'ERROR') console.error(line);
  else console.log(line);
  try {
    stream?.write(line + '\n');
  } catch {
    /* 忽略日志写入失败 */
  }
}

module.exports = {
  init,
  log: (...args) => write('INFO', args),
  warn: (...args) => write('WARN', args),
  error: (...args) => write('ERROR', args),
  getLogFile: () => logFile,
};
