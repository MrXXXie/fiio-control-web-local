'use strict';

/**
 * 本地增强层（仅注入到 127.0.0.1 本地页面）：
 *  - 隐藏“均衡器 > 官方推荐”、“配置 > 设备维护 > 设备固件在线更新”、“其它 > License”
 *  - 自定义壁纸（本地图片、透明度、模糊、localStorage 持久化）
 *  - K17 本地控制中心：USB 串口状态 + Wi‑Fi 直连音量（FIIO Link TCP 12100）
 *
 * 说明：USB 串口音量仍未在官方 Web 页面开放；Wi‑Fi 音量走已实测的
 * FIIO Link `06 57` 命令，仅发送音量值，不发送未知命令。
 */

(() => {
  if (window.__fiioLocalEnhanceInstalled) return;
  window.__fiioLocalEnhanceInstalled = true;

  const STORE_KEY = 'fiio.local.enhance.v1';
  const DEFAULTS = { wallpaper: '', opacity: 0.55, blur: 8, wifiHost: '' };
  const PANEL_ID = 'fiio-x-center';
  const FAB_ID = 'fiio-x-fab';
  const LAYER_ID = 'fiio-x-wallpaper';
  const STYLE_ID = 'fiio-x-style';

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));

  function validWallpaper(value) {
    return typeof value === 'string'
      && value.length < 4 * 1024 * 1024
      && /^data:image\/(jpeg|png|webp);base64,[A-Za-z0-9+/=]+$/.test(value);
  }

  function readState() {
    try {
      const raw = localStorage.getItem(STORE_KEY);
      if (!raw) return { ...DEFAULTS };
      const parsed = JSON.parse(raw);
      return {
        wallpaper: validWallpaper(parsed.wallpaper) ? parsed.wallpaper : '',
        opacity: Number.isFinite(parsed.opacity) ? Math.min(0.9, Math.max(0.1, parsed.opacity)) : DEFAULTS.opacity,
        blur: Number.isFinite(parsed.blur) ? Math.min(24, Math.max(0, parsed.blur)) : DEFAULTS.blur,
        wifiHost: /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)[0-9.]+$/.test(String(parsed.wifiHost || '')) ? String(parsed.wifiHost) : '',
      };
    } catch {
      return { ...DEFAULTS };
    }
  }

  const state = readState();
  const link = window.fiioLocal && window.fiioLocal.link;
  let wifiStatus = { connected: false, currentVolume: null, maxVolume: null, host: '' };
  let toastTimer = 0;
  let sweepTimer = 0;
  let lastPath = location.pathname;

  function saveState() {
    try {
      localStorage.setItem(STORE_KEY, JSON.stringify(state));
      return true;
    } catch {
      toast('壁纸太大，浏览器本地存储写入失败；请换一张更小的图片。');
      return false;
    }
  }

  function toast(message) {
    let el = $('#fiio-x-toast');
    if (!el) {
      el = document.createElement('div');
      el.id = 'fiio-x-toast';
      document.body.appendChild(el);
    }
    el.textContent = message;
    el.classList.add('fx-show');
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => el.classList.remove('fx-show'), 2600);
  }

  function ensureStyle() {
    if ($('#' + STYLE_ID)) return;
    const style = document.createElement('style');
    style.id = STYLE_ID;
    style.textContent = `
      #${LAYER_ID} {
        position: fixed; inset: 0; z-index: 0; pointer-events: none;
        background-size: cover; background-position: center; background-repeat: no-repeat;
        opacity: 0; transition: opacity .25s ease; transform: scale(1.035);
      }
      html.fx-has-wallpaper #${LAYER_ID} { display: block; }
      html.fx-has-wallpaper body { background: #0b0b0d !important; }
      html.fx-has-wallpaper #app { background: transparent !important; position: relative; z-index: 1; }
      html.fx-has-wallpaper #app > div,
      html.fx-has-wallpaper .el-main,
      html.fx-has-wallpaper .el-container > .el-main,
      html.fx-has-wallpaper .page-container,
      html.fx-has-wallpaper .main-container,
      html.fx-has-wallpaper .welcome,
      html.fx-has-wallpaper .welcome-page,
      html.fx-has-wallpaper .index-welcome { background-color: transparent !important; }
      html.fx-has-wallpaper .welcome { background-image: none !important; }

      #${FAB_ID} {
        position: fixed; right: 22px; bottom: 22px; z-index: 2147483000;
        display: inline-flex; align-items: center; gap: 8px;
        padding: 10px 14px; border: 1px solid rgba(255,255,255,.22);
        border-radius: 999px; background: rgba(18,18,22,.86);
        color: #fff; font: 600 13px/1.1 "Microsoft YaHei", "Segoe UI", sans-serif;
        box-shadow: 0 8px 28px rgba(0,0,0,.45); cursor: pointer;
        backdrop-filter: blur(12px); -webkit-backdrop-filter: blur(12px);
        transition: transform .18s ease, border-color .18s ease;
      }
      #${FAB_ID}:hover { transform: translateY(-2px); border-color: rgba(215,25,63,.9); }
      #${FAB_ID} .fx-fab-dot { width: 9px; height: 9px; border-radius: 50%; background: #d7193f; box-shadow: 0 0 10px #d7193f; }

      #${PANEL_ID} { position: fixed; inset: 0; z-index: 2147483100; display: none; align-items: center; justify-content: center; }
      #${PANEL_ID}.fx-open { display: flex; }
      #${PANEL_ID} .fx-veil { position: absolute; inset: 0; background: rgba(0,0,0,.58); backdrop-filter: blur(3px); -webkit-backdrop-filter: blur(3px); }
      #${PANEL_ID} .fx-panel {
        position: relative; width: min(760px, calc(100vw - 36px)); max-height: min(86vh, 880px); overflow: auto;
        border: 1px solid rgba(255,255,255,.15); border-radius: 20px;
        background: linear-gradient(150deg, rgba(24,24,30,.96), rgba(10,10,13,.98));
        color: #f3f3f5; box-shadow: 0 28px 90px rgba(0,0,0,.65);
        font-family: "Microsoft YaHei", "Segoe UI", sans-serif;
      }
      #${PANEL_ID} .fx-panel::-webkit-scrollbar { width: 8px; }
      #${PANEL_ID} .fx-panel::-webkit-scrollbar-thumb { background: rgba(255,255,255,.18); border-radius: 8px; }
      #${PANEL_ID} .fx-head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; padding: 22px 24px 8px; }
      #${PANEL_ID} .fx-brand { display: flex; align-items: center; gap: 10px; color: #fff; }
      #${PANEL_ID} .fx-brand-mark { font: 800 20px/1 "Arial", sans-serif; letter-spacing: .5px; color: #ff2a55; }
      #${PANEL_ID} .fx-brand-sub { font-size: 11px; letter-spacing: 1.8px; color: rgba(255,255,255,.5); text-transform: uppercase; }
      #${PANEL_ID} h2 { margin: 0; font-size: 18px; font-weight: 700; }
      #${PANEL_ID} .fx-close { width: 34px; height: 34px; border-radius: 50%; border: 1px solid rgba(255,255,255,.15); background: rgba(255,255,255,.06); color: #fff; cursor: pointer; font-size: 18px; }
      #${PANEL_ID} .fx-close:hover { background: rgba(215,25,63,.4); }
      #${PANEL_ID} .fx-body { padding: 8px 24px 24px; }
      #${PANEL_ID} .fx-status { display: flex; align-items: center; gap: 10px; padding: 12px 14px; margin: 10px 0 16px; border-radius: 12px; background: rgba(255,255,255,.055); border: 1px solid rgba(255,255,255,.08); }
      #${PANEL_ID} .fx-status-dot { width: 9px; height: 9px; border-radius: 50%; background: #6b6b73; }
      #${PANEL_ID} .fx-status-dot.fx-online { background: #34d399; box-shadow: 0 0 10px rgba(52,211,153,.8); }
      #${PANEL_ID} .fx-status-text { font-size: 13px; color: rgba(255,255,255,.78); }
      #${PANEL_ID} .fx-device { margin-left: auto; font-size: 12px; color: #ff8aa4; }
      #${PANEL_ID} .fx-volume { padding: 12px 14px; border-radius: 12px; background: rgba(255,255,255,.045); border: 1px solid rgba(255,255,255,.07); margin-bottom: 16px; }
      #${PANEL_ID} .fx-volume-top { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 8px; }
      #${PANEL_ID} .fx-volume-label { font-size: 13px; color: rgba(255,255,255,.86); }
      #${PANEL_ID} .fx-volume-note { font-size: 11px; color: rgba(255,255,255,.46); }
      #${PANEL_ID} .fx-volume input { width: 100%; accent-color: #d7193f; }
      #${PANEL_ID} .fx-wifi { padding: 12px 14px; border-radius: 12px; background: rgba(255,255,255,.045); border: 1px solid rgba(255,255,255,.07); margin-bottom: 16px; }
      #${PANEL_ID} .fx-wifi-top { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 8px; }
      #${PANEL_ID} .fx-wifi-state { font-size: 12px; color: rgba(255,255,255,.55); }
      #${PANEL_ID} .fx-wifi-row { display: flex; gap: 8px; }
      #${PANEL_ID} .fx-wifi-row input { flex: 1; min-width: 0; padding: 8px 10px; border-radius: 9px; border: 1px solid rgba(255,255,255,.16); background: rgba(0,0,0,.28); color: #fff; font: 12px/1.4 "Consolas", "Microsoft YaHei", sans-serif; outline: none; }
      #${PANEL_ID} .fx-wifi-row input:focus { border-color: rgba(255,90,120,.7); }
      #${PANEL_ID} .fx-wifi-note { margin-top: 8px; font-size: 11px; line-height: 1.5; color: rgba(255,255,255,.42); }
      #${PANEL_ID} .fx-volume-actions { display: flex; align-items: center; gap: 10px; margin-top: 8px; flex-wrap: wrap; }
      #${PANEL_ID} .fx-btn:disabled { opacity: .4; cursor: not-allowed; }
      #${PANEL_ID} .fx-btn:disabled:hover { background: rgba(255,255,255,.07); }
      #${PANEL_ID} .fx-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; margin: 16px 0 20px; }
      #${PANEL_ID} .fx-tile { display: flex; align-items: center; gap: 12px; min-height: 78px; padding: 14px; border-radius: 14px; border: 1px solid rgba(255,255,255,.1); background: rgba(255,255,255,.055); color: #fff; text-align: left; cursor: pointer; transition: background .18s ease, transform .18s ease; }
      #${PANEL_ID} .fx-tile:hover { background: rgba(215,25,63,.18); transform: translateY(-1px); }
      #${PANEL_ID} .fx-tile.fx-unsupported { opacity: .65; }
      #${PANEL_ID} .fx-tile-icon { flex: 0 0 38px; width: 38px; height: 38px; display: grid; place-items: center; border-radius: 10px; background: rgba(215,25,63,.2); color: #ff6b88; }
      #${PANEL_ID} .fx-tile-icon svg { width: 21px; height: 21px; }
      #${PANEL_ID} .fx-tile-title { display: block; font-size: 14px; font-weight: 600; }
      #${PANEL_ID} .fx-tile-sub { display: block; margin-top: 4px; font-size: 11px; color: rgba(255,255,255,.48); }
      #${PANEL_ID} .fx-tile > span:last-child { min-width: 0; }
      #${PANEL_ID} .fx-sect-title { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin: 8px 0 10px; font-size: 13px; font-weight: 600; color: rgba(255,255,255,.86); }
      #${PANEL_ID} .fx-wall-preview { height: 104px; border-radius: 12px; border: 1px solid rgba(255,255,255,.1); background: #111 center/cover no-repeat; }
      #${PANEL_ID} .fx-wall-tools { display: flex; flex-wrap: wrap; gap: 8px; margin: 10px 0 4px; }
      #${PANEL_ID} .fx-btn { padding: 8px 12px; border-radius: 9px; border: 1px solid rgba(255,255,255,.16); background: rgba(255,255,255,.07); color: #fff; font-size: 12px; cursor: pointer; }
      #${PANEL_ID} .fx-btn:hover { background: rgba(215,25,63,.22); }
      #${PANEL_ID} .fx-btn.fx-primary { background: #d7193f; border-color: #d7193f; }
      #${PANEL_ID} .fx-range-row { display: grid; grid-template-columns: 64px 1fr 42px; align-items: center; gap: 10px; margin-top: 9px; font-size: 12px; color: rgba(255,255,255,.62); }
      #${PANEL_ID} .fx-range-row input { width: 100%; accent-color: #d7193f; }
      #${PANEL_ID} .fx-range-val { text-align: right; color: rgba(255,255,255,.82); font-variant-numeric: tabular-nums; }
      #${PANEL_ID} .fx-foot { margin-top: 18px; padding-top: 12px; border-top: 1px solid rgba(255,255,255,.08); font-size: 11px; line-height: 1.6; color: rgba(255,255,255,.38); }
      #fiio-x-toast { position: fixed; left: 50%; bottom: 74px; transform: translateX(-50%) translateY(8px); z-index: 2147483200; max-width: min(520px, 86vw); padding: 10px 14px; border-radius: 10px; background: rgba(15,15,18,.95); border: 1px solid rgba(255,255,255,.16); color: #fff; font: 12px/1.5 "Microsoft YaHei", sans-serif; opacity: 0; pointer-events: none; transition: opacity .18s ease, transform .18s ease; }
      #fiio-x-toast.fx-show { opacity: 1; transform: translateX(-50%) translateY(0); }
      @media (max-width: 560px) {
        #${PANEL_ID} .fx-grid { grid-template-columns: 1fr; }
        #${PANEL_ID} .fx-head { padding: 18px 18px 6px; }
        #${PANEL_ID} .fx-body { padding: 6px 18px 20px; }
      }
    `;
    document.head.appendChild(style);
  }

  function ensureLayer() {
    if ($('#' + LAYER_ID)) return $('#' + LAYER_ID);
    const layer = document.createElement('div');
    layer.id = LAYER_ID;
    document.body.insertBefore(layer, document.body.firstChild);
    return layer;
  }

  function applyWallpaper() {
    const layer = ensureLayer();
    const has = Boolean(state.wallpaper);
    document.documentElement.classList.toggle('fx-has-wallpaper', has);
    layer.style.opacity = String(state.opacity);
    layer.style.filter = 'blur(' + state.blur + 'px)';
    layer.style.backgroundImage = has ? 'url("' + state.wallpaper.replace(/"/g, '\\"') + '")' : 'none';

    const preview = $('#fx-wall-preview');
    if (preview) {
      preview.style.backgroundImage = has ? 'url("' + state.wallpaper.replace(/"/g, '\\"') + '")' : 'linear-gradient(135deg, #2a0b13, #0d0d10)';
    }
    const opacity = $('#fx-wall-opacity');
    if (opacity) opacity.value = String(Math.round(state.opacity * 100));
    const blur = $('#fx-wall-blur');
    if (blur) blur.value = String(state.blur);
    const opacityVal = $('#fx-wall-opacity-val');
    if (opacityVal) opacityVal.textContent = Math.round(state.opacity * 100) + '%';
    const blurVal = $('#fx-wall-blur-val');
    if (blurVal) blurVal.textContent = state.blur + 'px';
  }

  function icon(name) {
    const paths = {
      eq: '<path d="M4 17V7m5 10V4m5 14v-7m5 7V9" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><circle cx="4" cy="17" r="1.7" fill="currentColor"/><circle cx="9" cy="4" r="1.7" fill="currentColor"/><circle cx="14" cy="14" r="1.7" fill="currentColor"/><circle cx="19" cy="9" r="1.7" fill="currentColor"/>',
      settings: '<path d="M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4Z" stroke="currentColor" stroke-width="1.7"/><path d="M19.4 13.5a7.7 7.7 0 0 0 0-3l1.7-1.3-2-3.4-2 .8a7.6 7.6 0 0 0-2.6-1.5L14.2 3h-4l-.3 2.1A7.6 7.6 0 0 0 7.3 6.6l-2-.8-2 3.4 1.7 1.3a7.7 7.7 0 0 0 0 3l-1.7 1.3 2 3.4 2-.8a7.6 7.6 0 0 0 2.6 1.5l.3 2.1h4l.3-2.1a7.6 7.6 0 0 0 2.6-1.5l2 .8 2-3.4-1.7-1.3Z" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/>',
      work: '<rect x="3.5" y="3.5" width="7" height="7" rx="1.6" stroke="currentColor" stroke-width="1.7"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.6" stroke="currentColor" stroke-width="1.7"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.6" stroke="currentColor" stroke-width="1.7"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.6" stroke="currentColor" stroke-width="1.7"/>',
      music: '<path d="M9 18V6l10-2v12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/><circle cx="6.5" cy="18" r="2.5" stroke="currentColor" stroke-width="1.8"/><circle cx="16.5" cy="16" r="2.5" stroke="currentColor" stroke-width="1.8"/>',
      media: '<path d="M4 6.5h16M4 12h10M4 17.5h7" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><path d="m16 15 4 2.5-4 2.5v-5Z" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>',
    };
    return '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true">' + (paths[name] || paths.settings) + '</svg>';
  }

  function ensureFab() {
    if ($('#' + FAB_ID)) return;
    const fab = document.createElement('button');
    fab.id = FAB_ID;
    fab.type = 'button';
    fab.title = '本地增强：自定义壁纸 / 控制中心';
    fab.innerHTML = '<span class="fx-fab-dot"></span><span>本地增强</span>';
    fab.addEventListener('click', openCenter);
    document.body.appendChild(fab);
  }

  function ensureCenter() {
    let center = $('#' + PANEL_ID);
    if (center) return center;

    center = document.createElement('div');
    center.id = PANEL_ID;
    center.innerHTML = `
      <div class="fx-veil" data-action="close"></div>
      <section class="fx-panel" role="dialog" aria-modal="true" aria-labelledby="fiio-x-title">
        <div class="fx-head">
          <div>
            <div class="fx-brand"><span class="fx-brand-mark">FIIO</span><span class="fx-brand-sub">Control Web · Local</span></div>
            <h2 id="fiio-x-title">K17 本地控制中心</h2>
          </div>
          <button class="fx-close" type="button" data-action="close" aria-label="关闭">×</button>
        </div>
        <div class="fx-body">
          <div class="fx-status">
            <span class="fx-status-dot" id="fx-status-dot"></span>
            <span class="fx-status-text" id="fx-status-text">等待连接设备</span>
            <span class="fx-device" id="fx-device-name">未连接</span>
          </div>
          <div class="fx-wifi">
            <div class="fx-wifi-top">
              <span class="fx-volume-label">Wi‑Fi 直连 K17</span>
              <span class="fx-wifi-state" id="fx-wifi-state">未连接</span>
            </div>
            <div class="fx-wifi-row">
              <input id="fx-wifi-ip" type="text" inputmode="decimal" autocomplete="off" spellcheck="false" value="${state.wifiHost || ''}" placeholder="K17 局域网 IP，如 192.168.31.223" aria-label="K17 局域网 IP">
              <button class="fx-btn fx-primary" type="button" data-action="wifi-connect">连接</button>
              <button class="fx-btn" type="button" data-action="wifi-disconnect">断开</button>
            </div>
            <div class="fx-wifi-note">FIIO Link · TCP 12100；手机 App 占用连接时，先断开手机再连。地址会记住，仅保存在本机。</div>
          </div>
          <div class="fx-volume">
            <div class="fx-volume-top">
              <span class="fx-volume-label">音量</span>
              <span class="fx-volume-note" id="fx-volume-note">连接 Wi‑Fi 后可控制</span>
            </div>
            <input id="fx-volume-range" type="range" min="0" max="70" value="0" disabled aria-label="K17 音量">
            <div class="fx-volume-actions">
              <button class="fx-btn fx-primary" type="button" data-action="volume-apply" disabled>应用音量</button>
              <span class="fx-volume-note" id="fx-volume-val">--</span>
            </div>
          </div>
          <div class="fx-grid">
            <button class="fx-tile fx-unsupported" type="button" data-action="unsupported" data-feature="工作模式">
              <span class="fx-tile-icon">${icon('work')}</span>
              <span><span class="fx-tile-title">工作模式</span><span class="fx-tile-sub">需官方 App / 设备按键</span></span>
            </button>
            <button class="fx-tile fx-unsupported" type="button" data-action="unsupported" data-feature="本地播放">
              <span class="fx-tile-icon">${icon('music')}</span>
              <span><span class="fx-tile-title">本地播放</span><span class="fx-tile-sub">需官方移动端 App</span></span>
            </button>
            <button class="fx-tile" type="button" data-route="/equalizer/custom">
              <span class="fx-tile-icon">${icon('eq')}</span>
              <span><span class="fx-tile-title">均衡器</span><span class="fx-tile-sub">PEQ / 自定义曲线</span></span>
            </button>
            <button class="fx-tile fx-unsupported" type="button" data-action="unsupported" data-feature="多媒体服务">
              <span class="fx-tile-icon">${icon('media')}</span>
              <span><span class="fx-tile-title">多媒体服务</span><span class="fx-tile-sub">需官方移动端 App</span></span>
            </button>
            <button class="fx-tile" type="button" data-route="/config/repair">
              <span class="fx-tile-icon">${icon('settings')}</span>
              <span><span class="fx-tile-title">设置</span><span class="fx-tile-sub">设备维护 / 动态配置</span></span>
            </button>
          </div>
          <div class="fx-sect-title"><span>自定义壁纸</span><span class="fx-volume-note">仅本地生效</span></div>
          <div class="fx-wall-preview" id="fx-wall-preview"></div>
          <div class="fx-wall-tools">
            <button class="fx-btn fx-primary" type="button" data-action="pick-wallpaper">选择图片</button>
            <button class="fx-btn" type="button" data-action="reset-wallpaper">恢复默认</button>
            <input type="file" id="fx-wall-file" accept="image/*" hidden>
          </div>
          <div class="fx-range-row"><span>透明度</span><input id="fx-wall-opacity" type="range" min="10" max="90" value="55"><span class="fx-range-val" id="fx-wall-opacity-val">55%</span></div>
          <div class="fx-range-row"><span>模糊</span><input id="fx-wall-blur" type="range" min="0" max="24" value="8"><span class="fx-range-val" id="fx-wall-blur-val">8px</span></div>
          <div class="fx-foot">
            本工具是飞傲官方网页版的本地封装，与飞傲官方无隶属关系。Wi‑Fi 音量使用本机实测的 FIIO Link 命令（TCP 12100），
            只发送音量值；工作模式、本地播放、多媒体服务仍请使用官方 App。壁纸和 IP 保存在本机浏览器存储，不上传。
          </div>
        </div>
      </section>
    `;
    document.body.appendChild(center);

    const file = $('#fx-wall-file', center);
    file.addEventListener('change', () => {
      const picked = file.files && file.files[0];
      if (picked) encodeWallpaper(picked);
      file.value = '';
    });

    center.addEventListener('click', (event) => {
      const target = event.target.closest('[data-action], [data-route]');
      if (!target) return;
      if (target.dataset.route) {
        go(target.dataset.route);
        return;
      }
      const action = target.dataset.action;
      if (action === 'close') closeCenter();
      if (action === 'wifi-connect') connectWifi();
      if (action === 'wifi-disconnect') disconnectWifi();
      if (action === 'volume-apply') applyVolume();
      if (action === 'unsupported') {
        toast((target.dataset.feature || '该功能') + '：官方 Web 版没有公开接口，请使用官方 App 或设备本体。');
      }
      if (action === 'pick-wallpaper') file.click();
      if (action === 'reset-wallpaper') {
        state.wallpaper = '';
        state.opacity = DEFAULTS.opacity;
        state.blur = DEFAULTS.blur;
        saveState();
        applyWallpaper();
        toast('已恢复默认背景');
      }
    });

    const opacity = $('#fx-wall-opacity', center);
    opacity.addEventListener('input', () => {
      state.opacity = Math.min(0.9, Math.max(0.1, Number(opacity.value) / 100));
      applyWallpaper();
      saveState();
    });
    const blur = $('#fx-wall-blur', center);
    blur.addEventListener('input', () => {
      state.blur = Math.min(24, Math.max(0, Number(blur.value)));
      applyWallpaper();
      saveState();
    });

    const volumeRange = $('#fx-volume-range', center);
    volumeRange.addEventListener('input', () => {
      const val = $('#fx-volume-val');
      if (val) val.textContent = volumeRange.value + ' / ' + volumeRange.max;
    });

    const wifiInput = $('#fx-wifi-ip', center);
    wifiInput.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') {
        event.preventDefault();
        connectWifi();
      }
    });

    return center;
  }

  function encodeWallpaper(file) {
    if (!file.type.startsWith('image/')) {
      toast('请选择图片文件');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const img = new Image();
      img.onload = () => {
        const maxW = 1920;
        const maxH = 1200;
        const ratio = Math.min(1, maxW / img.width, maxH / img.height);
        const w = Math.max(1, Math.round(img.width * ratio));
        const h = Math.max(1, Math.round(img.height * ratio));
        const canvas = document.createElement('canvas');
        canvas.width = w;
        canvas.height = h;
        const ctx = canvas.getContext('2d');
        ctx.fillStyle = '#0b0b0d';
        ctx.fillRect(0, 0, w, h);
        ctx.drawImage(img, 0, 0, w, h);
        const data = canvas.toDataURL('image/jpeg', 0.84);
        const before = state.wallpaper;
        state.wallpaper = data;
        if (!saveState()) {
          state.wallpaper = before;
          return;
        }
        applyWallpaper();
        toast('壁纸已应用（仅本地）');
      };
      img.onerror = () => toast('图片读取失败');
      img.src = String(reader.result || '');
    };
    reader.onerror = () => toast('图片读取失败');
    reader.readAsDataURL(file);
  }

  function setWifiState(status) {
    const next = status || {};
    wifiStatus = {
      connected: Boolean(next.connected),
      host: String(next.host || ''),
      currentVolume: Number.isFinite(next.currentVolume) ? next.currentVolume : null,
      maxVolume: Number.isFinite(next.maxVolume) ? next.maxVolume : null,
      error: String(next.error || ''),
    };
    if (wifiStatus.host) {
      state.wifiHost = wifiStatus.host;
      const input = $('#fx-wifi-ip');
      if (input && !input.matches(':focus')) input.value = wifiStatus.host;
    }

    const stateEl = $('#fx-wifi-state');
    if (stateEl) {
      stateEl.textContent = wifiStatus.connected
        ? '已连接 ' + (wifiStatus.host || 'K17')
        : (wifiStatus.error || '未连接');
      stateEl.style.color = wifiStatus.connected ? '#6ee7b7' : 'rgba(255,255,255,.5)';
    }

    const range = $('#fx-volume-range');
    const apply = $('[data-action="volume-apply"]');
    const val = $('#fx-volume-val');
    const note = $('#fx-volume-note');
    const max = wifiStatus.maxVolume && wifiStatus.maxVolume > 0 ? wifiStatus.maxVolume : 70;
    if (range) {
      range.max = String(max);
      if (wifiStatus.currentVolume !== null) range.value = String(wifiStatus.currentVolume);
      range.disabled = !wifiStatus.connected;
    }
    if (apply) apply.disabled = !wifiStatus.connected;
    if (val) {
      val.textContent = wifiStatus.connected && wifiStatus.currentVolume !== null
        ? wifiStatus.currentVolume + ' / ' + max
        : '--';
    }
    if (note) {
      note.textContent = wifiStatus.connected ? 'Wi‑Fi 直连 · 写入后读回确认' : '连接 Wi‑Fi 后可控制';
    }
    updateStatus();
  }

  async function refreshLinkStatus() {
    if (!link) return;
    try {
      const result = await link.status();
      if (result && result.ok) setWifiState(result.status);
    } catch {
      // 主进程未就绪时静默，不打扰页面。
    }
  }

  async function connectWifi() {
    if (!link) {
      toast('当前版本没有 Wi‑Fi 控制通道，请使用 1.0.5 或更高版本');
      return;
    }
    const input = $('#fx-wifi-ip');
    const host = (input && input.value ? input.value : '').trim();
    if (!/^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)[0-9.]+$/.test(host)) {
      toast('请输入 K17 的局域网 IP，例如 192.168.31.223');
      return;
    }
    const button = $('[data-action="wifi-connect"]');
    const stateEl = $('#fx-wifi-state');
    if (button) button.disabled = true;
    if (stateEl) stateEl.textContent = '连接中…';
    try {
      const result = await link.connect(host);
      if (result && result.ok) {
        state.wifiHost = host;
        saveState();
        setWifiState(result.status);
        toast('已连接 ' + host + '，音量可调');
      } else {
        const message = (result && result.error) || '连接失败';
        if (stateEl) stateEl.textContent = message;
        toast('连接失败：' + message);
      }
    } catch (err) {
      toast('连接失败：' + (err && err.message ? err.message : '未知错误'));
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function disconnectWifi() {
    if (!link) return;
    const button = $('[data-action="wifi-disconnect"]');
    if (button) button.disabled = true;
    try {
      const result = await link.disconnect();
      if (result && result.ok) setWifiState(result.status);
      toast('已断开 K17 Wi‑Fi');
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function applyVolume() {
    if (!link || !wifiStatus.connected) {
      toast('请先连接 K17 Wi‑Fi');
      return;
    }
    const range = $('#fx-volume-range');
    const button = $('[data-action="volume-apply"]');
    if (!range || !button) return;
    button.disabled = true;
    const value = Number(range.value);
    try {
      const result = await link.setVolume(value);
      if (result && result.ok) {
        setWifiState(result.status);
        toast('音量已设置为 ' + value);
      } else {
        toast('设置失败：' + ((result && result.error) || '设备未响应'));
      }
    } catch (err) {
      toast('设置失败：' + (err && err.message ? err.message : '未知错误'));
    } finally {
      button.disabled = false;
    }
  }

  function deviceName() {
    const candidates = $$('button, span, div').filter((el) => {
      if (el.children.length !== 0) return false;
      return /^FIIO\s+K\d+([A-Z0-9 ]*)$/i.test((el.textContent || '').trim());
    });
    if (!candidates.length) return '';
    return (candidates[0].textContent || '').trim();
  }

  function updateStatus() {
    const name = deviceName();
    const viaWifi = Boolean(wifiStatus.connected);
    const dot = $('#fx-status-dot');
    const text = $('#fx-status-text');
    const device = $('#fx-device-name');
    if (dot) dot.classList.toggle('fx-online', Boolean(name) || viaWifi);
    if (text) {
      text.textContent = name
        ? 'USB/串口设备已连接'
        : viaWifi
          ? 'Wi‑Fi 直连已连接，可调音量'
          : '等待连接设备，请在首页点“连接设备”';
    }
    if (device) device.textContent = name || (viaWifi ? 'K17 Wi‑Fi' : '未连接');
    const title = $('#fiio-x-title');
    if (title) {
      const label = name || (viaWifi ? 'K17' : '');
      title.textContent = (label ? label + ' ' : '') + '本地控制中心';
    }
  }

  function openCenter() {
    const center = ensureCenter();
    updateStatus();
    applyWallpaper();
    center.classList.add('fx-open');
    refreshLinkStatus();
  }

  function closeCenter() {
    const center = $('#' + PANEL_ID);
    if (center) center.classList.remove('fx-open');
  }

  function go(route) {
    closeCenter();
    if (location.pathname === route) return;
    try {
      history.pushState({}, '', route);
      window.dispatchEvent(new PopStateEvent('popstate'));
    } catch {
      location.assign(route);
      return;
    }
    setTimeout(() => {
      if (location.pathname !== route) location.assign(route);
    }, 260);
  }

  function redirectOfficialRecommend() {
    if (location.pathname !== '/equalizer/official-rec') return;
    try {
      history.replaceState({}, '', '/equalizer/custom');
      window.dispatchEvent(new PopStateEvent('popstate'));
    } catch {
      // ignore
    }
    setTimeout(() => {
      if (location.pathname === '/equalizer/official-rec') location.assign('/equalizer/custom');
    }, 280);
  }

  function hideByText(selector, text) {
    $$(selector).forEach((el) => {
      if ((el.textContent || '').trim() === text) {
        el.style.setProperty('display', 'none', 'important');
      }
    });
  }

  function sweep() {
    if (!document.body) return;
    hideByText('li, .el-menu-item, .el-tabs__item, [role="tab"]', '官方推荐');
    hideByText('li, .el-menu-item, .el-tabs__item, [role="tab"]', 'License');
    $$('.el-card').forEach((card) => {
      if ((card.innerText || '').includes('设备固件在线更新')) {
        card.style.setProperty('display', 'none', 'important');
      }
    });
    redirectOfficialRecommend();
    updateStatus();
  }

  function scheduleSweep() {
    clearTimeout(sweepTimer);
    sweepTimer = setTimeout(sweep, 80);
  }

  function watch() {
    if (!document.body) return;
    if (!window.__fiioLocalEnhanceObserver) {
      window.__fiioLocalEnhanceObserver = new MutationObserver(scheduleSweep);
      window.__fiioLocalEnhanceObserver.observe(document.body, { childList: true, subtree: true });
    }
    setInterval(() => {
      if (location.pathname !== lastPath) {
        lastPath = location.pathname;
        sweep();
      }
    }, 500);
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') closeCenter();
    });
  }

  function boot() {
    if (!document.body) return;
    ensureStyle();
    ensureLayer();
    ensureFab();
    ensureCenter();
    applyWallpaper();
    sweep();
    watch();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  } else {
    boot();
  }
})();
