'use strict';

/**
 * 生成加固版应用目录 app_hardened/：
 *  - 主进程 / preload / 本地服务代码做语义保持的 JavaScript 混淆；
 *  - 站点静态资源原样复制（已由 Vite 压缩）；
 *  - smoke.js 一并混淆保留（main.js 需要 require，仅 FIIO_SMOKE=1 时运行）；
 *  - 不修改开发者本地的 app/ 源码，构建结束即可继续开发。
 *
 * 说明：混淆只能提高逆向成本，不能把本地 Electron 应用变成“不可破解”。
 * 真正的完整性依赖 electron-builder 的 ASAR 完整性校验、Electron Fuses 和代码签名。
 */

const fs = require('node:fs');
const path = require('node:path');
const JavaScriptObfuscator = require('javascript-obfuscator');

const ROOT = path.resolve(__dirname, '..');
const STAGE = path.join(ROOT, 'app_hardened');
const APP_SRC = path.join(ROOT, 'app');
const APP_DST = path.join(STAGE, 'app');
const SITE_SRC = path.join(ROOT, 'site');
const SITE_DST = path.join(STAGE, 'site');

const OBFUSCATOR_OPTIONS = {
  compact: true,
  controlFlowFlattening: false,
  deadCodeInjection: false,
  debugProtection: false,
  disableConsoleOutput: false,
  identifierNamesGenerator: 'hexadecimal',
  log: false,
  numbersToExpressions: false,
  renameGlobals: false,
  selfDefending: false,
  simplify: true,
  splitStrings: false,
  stringArray: true,
  stringArrayCallsTransform: false,
  stringArrayEncoding: ['base64'],
  stringArrayIndexShift: true,
  stringArrayRotate: true,
  stringArrayShuffle: true,
  stringArrayWrappersCount: 1,
  stringArrayWrappersChainedCalls: false,
  stringArrayWrappersParametersMaxCount: 2,
  stringArrayWrappersType: 'variable',
  stringArrayThreshold: 0.75,
  unicodeEscapeSequence: false,
};

function copyDir(src, dst) {
  fs.mkdirSync(dst, { recursive: true });
  for (const entry of fs.readdirSync(src, { withFileTypes: true })) {
    const from = path.join(src, entry.name);
    const to = path.join(dst, entry.name);
    if (entry.isDirectory()) {
      copyDir(from, to);
    } else if (entry.isFile()) {
      fs.copyFileSync(from, to);
    }
  }
}

function obfuscateTree(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const file = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      obfuscateTree(file);
      continue;
    }
    if (!entry.isFile() || !entry.name.endsWith('.js')) continue;
    // 注意：main.js 无条件 require('./smoke')，smoke.js 必须随包保留；
    // 只有设置 FIIO_SMOKE=1 时才会真正执行自动验证逻辑。
    const source = fs.readFileSync(file, 'utf8');
    const result = JavaScriptObfuscator.obfuscate(source, OBFUSCATOR_OPTIONS);
    fs.writeFileSync(file, result.getObfuscatedCode(), 'utf8');
  }
}

function main() {
  fs.rmSync(STAGE, { recursive: true, force: true });
  copyDir(APP_SRC, APP_DST);
  copyDir(SITE_SRC, SITE_DST);
  fs.copyFileSync(path.join(ROOT, 'build-info.json'), path.join(STAGE, 'build-info.json'));

  const pkg = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
  pkg.main = 'app/main.js';
  fs.writeFileSync(path.join(STAGE, 'package.json'), JSON.stringify(pkg, null, 2), 'utf8');

  obfuscateTree(APP_DST);
  const files = [];
  (function walk(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(file);
      else files.push(file);
    }
  })(APP_DST);

  console.log(`[harden] 已生成 ${path.relative(ROOT, STAGE)}，混淆文件 ${files.filter((f) => f.endsWith('.js')).length} 个`);
}

main();
