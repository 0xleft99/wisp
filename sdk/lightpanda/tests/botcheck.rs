//! Probe public bot / fingerprint pages (not GeeTest).
//!
//! Sites: Sannysoft, Intoli, Incolumitas, Brotector, CreepJS, BrowserLeaks JS.
//! Local probe packs the same checks those pages run, so we can fill gaps
//! without waiting on a heavy third-party bundle.
//!
//! ```text
//! cargo test --manifest-path sdk/lightpanda/Cargo.toml --test botcheck -- --ignored --nocapture
//! BOTCHECK_ONLY=local cargo test --manifest-path sdk/lightpanda/Cargo.toml --test botcheck -- --ignored --nocapture
//! ```

use wisp::{Browser, Fingerprint};

const PROFILE: &str = r#"{
  "preset":"chrome-win",
  "language":"zh-CN",
  "languages":["zh-CN","zh","en"],
  "timezone":"Asia/Shanghai",
  "locale":"zh-CN",
  "acceptLanguage":"zh-CN,zh;q=0.9,en;q=0.8",
  "viewport":{"width":1920,"height":969},
  "outerWidth":1920,
  "outerHeight":1040
}"#;

const LOCAL: &str = r#"
(function () {
  function desc(obj, key) {
    try { return Object.getOwnPropertyDescriptor(obj, key) || Object.getOwnPropertyDescriptor(Object.getPrototypeOf(obj), key); }
    catch (e) { return null; }
  }
  function native(fn) {
    try { return Function.prototype.toString.call(fn).indexOf('[native code]') >= 0; }
    catch (e) { return false; }
  }
  var d = {};
  d.uaHeadless = /HeadlessChrome/.test(navigator.userAgent);
  d.webdriver = navigator.webdriver;
  d.webdriverType = typeof navigator.webdriver;
  var wd = desc(Navigator.prototype, 'webdriver');
  d.webdriverDesc = wd ? { get: typeof wd.get, native: wd.get ? native(wd.get) : false } : null;
  d.chrome = !!(window.chrome && window.chrome.runtime);
  d.chromeApp = !!(window.chrome && window.chrome.app);
  d.plugins = navigator.plugins.length;
  d.pluginArray = navigator.plugins && navigator.plugins.toString() === '[object PluginArray]';
  d.pluginId = navigator.plugins[0] === navigator.plugins.item(0);
  d.langs = navigator.languages && navigator.languages.length;
  d.langsSame = navigator.languages === navigator.languages;
  d.permNotif = typeof Notification !== 'undefined' ? Notification.permission : '';
  d.outer = [window.outerWidth, window.outerHeight];
  d.inner = [window.innerWidth, window.innerHeight];
  d.dpr = window.devicePixelRatio;
  d.hw = navigator.hardwareConcurrency;
  d.mem = navigator.deviceMemory;
  d.conn = navigator.connection ? { et: navigator.connection.effectiveType, rtt: navigator.connection.rtt, down: navigator.connection.downlink } : null;
  d.vendor = navigator.vendor;
  d.platform = navigator.platform;
  d.cookie = navigator.cookieEnabled;
  d.java = navigator.javaEnabled();
  d.beacon = typeof navigator.sendBeacon;
  d.getUserMedia = typeof navigator.getUserMedia;
  d.mediaDevices = !!(navigator.mediaDevices && navigator.mediaDevices.enumerateDevices);
  d.pdf = navigator.pdfViewerEnabled;
  d.productSub = navigator.productSub;
  d.maxTouch = navigator.maxTouchPoints;
  d.ontouch = 'ontouchstart' in window;
  d.notifNative = typeof Notification !== 'undefined' && native(Notification);
  d.webgl = (function () {
    try {
      var g = document.createElement('canvas').getContext('webgl');
      if (!g) return null;
      return { v: g.getParameter(g.VENDOR), r: g.getParameter(g.RENDERER) };
    } catch (e) { return String(e); }
  })();
  d.canvasIframe = (function () {
    try {
      var a = document.createElement('canvas');
      a.width = 16; a.height = 16;
      var ca = a.getContext('2d');
      ca.fillText('fp', 2, 12);
      var ua = a.toDataURL();
      var f = document.createElement('iframe');
      f.src = 'about:blank';
      document.body.appendChild(f);
      var b = f.contentDocument.createElement('canvas');
      b.width = 16; b.height = 16;
      var cb = b.getContext('2d');
      cb.fillText('fp', 2, 12);
      var ub = b.toDataURL();
      var chromeOk = !!(f.contentWindow && f.contentWindow.chrome && f.contentWindow.chrome.runtime);
      f.remove();
      return { same: ua === ub, chromeOk: chromeOk, len: ua.length };
    } catch (e) { return String(e); }
  })();
  d.protoLies = {
    ua: native(desc(Navigator.prototype, 'userAgent').get),
    plat: native(desc(Navigator.prototype, 'platform').get),
    langs: native(desc(Navigator.prototype, 'languages').get),
    plugins: native(desc(Navigator.prototype, 'plugins').get),
    webdriver: wd && wd.get ? native(wd.get) : false,
    toString: Function.prototype.toString.call(Function.prototype.toString).indexOf('[native code]') >= 0
  };
  d.cdc = Object.getOwnPropertyNames(window).filter(function (k) { return k.indexOf('cdc_') === 0 || k.indexOf('$cdc_') === 0; });
  d.selenium = !!(window.__selenium_evaluate || window._Selenium_IDE_Recorder || document.__selenium_evaluate);
  d.nightmare = !!(window.__nightmare);
  d.phantom = !!(window.callPhantom || window._phantom);
  d.process = typeof process;
  d.buffer = typeof Buffer;
  d.permissionsQuery = typeof navigator.permissions.query;
  d.notification = typeof Notification !== 'undefined' ? Notification.permission : '';
  d.screen = { w: screen.width, h: screen.height, aw: screen.availWidth, ah: screen.availHeight, cd: screen.colorDepth };
  d.chromeCsi = !!(window.chrome && typeof window.chrome.csi === 'function');
  d.chromeLoadTimes = !!(window.chrome && typeof window.chrome.loadTimes === 'function');
  d.clientInformation = window.clientInformation === navigator;
  d.speech = typeof speechSynthesis !== 'undefined';
  d.uaData = !!(navigator.userAgentData && navigator.userAgentData.brands);
  d.mimeKeys = Object.keys({ ...navigator.mimeTypes });
  d.pluginKeys = Object.keys({ ...navigator.plugins }).length;
  d.share = typeof navigator.share;
  d.canShare = typeof navigator.canShare === 'function' && navigator.canShare();
  d.appBadge = typeof navigator.setAppBadge;
  d.isExtended = screen.isExtended;
  try {
    var blob = new Blob(['postMessage({wd:navigator.webdriver,ua:navigator.userAgent,chrome:typeof chrome,plugins:typeof navigator.plugins,hw:navigator.hardwareConcurrency,plat:navigator.platform,productSub:navigator.productSub,langsSame:navigator.languages===navigator.languages,et:navigator.connection&&navigator.connection.effectiveType})'], { type: 'text/javascript' });
    var w = new Worker(URL.createObjectURL(blob));
    w.onmessage = function (e) { window.__lpWorkerNav = e.data; };
    w.onerror = function (e) { window.__lpWorkerNav = { err: String(e.message || e) }; };
  } catch (e) {
    window.__lpWorkerNav = { err: String(e) };
  }
  try {
    var img = document.createElement('img');
    img.id = 'lp-broken';
    img.src = 'https://127.0.0.1:9/__nope__.png';
    document.body.appendChild(img);
  } catch (e) {}
  navigator.permissions.query({ name: 'notifications' }).then(function (q) {
    window.__lpPerms = { perm: Notification.permission, state: q.state, mismatch: Notification.permission === 'denied' && q.state === 'prompt' };
  }).catch(function (e) { window.__lpPerms = { err: String(e) }; });
  return d;
})()
"#;

const YIDUN_CHALLENGE_DUMP: &str = r#"
(function () {
  function cls(el) { return el ? String(el.className || '').slice(0, 160) : ''; }
  function txt(el) { return el ? String(el.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 120) : ''; }
  var host = document.querySelector('.j-captcha');
  var widgets = [];
  document.querySelectorAll('.yidun, .yidun_slider, .yidun_bgimg, .yidun_jigsaw, .yidun_control, .yidun_tips').forEach(function (el) {
    if (widgets.length >= 14) return;
    var r = el.getBoundingClientRect();
    widgets.push({ tag: el.tagName, cls: cls(el), txt: txt(el), w: Math.round(r.width), h: Math.round(r.height) });
  });
  var imgs = [];
  document.querySelectorAll('.j-captcha img, .yidun img').forEach(function (img) {
    if (imgs.length >= 10) return;
    imgs.push({
      src: (img.currentSrc || img.src || '').slice(0, 140),
      nw: img.naturalWidth,
      nh: img.naturalHeight,
      w: img.width,
      h: img.height,
      ok: !!(img.complete && img.naturalWidth > 0)
    });
  });
  var res = [];
  try {
    performance.getEntriesByType('resource').forEach(function (e) {
      if (/getconf|\/api\/v3\/get|\/api\/v2\/get|\/check|yidun|cstaticdun|c\.dun\.163/.test(e.name)) {
        res.push({ n: e.name.slice(0, 150), t: e.initiatorType, dur: Math.round(e.duration) });
      }
    });
  } catch (e) {}
  var body = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  var tokenEl = document.querySelector('.j-captcha .yidun_input, .yidun_input');
  var token = tokenEl ? String(tokenEl.value || '') : '';
  return {
    title: document.title,
    initNE: typeof window.initNECaptcha,
    bar: !!document.querySelector('.yidun, .yidun_control'),
    slider: !!document.querySelector('.yidun_slider, .yidun_jigsaw, .yidun--jigsaw'),
    point: !!document.querySelector('.yidun--point, .yidun_icon-point') || /请依次点击|请点击/.test(body),
    bg: !!document.querySelector('.yidun_bgimg, .yidun_bg-img'),
    loadfail: !!document.querySelector('.yidun--loadfail, .yidun--error, .yidun--maxerror'),
    success: !!document.querySelector('.yidun--success') || /验证成功/.test(body),
    failText: /验证失败|网络错误|出错了|请重试|加载失败/.test(body),
    token: { n: token.length, head: token.slice(0, 24) },
    imgs: imgs,
    widgets: widgets.slice(0, 12),
    hostHtml: host ? String(host.innerHTML || '').replace(/\s+/g, ' ').slice(0, 360) : null,
    xhrs: window.__lpXhrs || [],
    errors: (window.__lpErrors || []).slice(0, 8),
    res: res.slice(0, 20)
  };
})()
"#;

struct LiveSite {
    name: &'static str,
    url: &'static str,
    ready: &'static str,
    dump: &'static str,
}

const SITES: &[LiveSite] = &[
    LiveSite {
        name: "sannysoft",
        url: "https://bot.sannysoft.com/",
        ready: r#"/passed|failed/i.test(document.body.innerText||'')"#,
        dump: r#"
(function () {
  var rows = [];
  document.querySelectorAll('table tr').forEach(function (tr) {
    var cells = Array.prototype.map.call(tr.querySelectorAll('td,th'), function (c) { return (c.innerText || '').replace(/\s+/g, ' ').trim(); });
    if (cells.length) rows.push(cells.join(' | '));
  });
  return { title: document.title, rows: rows.slice(0, 40) };
})()
"#,
    },
    LiveSite {
        name: "intoli",
        url: "https://intoli.com/blog/not-possible-to-block-chrome-headless/chrome-headless-test.html",
        ready: r#"/passed|failed/i.test(document.body.innerText||'')"#,
        dump: r#"
(function () {
  var rows = [];
  document.querySelectorAll('table tr').forEach(function (tr) {
    var cells = Array.prototype.map.call(tr.querySelectorAll('td,th'), function (c) { return (c.innerText || '').replace(/\s+/g, ' ').trim(); });
    if (cells.length) rows.push(cells.join(' | '));
  });
  return { title: document.title, rows: rows };
})()
"#,
    },
    LiveSite {
        name: "incolumitas",
        url: "https://bot.incolumitas.com/",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return {
    title: document.title,
    score: (text.match(/Behavioral Score[:\s]+([0-9.]+)/) || [])[1] || '',
    slice: text.slice(0, 1200)
  };
})()
"#,
    },
    LiveSite {
        name: "brotector",
        url: "https://ttlns.github.io/brotector/",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return { title: document.title, slice: text.slice(0, 1500) };
})()
"#,
    },
    LiveSite {
        name: "browserleaks-js",
        url: "https://browserleaks.com/javascript",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var rows = [];
  document.querySelectorAll('table tr').forEach(function (tr) {
    var cells = Array.prototype.map.call(tr.querySelectorAll('td,th'), function (c) { return (c.innerText || '').replace(/\s+/g, ' ').trim(); });
    if (cells.length >= 2) rows.push(cells.slice(0, 3).join(' | '));
  });
  return { title: document.title, rows: rows.slice(0, 50) };
})()
"#,
    },
    LiveSite {
        name: "deviceinfo-bot",
        url: "https://deviceandbrowserinfo.com/are_you_a_bot",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return { title: document.title, slice: text.slice(0, 1600) };
})()
"#,
    },
    LiveSite {
        name: "fingerprintjs",
        url: "https://fingerprintjs.github.io/fingerprintjs/",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return { title: document.title, slice: text.slice(0, 1200) };
})()
"#,
    },
    LiveSite {
        name: "scrapfly",
        url: "https://scrapfly.io/web-scraping-tools/automation-detector",
        ready: r#"(function(){var t=(document.body&&document.body.innerText)||'';return /Not Automated|Automated|Detected Signals|Safe Signals/.test(t) && t.length>400})()"#,
        dump: r#"
(function () {
  function txt(el) { return ((el && el.innerText) || '').replace(/\s+/g, ' ').trim(); }
  var cards = [];
  document.querySelectorAll('[class*="test"], [class*="signal"], [class*="result"], article, section, li').forEach(function (el) {
    var t = txt(el);
    if (t && t.length > 4 && t.length < 180) cards.push({ t: t, cls: String(el.className || '').slice(0, 60) });
  });
  var items = [];
  document.querySelectorAll('[data-status], [data-test], [class*="badge"], [class*="pass"], [class*="fail"], [class*="safe"], [class*="detect"]').forEach(function (el) {
    var t = txt(el);
    if (t && t.length < 80) items.push({ t: t, cls: String(el.className || '').slice(0, 50) });
  });
  return {
    title: document.title,
    ready: document.readyState,
    errors: window.__lpErrors || [],
    logs: (window.__lpLogs || []).slice(0, 20),
    summary: (function () {
      var t = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
      return {
        automated: /Not Automated/.test(t) ? 'not' : (/Automated/.test(t) ? 'yes' : '?'),
        detected: (t.match(/(\d+)\s*Detected Signals/) || [])[1] || '',
        safe: (t.match(/(\d+)\s*Safe Signals/) || [])[1] || '',
        suspicious: (t.match(/(\d+)\s*Suspicious Signals/) || [])[1] || '',
        total: (t.match(/(\d+)\s*Total Tests/) || [])[1] || ''
      };
    })(),
    tests: (typeof detectionResults !== 'undefined') ? detectionResults : null,
    items: items.slice(0, 40),
    cards: cards.slice(0, 40),
    probe: (function () {
      var out = {};
      out.wd = navigator.webdriver;
      out.wdIn = 'webdriver' in navigator;
      out.chrome = !!(window.chrome && window.chrome.runtime);
      out.plugins = navigator.plugins ? navigator.plugins.length : -1;
      out.mimes = navigator.mimeTypes ? navigator.mimeTypes.length : -1;
      out.uaHeadless = /HeadlessChrome/.test(navigator.userAgent);
      out.outer = [window.outerWidth, window.outerHeight];
      out.perm = typeof Notification !== 'undefined' ? Notification.permission : '';
      var hit = false;
      try {
        var e = new Error();
        Object.defineProperty(e, 'stack', { configurable: false, enumerable: false, get: function () { hit = true; return ''; } });
        console.debug(e);
      } catch (err) { out.cdpErr = String(err); }
      out.cdp = hit;
      out.cdc = Object.getOwnPropertyNames(window).filter(function (k) { return k.indexOf('cdc_') === 0 || k.indexOf('$cdc_') === 0; });
      out.selenium = !!(window._selenium || window._Selenium_IDE_Recorder);
      return out;
    })(),
    slice: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 1600)
  };
})()
"#,
    },
    LiveSite {
        name: "cleantalk",
        url: "https://cleantalk.org/am-i-a-bot",
        ready: r#"!!document.getElementById('ct-bot-run')"#,
        dump: r#"
(function () {
  function id(n) {
    var el = document.getElementById(n);
    return ((el && el.innerText) || '').replace(/\s+/g, ' ').trim();
  }
  var rows = [];
  var body = document.getElementById('ct-bot-breakdown');
  if (body) body.querySelectorAll('tr').forEach(function (el) {
    var t = ((el.innerText || '').replace(/\s+/g, ' ').trim());
    if (t) rows.push(t);
  });
  var btn = document.getElementById('ct-bot-run');
  var br = btn ? btn.getBoundingClientRect() : null;
  return {
    score: id('ct-bot-score'),
    badge: id('ct-bot-badge'),
    status: id('ct-bot-status'),
    type: id('ct-bot-test-type'),
    time: id('ct-bot-check-time'),
    checked: id('ct-bot-signals-total'),
    flagged: id('ct-bot-signals-flagged'),
    automation: id('ct-bot-cat-automation'),
    headless: id('ct-bot-cat-headless'),
    fingerprint: id('ct-bot-cat-fingerprint'),
    behavior: id('ct-bot-cat-behavior'),
    webdriver: id('ct-bot-webdriver'),
    webgl: id('ct-bot-webgl'),
    ua: id('ct-bot-ua'),
    ip: id('ct-bot-ip'),
    history: id('ct-bot-history'),
    breakdownStatus: id('ct-bot-breakdown-status'),
    btnBox: br ? [br.width, br.height, br.left, br.top] : null,
    rows: rows
  };
})()
"#,
    },
    LiveSite {
        name: "browserscan",
        url: "https://www.browserscan.net/zh/bot-detection",
        ready: r#"(function(){var t=(document.body&&document.body.innerText)||'';return t.indexOf('Webdriver')>=0 && t.indexOf('Navigator')>=0 && t.length>600})()"#,
        dump: r#"
(function () {
  function txt(el) { return ((el && el.innerText) || '').replace(/\s+/g, ' ').trim(); }
  var data = document.getElementById('__NUXT_DATA__');
  var root = document.getElementById('__nuxt') || document.getElementById('browserscan');
  var verdicts = [];
  document.querySelectorAll('h3, [class*=pass], [class*=error], [class*=result] span, [class*=summary] div').forEach(function (el) {
    var t = txt(el);
    if (t && t.length < 40) verdicts.push({ t: t, cls: String(el.className || '').slice(0, 50) });
  });
  return {
    title: document.title,
    ready: document.readyState,
    nuxt: typeof window.__NUXT__,
    bs: window.__BROWSER_SCAN__ ? Object.keys(window.__BROWSER_SCAN__) : null,
    dataId: !!data,
    dataSsr: data && data.dataset ? data.dataset.ssr : null,
    dataLen: data ? (data.textContent || '').length : -1,
    dataHead: data ? (data.textContent || '').slice(0, 80) : '',
    root: !!root,
    rootLen: root ? root.innerHTML.length : -1,
    errors: window.__lpErrors || [],
    logs: window.__lpLogs || [],
    results: (function () {
      var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
      var names = ['WebDriver Advance','WebDriver','Selenium','NightmareJS','PhantomJS','Awesomium','CefSharp','Cef','Coachjs','FMiner','Geb','Phantomas','Rhino','Webdriverio','Headless Chrome','CDP','Dev Tool'];
      var out = {};
      names.forEach(function (n) {
        var i = text.indexOf(n);
        if (i < 0) { out[n] = '?'; return; }
        var after = text.slice(i + n.length, i + n.length + 12);
        if (/机器人/.test(after)) out[n] = 'bot';
        else if (/正常/.test(after)) out[n] = 'ok';
        else out[n] = after.trim().slice(0, 10);
      });
      out.header = (text.match(/检测结果：[^\s]{1,8}/) || [])[0] || '';
      return out;
    })(),
    verdicts: verdicts.slice(0, 30),
    probe: (function () {
      var out = {};
      out.wd = navigator.webdriver;
      out.wdIn = 'webdriver' in navigator;
      var d = Object.getOwnPropertyDescriptor(Navigator.prototype, 'webdriver');
      out.wdDesc = d ? { get: typeof d.get, native: Function.prototype.toString.call(d.get).indexOf('[native code]') >= 0 } : null;
      var cdc = [];
      for (var k in window) {
        if (/^([a-z]){3}_.*_(Array|Promise|Symbol|Proxy|JSON|Object)$/.test(k)) cdc.push(k);
      }
      out.cdc = cdc;
      out.selenium = !!(window.__selenium_evaluate || document.__selenium_evaluate || window._Selenium_IDE_Recorder);
      var hit = false;
      try {
        var e = new Error();
        Object.defineProperty(e, 'stack', { configurable: false, enumerable: false, get: function () { hit = true; return ''; } });
        console.debug(e);
      } catch (err) { out.cdpErr = String(err); }
      out.cdp = hit;
      out.blob = typeof URL.createObjectURL;
      out.worker = typeof Worker;
      out.ua = navigator.userAgent;
      out.uaData = navigator.userAgentData ? navigator.userAgentData.brands : null;
      out.platform = navigator.platform;
      out.productSub = navigator.productSub;
      out.vendor = navigator.vendor;
      out.workerTest = window.__lpWorkerTest || null;
      out.bsWorker = window.__lpBsWorker || null;
      out.ssrComment = !!(root && root.innerHTML && root.innerHTML.indexOf('<!--') >= 0);
      out.anchorWd = txt(document.getElementById('anchor_webdriver')).slice(0, 80);
      out.anchorCdp = txt(document.getElementById('anchor_cdp')).slice(0, 80);
      var leaks = ['emit','Buffer','__utils__','awesomium','CefSharp','geb','spawn','domAutomation','domAutomationController','RunPerfTest','__phantomas','__nightmare','_phantom','callPhantom','__selenium_evaluate','__webdriver_evaluate'];
      out.leaks = leaks.filter(function (k) { return k in window; });
      var proto = navigator;
      var names = [];
      try {
        do { Object.getOwnPropertyNames(proto).forEach(function (k) { if (k !== 'hasOwnProperty') names.push(k); }); }
        while ((proto = Object.getPrototypeOf(proto)));
      } catch (err) { out.navWalkErr = String(err); }
      var navBad = [];
      var navNotNative = [];
      names.forEach(function (k) {
        try {
          var _v = navigator[k];
          var d = Object.getOwnPropertyDescriptor(navigator, k) || Object.getOwnPropertyDescriptor(Object.getPrototypeOf(navigator), k);
          var fn = d && (d.get || d.value);
          if (fn && typeof fn === 'function') {
            var s = Function.prototype.toString.call(fn);
            if (s.indexOf('[native code]') < 0) navNotNative.push(k);
          }
        } catch (err) { navBad.push({ k: k, err: String(err).slice(0, 80) }); }
      });
      out.navCount = names.length;
      out.navBad = navBad.slice(0, 12);
      out.navNotNative = navNotNative.slice(0, 20);
      return out;
    })(),
    scripts: (function () {
      var out = [];
      for (var i = 0; i < document.scripts.length && out.length < 20; i++) {
        var s = document.scripts[i];
        out.push({ t: s.type || '', src: (s.src || 'inline').slice(-70), defer: !!s.defer, async: !!s.async });
      }
      return out;
    })(),
    res: (function () {
      var out = [];
      try {
        performance.getEntriesByType('resource').forEach(function (e) {
          if (/\.(js|mjs|css)(\?|$)/.test(e.name) || /dist\//.test(e.name)) {
            out.push({ n: e.name.slice(-70), dur: Math.round(e.duration), sz: e.transferSize || 0 });
          }
        });
      } catch (e) {}
      return out.slice(0, 25);
    })(),
    vue: {
      nuxtApp: typeof window.$nuxt,
      vite: typeof window.__vite_is_modern_browser,
      comment: root ? ((root.innerHTML || '').match(/<!--[\s\S]{0,40}/) || [''])[0] : '',
      dataV: !!document.querySelector('[data-v-]'),
      appEl: !!document.querySelector('#__nuxt, #browserscan, [data-server-rendered]'),
      vueApp: !!(root && root.__vue_app__),
      elKeys: root ? Object.keys(root).filter(function (k) { return k.indexOf('vue') >= 0 || k.indexOf('__') === 0; }).slice(0, 20) : [],
      ids: Array.prototype.map.call(document.querySelectorAll('[id]'), function (el) { return el.id; }).slice(0, 25),
      inlineBs: /__BROWSER_SCAN__/.test(document.documentElement.innerHTML),
      payloadErr: window.__BROWSER_SCAN__ && window.__BROWSER_SCAN__._errors,
      payloadError: window.__BROWSER_SCAN__ && window.__BROWSER_SCAN__.error,
      payloadCfg: window.__BROWSER_SCAN__ && window.__BROWSER_SCAN__.config,
      sawNuxtData: window.__lpSawNuxtData || false,
      hasNuxtEl: !!document.getElementById('__nuxt'),
      inlines: (function () {
        var out = [];
        for (var i = 0; i < document.scripts.length; i++) {
          var s = document.scripts[i];
          if (!s.src) out.push({ t: s.type || '', h: (s.textContent || '').replace(/\s+/g, ' ').slice(0, 160) });
        }
        return out;
      })(),
      fetches: window.__lpFetches || [],
      mountTry: (function () {
        try {
          var a = document.querySelector('#__nuxt');
          var b = document.querySelector('#browserscan');
          return { nuxt: !!a, bs: !!b, pcGuess: a ? '#__nuxt' : (b ? '#browserscan' : null) };
        } catch (e) { return String(e); }
      })()
    },
    slice: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 700)
  };
})()
"#,
    },
    LiveSite {
        name: "creepjs",
        url: "https://abrahamjuliot.github.io/creepjs/",
        ready: r#"document.readyState==='complete'"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  var like = (text.match(/(\d+)% like headless[\s\S]{0,500}/) || [])[0] || '';
  return {
    title: document.title,
    likeHeadless: like.replace(/\s+/g, ' ').slice(0, 400),
    mimeKeys: Object.keys({ ...navigator.mimeTypes }),
    share: typeof navigator.share,
    appBadge: typeof navigator.setAppBadge,
    slice: text.slice(0, 900)
  };
})()
"#,
    },
    LiveSite {
        name: "selenium-detector",
        url: "https://hmaker.github.io/selenium-detector/",
        ready: r#"!!document.querySelector('.test-status')"#,
        dump: r#"
(function () {
  var tests = [];
  document.querySelectorAll('.test-status').forEach(function (el) {
    var row = el.parentElement;
    tests.push({
      t: ((row && row.innerText) || '').replace(/\s+/g, ' ').trim().slice(0, 120),
      cls: String(el.className || '')
    });
  });
  var passed = tests.filter(function (x) { return /passed/.test(x.cls) && !/detected/.test(x.cls); }).length;
  var detected = tests.filter(function (x) { return /detected/.test(x.cls); }).length;
  return { title: document.title, passed: passed, detected: detected, tests: tests, slice: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 900) };
})()
"#,
    },
    LiveSite {
        name: "detect-headless",
        url: "https://infosimples.github.io/detect-headless/",
        ready: r#"document.querySelectorAll('table tr').length > 2"#,
        dump: r#"
(function () {
  var rows = [];
  var headful = 0, headless = 0, unknown = 0;
  document.querySelectorAll('table tr').forEach(function (tr) {
    var cells = Array.prototype.map.call(tr.querySelectorAll('td,th'), function (c) { return (c.innerText || '').replace(/\s+/g, ' ').trim(); });
    if (!cells.length) return;
    var cls = String((tr.querySelector('td:last-child') || tr).className || '');
    if (/headful/.test(cls)) headful++;
    else if (/headless/.test(cls)) headless++;
    else if (/undefined/.test(cls)) unknown++;
    rows.push(cells.join(' | ') + (cls ? ' [' + cls + ']' : ''));
  });
  return { title: document.title, headful: headful, headless: headless, unknown: unknown, rows: rows };
})()
"#,
    },
    LiveSite {
        name: "rebrowser",
        url: "https://bot-detector.rebrowser.net/",
        ready: r#"document.querySelectorAll('#detections-table tr').length > 2"#,
        dump: r#"
(function () {
  var rows = [];
  document.querySelectorAll('#detections-table tr').forEach(function (tr) {
    var cells = Array.prototype.map.call(tr.querySelectorAll('td,th'), function (c) { return (c.innerText || '').replace(/\s+/g, ' ').trim(); });
    if (cells.length) rows.push(cells.join(' | '));
  });
  var json = ((document.getElementById('detections-json') || {}).textContent || '').replace(/\s+/g, ' ').slice(0, 800);
  return { title: document.title, rows: rows.slice(0, 30), json: json, slice: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 900) };
})()
"#,
    },
    LiveSite {
        name: "iphey",
        url: "https://iphey.com/",
        ready: r#"/real browser|virtual machine|suspicious|bot|trust|your browser/i.test(document.body.innerText||'')"#,
        dump: r#"
(function () {
  var text = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return {
    title: document.title,
    real: /looks like a real browser|you are a real user|real browser/i.test(text),
    bot: /bot|automat|headless|suspicious/i.test(text),
    slice: text.slice(0, 1200)
  };
})()
"#,
    },
    LiveSite {
        name: "yidun-sense",
        url: "https://dun.163.com/trial/sense",
        ready: r#"(function(){var el=document.querySelector('.j-captcha-sense .yidun_intellisense,.yidun_intellisense');if(!el)return false;var hide=(el.getAttribute('style')||'').indexOf('display: none')>=0||(el.getAttribute('style')||'').indexOf('display:none')>=0;return !hide;})()"#,
        dump: r#"
(function () {
  function cls(el) { return el ? String(el.className || '').slice(0, 160) : ''; }
  function txt(el) { return el ? String(el.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 160) : ''; }
  var host = document.querySelector('.j-captcha-sense');
  var kids = [];
  if (host) {
    for (var i = 0; i < host.children.length && kids.length < 12; i++) {
      var c = host.children[i];
      var r = c.getBoundingClientRect();
      kids.push({ tag: c.tagName, cls: cls(c), txt: txt(c), w: Math.round(r.width), h: Math.round(r.height) });
    }
  }
  var frames = [];
  document.querySelectorAll('iframe').forEach(function (f) {
    if (frames.length >= 8) return;
    var item = { src: (f.getAttribute('src') || '').slice(0, 120), id: f.id || '', name: f.name || '', disp: (f.style && f.style.display) || '', cw: typeof f.contentWindow };
    try { item.pm = f.contentWindow ? typeof f.contentWindow.postMessage : 'no'; } catch (e) { item.pm = String(e).slice(0, 80); }
    try { item.origin = f.contentWindow.location.href; } catch (e) { item.origin = String(e).slice(0, 80); }
    try { item.chrome = !!(f.contentWindow && f.contentWindow.chrome && f.contentWindow.chrome.runtime); } catch (e) { item.chrome = String(e).slice(0, 80); }
    try { item.doc = !!(f.contentWindow && f.contentWindow.document); } catch (e) { item.doc = String(e).slice(0, 80); }
    frames.push(item);
  });
  var probe = (function () {
    try {
      var f = document.createElement('iframe');
      f.style.display = 'none';
      document.body.appendChild(f);
      var cw = f.contentWindow;
      var out = { cw: typeof cw, pm: cw ? typeof cw.postMessage : 'no' };
      try { out.href = cw.location.href; } catch (e) { out.href = String(e).slice(0, 80); }
      try { out.doc = !!cw.document; } catch (e) { out.doc = String(e).slice(0, 80); }
      try { out.chrome = !!(cw.chrome && cw.chrome.runtime); } catch (e) { out.chrome = String(e).slice(0, 80); }
      try { cw.postMessage({ t: 1 }, '*'); out.pmOk = true; } catch (e) { out.pmErr = String(e).slice(0, 120); }
      f.remove();
      return out;
    } catch (e) { return { err: String(e).slice(0, 120) }; }
  })();
  var res = [];
  try {
    performance.getEntriesByType('resource').forEach(function (e) {
      if (/dun|163|yidun|captcha|126\.net/i.test(e.name)) {
        res.push({ n: e.name.slice(0, 140), t: e.initiatorType, dur: Math.round(e.duration) });
      }
    });
  } catch (e) {}
  var body = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  return {
    title: document.title,
    initNE: typeof window.initNECaptcha,
    yidun: !!document.querySelector('.yidun, .yidun_intellisense, .yidun_intelli-control'),
    successCls: !!document.querySelector('.yidun--success, .yidun_intellisense--success'),
    popup: !!document.querySelector('.yidun_bgimg, .yidun_jigsaw, .yidun_modal'),
    okText: /验证成功/.test(body),
    failText: /验证失败|网络错误|出错了|请重试|加载失败/.test(body),
    token: (function () {
      var el = document.querySelector('.j-captcha-sense .yidun_input, .yidun_input');
      var v = el ? String(el.value || '') : '';
      return { n: v.length, head: v.slice(0, 24) };
    })(),
    hostHtml: host ? String(host.innerHTML || '').replace(/\s+/g, ' ').slice(0, 400) : null,
    hostCls: host ? cls(host) : null,
    hostBox: host ? (function () { var r = host.getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })() : null,
    widgetCss: (function () {
      var el = document.querySelector('.j-captcha-sense .yidun_intellisense, .yidun_intellisense');
      if (!el || !window.getComputedStyle) return null;
      var cs = getComputedStyle(el);
      return { disp: cs.display, vis: cs.visibility, w: cs.width, h: cs.height, pos: cs.position, style: (el.getAttribute('style') || '').slice(0, 80) };
    })(),
    sheets: (function () {
      var n = 0, rules = 0, yd = 0;
      try {
        n = document.styleSheets.length;
        for (var i = 0; i < document.styleSheets.length; i++) {
          var list = document.styleSheets[i].cssRules || document.styleSheets[i].rules;
          if (!list) continue;
          rules += list.length;
          for (var j = 0; j < list.length && j < 400; j++) {
            var sel = String(list[j].selectorText || '');
            if (sel.indexOf('yidun') >= 0) yd++;
          }
        }
      } catch (e) { return { err: String(e).slice(0, 80) }; }
      return { n: n, rules: rules, yd: yd };
    })(),
    kids: kids,
    frames: frames,
    probe: probe,
    xhrs: window.__lpXhrs || [],
    errors: (window.__lpErrors || []).slice(0, 12),
    logs: (window.__lpLogs || []).slice(0, 16),
    res: res.slice(0, 25)
  };
})()
"#,
    },
    LiveSite {
        name: "yidun-jigsaw",
        url: "https://dun.163.com/trial/jigsaw",
        ready: r#"!!document.querySelector('.j-captcha .yidun, .j-captcha .yidun_control, .yidun')"#,
        dump: YIDUN_CHALLENGE_DUMP,
    },
    LiveSite {
        name: "yidun-point",
        url: "https://dun.163.com/trial/picture-click",
        ready: r#"!!document.querySelector('.j-captcha .yidun, .j-captcha .yidun_control, .yidun')"#,
        dump: YIDUN_CHALLENGE_DUMP,
    },
];

const HOOK: &str = r#"
(function () {
  if (window.__lpHook) return;
  window.__lpHook = true;
  window.__lpErrors = [];
  window.__lpLogs = [];
  window.__lpSawNuxtData = false;
  try {
    var ge = document.getElementById.bind(document);
    document.getElementById = function (id) {
      if (id === '__NUXT_DATA__') window.__lpSawNuxtData = true;
      return ge(id);
    };
  } catch (e) {}
  window.addEventListener('vite:preloadError', function (e) {
    window.__lpErrors.push({ vite: String((e && e.payload) || e) });
  });
  window.__lpFetches = [];
  window.__lpXhrs = [];
  try {
    var ofetch = window.fetch.bind(window);
    window.fetch = function (input, init) {
      var url = typeof input === 'string' ? input : (input && input.url) || String(input);
      var rec = { u: String(url).slice(0, 160), s: 'start' };
      window.__lpFetches.push(rec);
      return ofetch(input, init).then(function (res) {
        rec.s = res.status;
        return res;
      }, function (err) {
        rec.s = 'err';
        rec.e = String(err).slice(0, 80);
        throw err;
      });
    };
  } catch (e) {}
  try {
    var XO = XMLHttpRequest.prototype.open;
    var XS = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.open = function (method, url) {
      this.__lpUrl = String(url || '').slice(0, 160);
      return XO.apply(this, arguments);
    };
    XMLHttpRequest.prototype.send = function () {
      var xhr = this;
      if (/dun|163|yidun|captcha|126/i.test(xhr.__lpUrl || '')) {
        var rec = { u: xhr.__lpUrl, s: 'start' };
        window.__lpXhrs.push(rec);
        xhr.addEventListener('loadend', function () { rec.s = xhr.status; });
      }
      return XS.apply(this, arguments);
    };
  } catch (e) {}
  window.addEventListener('error', function (e) {
    window.__lpErrors.push({ msg: String(e.message || e), src: e.filename || '', line: e.lineno || 0 });
  });
  window.addEventListener('unhandledrejection', function (e) {
    window.__lpErrors.push({ rej: String(e.reason && e.reason.stack || e.reason) });
  });
  window.__lpWorkerTest = 'init';
  try {
    var blob = new Blob(["onmessage=function(){postMessage('ok')}"], { type: 'text/javascript' });
    var u = URL.createObjectURL(blob);
    var w = new Worker(u);
    w.onmessage = function () { window.__lpWorkerTest = 'ok'; w.terminate(); URL.revokeObjectURL(u); };
    w.onerror = function (e) { window.__lpWorkerTest = 'err ' + (e.message || e); };
    w.postMessage(1);
  } catch (e) {
    window.__lpWorkerTest = 'throw ' + e;
  }
  window.__lpBsWorker = { state: 'init' };
  try {
    var src = "onmessage=function(){postMessage('before');debugger;postMessage('after');}";
    var b2 = new Blob([src], { type: 'application/javascript' });
    var u2 = URL.createObjectURL(b2);
    var w2 = new Worker(u2);
    var t0 = 0;
    w2.onmessage = function (ev) {
      if (ev.data === 'before') {
        t0 = performance.now();
        window.__lpBsWorker = { state: 'before' };
        setTimeout(function () {
          if (window.__lpBsWorker.state === 'before') {
            window.__lpBsWorker = { state: 'timeout', bot: true };
            w2.terminate();
            URL.revokeObjectURL(u2);
          }
        }, 500);
      } else if (ev.data === 'after') {
        var dt = performance.now() - t0;
        window.__lpBsWorker = { state: 'after', dt: Math.round(dt), bot: dt > 100 };
        w2.terminate();
        URL.revokeObjectURL(u2);
      }
    };
    w2.onerror = function (e) { window.__lpBsWorker = { state: 'err', msg: String(e.message || e) }; };
    w2.postMessage('');
  } catch (e) {
    window.__lpBsWorker = { state: 'throw', msg: String(e) };
  }
  ['log','warn','error','info'].forEach(function (k) {
    var o = console[k] && console[k].bind(console);
    console[k] = function () {
      var a = [];
      for (var i = 0; i < arguments.length && i < 6; i++) a.push(String(arguments[i]).slice(0, 180));
      if (window.__lpLogs.length < 40) window.__lpLogs.push({ k: k, a: a });
      if (o) return o.apply(console, arguments);
    };
  });
})()
"#;

fn open_browser() -> Result<Browser, wisp::Error> {
    unsafe {
        std::env::set_var("TZ", "Asia/Shanghai");
        std::env::set_var("LANG", "zh_CN.UTF-8");
        std::env::set_var("LC_ALL", "zh_CN.UTF-8");
    }
    let mut browser = Browser::new()?;
    browser.set_wait_ms(20_000)?;
    browser.set_fingerprint(Fingerprint::json(PROFILE))?;
    browser.add_inject_script(HOOK)?;
    Ok(browser)
}

fn open_page(browser: &mut Browser, url: &str) -> Result<(), wisp::Error> {
    browser.open(url)?;
    let _ = browser.mouse_move(64.0, 80.0);
    let _ = browser.pump(40);
    Ok(())
}

fn run_local(browser: &mut Browser) -> Result<(), wisp::Error> {
    open_page(browser, "https://example.com")?;
    println!("BOTCHECK_LOCAL={}", browser.eval(LOCAL)?);
    let _ = browser.pump(400);
    println!(
        "BOTCHECK_PERMS={}",
        browser
            .eval("window.__lpPerms || null")
            .unwrap_or_else(|err| format!("err {err}"))
    );
    println!(
        "BOTCHECK_WORKER={}",
        browser
            .eval("window.__lpWorkerNav || null")
            .unwrap_or_else(|err| format!("err {err}"))
    );
    println!(
        "BOTCHECK_BROKEN={}",
        browser
            .eval(r#"(function(){var img=document.getElementById('lp-broken');if(!img)return null;return {w:img.width,h:img.height,nw:img.naturalWidth,nh:img.naturalHeight,complete:img.complete};})()"#)
            .unwrap_or_else(|err| format!("err {err}"))
    );
    Ok(())
}

fn click_selector(browser: &mut Browser, selector: &str) -> Result<(), wisp::Error> {
    let raw = browser.eval(&format!(
        r#"(function(){{var el=document.querySelector({sel});if(!el)return null;var r=el.getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2,r.width,r.height]}})()"#,
        sel = format!("{selector:?}")
    ))?;
    let nums: Vec<f64> = raw
        .trim_matches(|c| c == '[' || c == ']')
        .split(',')
        .filter_map(|s| s.trim().parse().ok())
        .collect();
    if nums.len() < 2 {
        return Err(wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: format!("{selector} xy: {raw}"),
        });
    }
    let (x, y) = (nums[0], nums[1]);
    println!("BOTCHECK_CLICK {selector} {x},{y} box={raw}");
    browser.mouse_move_on(selector, x, y)?;
    let _ = browser.pump(40);
    browser.mouse_down_on(selector, x, y)?;
    let _ = browser.pump(40);
    browser.mouse_up_on(selector, x, y)?;
    let _ = browser.pump(80);
    Ok(())
}

fn run_site(browser: &mut Browser, site: &LiveSite) -> Result<(), wisp::Error> {
    println!("BOTCHECK_SITE={}", site.name);
    open_page(browser, site.url)?;
    match browser.wait_script(site.ready, 18_000) {
        Ok(()) => println!("BOTCHECK_READY=ok"),
        Err(err) => println!("BOTCHECK_READY=err {err}"),
    }
    if site.name == "cleantalk" {
        println!(
            "BOTCHECK_CLEANTALK_BEFORE={}",
            browser
                .eval(site.dump)
                .unwrap_or_else(|err| format!("dump failed: {err}"))
        );
        let _ = browser.mouse_move(120.0, 160.0);
        let _ = browser.pump(80);
        let _ = browser.mouse_move(240.0, 220.0);
        let _ = browser.pump(80);
        click_selector(browser, "#ct-bot-run")?;
        let _ = browser.wait_script(
            r#"(function(){var el=document.getElementById('ct-bot-badge');var t=(el&&el.innerText)||'';return t && t.indexOf('Not Tested')<0;})()"#,
            8_000,
        );
    }
    if site.name == "yidun-sense" {
        println!(
            "BOTCHECK_YIDUN_BEFORE={}",
            browser
                .eval(site.dump)
                .unwrap_or_else(|err| format!("dump failed: {err}"))
        );
        let _ = browser.mouse_move(180.0, 220.0);
        let _ = browser.pump(80);
        let _ = browser.mouse_move(320.0, 280.0);
        let _ = browser.pump(80);
        let marked = browser
            .eval(
                r#"(function(){
  var nodes = document.querySelectorAll('.j-captcha-sense .yidun_intelli-control, .yidun_intelli-control, .yidun_intellisense');
  for (var i = 0; i < nodes.length; i++) {
    var y = nodes[i];
    var hide = (y.getAttribute('style') || '').indexOf('display: none') >= 0 || (y.getAttribute('style') || '').indexOf('display:none') >= 0;
    if (hide) continue;
    y.setAttribute('data-lp-yd', '1');
    var r = y.getBoundingClientRect();
    var cs = window.getComputedStyle ? getComputedStyle(y) : null;
    return {
      ok: true,
      cls: String(y.className || '').slice(0, 80),
      w: Math.round(r.width),
      h: Math.round(r.height),
      disp: cs ? cs.display : null,
      vis: cs ? cs.visibility : null
    };
  }
  return {ok:false, n:nodes.length};
})()"#,
            )
            .unwrap_or_else(|err| format!("mark failed: {err}"));
        println!("BOTCHECK_YIDUN_MARK={marked}");
        if marked.contains("\"ok\":true") || marked.contains("ok: true") {
            click_selector(browser, r#"[data-lp-yd="1"]"#)?;
        } else {
            let host_ok = browser
                .eval(r#"(function(){var el=document.querySelector('.j-captcha-sense');if(!el)return {ok:false};el.setAttribute('data-lp-yd','1');var r=el.getBoundingClientRect();return {ok:true,w:Math.round(r.width),h:Math.round(r.height),t:(el.innerText||'').replace(/\s+/g,' ').slice(0,40)};})()"#)
                .unwrap_or_else(|err| format!("host mark failed: {err}"));
            println!("BOTCHECK_YIDUN_HOST={host_ok}");
            if host_ok.contains("\"ok\":true") {
                click_selector(browser, r#"[data-lp-yd="1"]"#)?;
            }
        }
        let _ = browser.wait_script(
            r#"(function(){
  var t = ((document.body && document.body.innerText) || '');
  if (t.indexOf('验证成功') >= 0) return true;
  if (document.querySelector('.yidun--success, .yidun_intellisense--success')) return true;
  if (document.querySelector('.yidun_bgimg, .yidun_jigsaw, .yidun_slider')) return true;
  var el = document.querySelector('.yidun, .yidun_intellisense');
  return !!(el && /success|error|fail|load/i.test(el.className || ''));
})()"#,
            12_000,
        );
    }
    if site.name == "yidun-jigsaw" || site.name == "yidun-point" {
        println!(
            "BOTCHECK_YIDUN_BEFORE={}",
            browser
                .eval(site.dump)
                .unwrap_or_else(|err| format!("dump failed: {err}"))
        );
        let _ = browser.mouse_move(200.0, 240.0);
        let _ = browser.pump(80);
        let marked = browser
            .eval(
                r#"(function(){
  var nodes = document.querySelectorAll('.j-captcha .yidun_control, .j-captcha .yidun, .yidun_control, .yidun');
  for (var i = 0; i < nodes.length; i++) {
    var y = nodes[i];
    var hide = (y.getAttribute('style') || '').indexOf('display: none') >= 0 || (y.getAttribute('style') || '').indexOf('display:none') >= 0;
    if (hide) continue;
    y.setAttribute('data-lp-yd', '1');
    var r = y.getBoundingClientRect();
    return {ok:true, cls:String(y.className||'').slice(0,80), w:Math.round(r.width), h:Math.round(r.height)};
  }
  return {ok:false, n:nodes.length};
})()"#,
            )
            .unwrap_or_else(|err| format!("mark failed: {err}"));
        println!("BOTCHECK_YIDUN_MARK={marked}");
        if marked.contains("\"ok\":true") {
            click_selector(browser, r#"[data-lp-yd="1"]"#)?;
        }
        let _ = browser.wait_script(
            r#"(function(){
  if (document.querySelector('.yidun_bgimg, .yidun_jigsaw, .yidun_slider, .yidun--point, .yidun--loadfail, .yidun--error, .yidun--success')) return true;
  var t = ((document.body && document.body.innerText) || '');
  return /请依次点击|请点击|验证成功|加载失败|网络错误/.test(t);
})()"#,
            8_000,
        );
        let opened = browser
            .eval(r#"!!document.querySelector('.yidun_bgimg, .yidun_jigsaw, .yidun--point, img.yidun_bg-img')"#)
            .unwrap_or_default();
        if !opened.contains("true") {
            let tab = browser
                .eval(r#"(function(){var el=document.querySelector('[captcha-mode="embed"], .tcapt-tabs__tab[captcha-mode="embed"]');if(!el)return {ok:false};el.setAttribute('data-lp-yd-tab','1');return {ok:true,t:(el.innerText||'').slice(0,20)};})()"#)
                .unwrap_or_default();
            println!("BOTCHECK_YIDUN_EMBED={tab}");
            if tab.contains("\"ok\":true") {
                click_selector(browser, r#"[data-lp-yd-tab="1"]"#)?;
                let _ = browser.wait_script(
                    r#"!!document.querySelector('.yidun_bgimg, .yidun_jigsaw, .yidun--point, .yidun--loadfail')"#,
                    8_000,
                );
            }
        }
    }
    let extra = if site.name == "browserscan"
        || site.name == "scrapfly"
        || site.name == "cleantalk"
        || site.name == "yidun-sense"
        || site.name == "yidun-jigsaw"
        || site.name == "yidun-point"
        || site.name == "iphey"
        || site.name == "rebrowser"
    {
        8_000
    } else if site.name == "selenium-detector" || site.name == "detect-headless" {
        2_000
    } else {
        800
    };
    let _ = browser.pump(extra);
    println!(
        "BOTCHECK_{}={}",
        site.name.to_ascii_uppercase(),
        browser
            .eval(site.dump)
            .unwrap_or_else(|err| format!("dump failed: {err}"))
    );
    Ok(())
}

#[test]
#[ignore = "hits live bot-check pages; run with --ignored --nocapture"]
fn botcheck_public_sites() {
    let filter = std::env::var("BOTCHECK_ONLY").unwrap_or_default();
    let mut browser = open_browser().unwrap_or_else(|err| panic!("open browser: {err}"));
    if filter.is_empty() || filter == "local" {
        run_local(&mut browser).unwrap_or_else(|err| panic!("local probe: {err}"));
        if filter == "local" {
            return;
        }
    }
    for site in SITES {
        if !filter.is_empty() && site.name != filter {
            continue;
        }
        if let Err(err) = run_site(&mut browser, site) {
            println!("BOTCHECK_FAIL {} {err}", site.name);
        }
    }
}
