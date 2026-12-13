//! Official Yidun trial probe (`dun.163.com/trial/*` only).
//!
//! Sense must one-click, or survive a slider / picture-click downgrade.
//! Jigsaw must be dragged to a token. Point must click the tip characters
//! in order. Loading a puzzle image is not a pass.
//!
//! ```text
//! cargo test --manifest-path sdk/lightpanda/Cargo.toml --test yidun -- --ignored --nocapture yidun_official_all_levels
//! YIDUN_ONLY=jigsaw cargo test --manifest-path sdk/lightpanda/Cargo.toml --test yidun -- --ignored --nocapture yidun_official_all_levels
//! YIDUN_ONLY=point cargo test --manifest-path sdk/lightpanda/Cargo.toml --test yidun -- --ignored --nocapture yidun_official_all_levels
//! ```

mod common;

use image::RgbaImage;
use wisp::{Browser, Fingerprint};

const URL: &str = "https://dun.163.com/trial/sense";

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

const HOOK: &str = r#"
(function () {
  if (window.__lpYdReady) return 'hooked';
  window.__lpYdReady = true;
  window.__lpErrors = [];
  window.__lpXhrs = [];
  window.addEventListener('error', function (e) {
    window.__lpErrors.push({ msg: String(e.message || e), src: e.filename || '', line: e.lineno || 0 });
  });
  window.addEventListener('unhandledrejection', function (e) {
    window.__lpErrors.push({ rej: String(e.reason && e.reason.stack || e.reason) });
  });
  try {
    var AE = EventTarget.prototype.addEventListener;
    EventTarget.prototype.addEventListener = function (type, fn, opt) {
      try {
        var cls = (this && this.className) ? String(this.className) : '';
        if (type === 'pointerdown' || type === 'mousedown') {
          if (cls.indexOf('yidun_slider') >= 0) window.__lpYdBound = true;
        }
        if (cls.indexOf('yidun_intelli') >= 0 || cls.indexOf('yidun_intellisense') >= 0) {
          window.__lpYdListen = window.__lpYdListen || [];
          if (window.__lpYdListen.length < 40) {
            window.__lpYdListen.push({ t: String(type), cls: cls.slice(0, 72) });
          }
        }
      } catch (e2) {}
      return AE.apply(this, arguments);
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
        var rec = { u: xhr.__lpUrl, s: 'start', t: Date.now() };
        window.__lpXhrs.push(rec);
        xhr.addEventListener('loadend', function () { rec.s = xhr.status; rec.t = Date.now(); });
      }
      return XS.apply(this, arguments);
    };
  } catch (e) {}
  try {
    window.__lpScripts = [];
    var desc = Object.getOwnPropertyDescriptor(HTMLScriptElement.prototype, 'src');
    if (desc && desc.set) {
      Object.defineProperty(HTMLScriptElement.prototype, 'src', {
        configurable: true,
        enumerable: desc.enumerable,
        get: desc.get,
        set: function (v) {
          try { window.__lpScripts.push(String(v).slice(0, 180)); } catch (e4) {}
          return desc.set.call(this, v);
        }
      });
    }
    var ap = Element.prototype.appendChild;
    Element.prototype.appendChild = function (ch) {
      try {
        if (ch && ch.tagName === 'SCRIPT') {
          var src = String(ch.src || ch.getAttribute('src') || '');
          if (src) window.__lpScripts.push(src.slice(0, 180));
        }
      } catch (e3) {}
      return ap.apply(this, arguments);
    };
  } catch (e) {}
  try {
    var ofetch = window.fetch;
    if (ofetch) {
      window.fetch = function (input) {
        try {
          var u = typeof input === 'string' ? input : (input && input.url) || '';
          if (/dun|163|yidun|captcha|126/i.test(u)) {
            window.__lpXhrs.push({ u: String(u).slice(0, 160), s: 'fetch', t: Date.now() });
          }
        } catch (e5) {}
        return ofetch.apply(this, arguments);
      };
    }
  } catch (e) {}
  return 'hooked';
})()
"#;

const ENV: &str = r#"
(function () {
  var tz = '';
  try { tz = Intl.DateTimeFormat().resolvedOptions().timeZone || ''; } catch (e) {}
  return {
    ua: navigator.userAgent,
    vendor: navigator.vendor,
    platform: navigator.platform,
    webdriver: navigator.webdriver,
    language: navigator.language,
    plugins: navigator.plugins.length,
    mimeTypes: navigator.mimeTypes.length,
    chrome: !!(window.chrome && window.chrome.runtime),
    iframeChrome: (function () {
      try {
        var f = document.createElement('iframe');
        f.src = 'about:blank';
        document.body.appendChild(f);
        var w = f.contentWindow;
        var originOk = !!(w && w.location && w.location.origin === location.origin);
        var ok = !!(w && w.chrome && w.chrome.runtime && originOk);
        try { w.postMessage({ t: 1 }, { targetOrigin: '*' }); } catch (e) { return String(e); }
        f.remove();
        return ok;
      } catch (e) { return String(e); }
    })(),
    secure: window.isSecureContext,
    hasInit: typeof window.initNECaptcha,
    audio: typeof OfflineAudioContext,
    plugin0: navigator.plugins[0] ? navigator.plugins[0].name : '',
    langsSame: navigator.languages === navigator.languages,
    connection: navigator.connection ? navigator.connection.effectiveType : '',
    battery: typeof navigator.getBattery,
    userAct: navigator.userActivation ? { a: navigator.userActivation.isActive, h: navigator.userActivation.hasBeenActive } : null,
    sw: !!navigator.serviceWorker,
    clip: !!navigator.clipboard,
    clientInfo: window.clientInformation === navigator,
    chromeApp: !!(window.chrome && window.chrome.app),
    process: typeof process,
    buffer: typeof Buffer,
    dpr: window.devicePixelRatio,
    tz: tz,
    tzOff: new Date().getTimezoneOffset(),
    locale: (function () { try { return Intl.DateTimeFormat().resolvedOptions().locale || ''; } catch (e) { return ''; } })(),
    inner: [window.innerWidth, window.innerHeight],
    outer: [window.outerWidth, window.outerHeight],
    screen: [screen.width, screen.height, screen.availHeight]
  };
})()
"#;

const SENSE_READY: &str = r#"
(function () {
  var el = document.querySelector('.j-captcha-sense .yidun_intellisense, .yidun_intellisense');
  if (!el) return false;
  var hide = (el.getAttribute('style') || '').indexOf('display: none') >= 0
    || (el.getAttribute('style') || '').indexOf('display:none') >= 0;
  return !hide;
})()
"#;

const BAR_READY: &str = r#"
(function () {
  var el = document.querySelector('.j-captcha .yidun, .j-captcha .yidun_control, .yidun');
  if (!el) return false;
  return String(el.className || '').indexOf('yidun--loading') < 0;
})()
"#;

const WIDGET_PASSED: &str = r#"
(function () {
  if (document.querySelector('.yidun--success, .yidun_intellisense--success')) return true;
  var t = ((document.body && document.body.innerText) || '');
  if (t.indexOf('验证成功') >= 0) return true;
  var nodes = document.querySelectorAll('.yidun_input');
  for (var i = 0; i < nodes.length; i++) {
    if (String(nodes[i].value || '').length > 8) return true;
  }
  return false;
})()
"#;

const IMAGES_READY: &str = r#"
(function () {
  var host = document.querySelector('.yidun');
  var cls = host ? String(host.className || '') : '';
  if (cls.indexOf('yidun--loading') >= 0) return false;
  var bg = document.querySelector('img.yidun_bg-img, .yidun_bgimg img');
  var p = document.querySelector('img.yidun_jigsaw');
  var tip = ((document.querySelector('.yidun_tips') || {}).innerText || '');
  return !!(bg && p && bg.naturalWidth > 80 && p.naturalWidth > 20 && bg.complete && p.complete && /拖动|拼图/.test(tip));
})()
"#;

const POINT_READY: &str = r#"
(function () {
  var host = document.querySelector('.yidun');
  var cls = host ? String(host.className || '') : '';
  if (cls.indexOf('yidun--loading') >= 0) return false;
  var bg = document.querySelector('img.yidun_bg-img, .yidun_bgimg img');
  var tip = ((document.querySelector('.yidun_tips') || {}).innerText || '');
  return !!(/请依次点击/.test(tip) && bg && bg.naturalWidth > 80 && bg.complete);
})()
"#;

const POPUP_KIND: &str = r#"
(function () {
  var host = document.querySelector('.yidun');
  var cls = host ? String(host.className || '') : '';
  var tip = ((document.querySelector('.yidun_tips') || {}).innerText || '');
  var bg = document.querySelector('img.yidun_bg-img, .yidun_bgimg img');
  var piece = document.querySelector('img.yidun_jigsaw');
  var bgOk = !!(bg && bg.naturalWidth > 80 && bg.complete);
  if (/请依次点击/.test(tip) && bgOk) return 'point';
  if ((cls.indexOf('yidun--jigsaw') >= 0 || (piece && piece.naturalWidth > 20 && /拖动|拼图/.test(tip))) && bgOk) return 'jigsaw';
  return '';
})()
"#;

const POINT_TIP: &str = r#"
(function () {
  var tip = document.querySelector('.yidun_tips__content, .yidun_tips');
  return tip ? String(tip.innerText || '').replace(/\s+/g, ' ').trim() : '';
})()
"#;

const POINT_META: &str = r#"
(function () {
  function box(el) {
    if (!el) return null;
    var r = el.getBoundingClientRect();
    return { x: Math.round(r.x), y: Math.round(r.y), w: Math.round(r.width), h: Math.round(r.height) };
  }
  var bg = document.querySelector('img.yidun_bg-img, .yidun_bgimg img');
  var tip = document.querySelector('.yidun_tips, .yidun_tips__content');
  var imgs = [];
  document.querySelectorAll('.yidun img').forEach(function (el) {
    if (imgs.length >= 6) return;
    imgs.push({
      cls: String(el.className || '').slice(0, 40),
      w: el.naturalWidth || 0,
      h: el.naturalHeight || 0,
      src: String(el.currentSrc || el.src || '').slice(0, 180)
    });
  });
  return {
    tip: tip ? String(tip.innerText || '').replace(/\s+/g, ' ').trim() : '',
    bg: bg ? (bg.currentSrc || bg.src || '') : '',
    bgW: bg ? bg.naturalWidth : 0,
    bgH: bg ? bg.naturalHeight : 0,
    bgBox: box(bg),
    host: box(document.querySelector('.yidun')),
    imgs: imgs
  };
})()
"#;

const SLIDE_META: &str = r#"
(function () {
  function box(el, sel) {
    if (!el) return { sel: sel };
    var r = el.getBoundingClientRect();
    return {
      sel: sel,
      x: Math.round(r.x),
      y: Math.round(r.y),
      w: Math.round(r.width),
      h: Math.round(r.height),
      ow: el.offsetWidth,
      ol: el.offsetLeft,
      left: el.style.left || '',
      trans: el.style.transform || ''
    };
  }
  var bg = document.querySelector('img.yidun_bg-img, .yidun_bgimg img');
  var piece = document.querySelector('img.yidun_jigsaw');
  return {
    bg: bg ? (bg.currentSrc || bg.src || '') : '',
    piece: piece ? (piece.currentSrc || piece.src || '') : '',
    bgW: bg ? bg.naturalWidth : 0,
    bgH: bg ? bg.naturalHeight : 0,
    pieceW: piece ? piece.naturalWidth : 0,
    pieceH: piece ? piece.naturalHeight : 0,
    bgBox: box(bg, 'bg'),
    pieceBox: box(piece, 'piece'),
    slider: box(document.querySelector('.yidun_slider'), '.yidun_slider'),
    control: box(document.querySelector('.yidun_control'), '.yidun_control'),
    host: box(document.querySelector('.j-captcha .yidun, .yidun'), '.yidun')
  };
})()
"#;

const BUTTON_XY: &str = r#"
(function () {
  var el = document.querySelector('.yidun_slider');
  if (!el) return null;
  var r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()
"#;

const SLIDER_BOUND: &str = r#"
!!(window.__lpYdBound && document.querySelector('.yidun_slider'))
"#;

const ARM_SLIDER: &str = r#"
(function () {
  var b = document.querySelector('.yidun_slider');
  if (!b) return 'no-btn';
  if (b.__lpTap) return 'armed';
  b.__lpTap = true;
  window.__lpBtnEv = [];
  ['pointerdown','pointermove','pointerup','mousedown','mousemove','mouseup'].forEach(function (t) {
    b.addEventListener(t, function (e) {
      if (window.__lpBtnEv.length >= 80) return;
      window.__lpBtnEv.push({ t: t, x: e.clientX, y: e.clientY, btn: e.buttons, trusted: e.isTrusted, pt: e.pointerType || '' });
    }, true);
  });
  return 'armed';
})()
"#;

const SLIDER_AFTER: &str = r#"
(function () {
  var b = document.querySelector('.yidun_slider');
  var p = document.querySelector('img.yidun_jigsaw');
  var tokenEl = document.querySelector('.yidun_input');
  return {
    btnLeft: b ? b.style.left : '',
    btnTrans: b ? (b.style.transform || '') : '',
    btnX: b ? b.getBoundingClientRect().x : -1,
    btnOl: b ? b.offsetLeft : -1,
    pieceLeft: p ? p.style.left : '',
    pieceX: p ? p.getBoundingClientRect().x : -1,
    tokenN: tokenEl ? String(tokenEl.value || '').length : 0,
    got: window.__lpBtnEv || []
  };
})()
"#;

const REFRESH_XY: &str = r#"
(function () {
  var el = document.querySelector('.yidun_refresh, .yidun_refresh__icon, [class*="yidun_refresh"]');
  if (!el) return null;
  var r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()
"#;

const SNAP: &str = r#"
(function () {
  function cls(el) { return el ? String(el.className || '').slice(0, 160) : ''; }
  function txt(el) { return el ? String(el.innerText || '').replace(/\s+/g, ' ').trim().slice(0, 120) : ''; }
  var host = document.querySelector('.j-captcha-sense, .j-captcha');
  var widgets = [];
  document.querySelectorAll('.yidun, .yidun_slider, .yidun_bgimg, .yidun_jigsaw, .yidun_control, .yidun_tips, .yidun_intellisense, .yidun_intelli-control').forEach(function (el) {
    if (widgets.length >= 14) return;
    var r = el.getBoundingClientRect();
    widgets.push({ tag: el.tagName, cls: cls(el), txt: txt(el), w: Math.round(r.width), h: Math.round(r.height), x: Math.round(r.x), y: Math.round(r.y) });
  });
  var body = ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ');
  var tokenEl = document.querySelector('.yidun_input');
  var token = tokenEl ? String(tokenEl.value || '') : '';
  return {
    title: document.title,
    initNE: typeof window.initNECaptcha,
    bar: !!document.querySelector('.yidun, .yidun_control, .yidun_intellisense'),
    slider: !!document.querySelector('.yidun_slider, .yidun_jigsaw, .yidun--jigsaw'),
    point: !!document.querySelector('.yidun--point') || /请依次点击/.test(body),
    bg: !!document.querySelector('.yidun_bgimg, .yidun_bg-img, img.yidun_bg-img'),
    loadfail: !!document.querySelector('.yidun--loadfail, .yidun--maxerror'),
    erred: !!document.querySelector('.yidun--error'),
    maxerror: !!document.querySelector('.yidun--maxerror'),
    success: !!document.querySelector('.yidun--success, .yidun_intellisense--success') || /验证成功/.test(body),
    failText: /验证失败|网络错误|出错了|请重试|加载失败/.test(body),
    token: { n: token.length, head: token.slice(0, 24) },
    widgets: widgets.slice(0, 12),
    xhrs: window.__lpXhrs || [],
    errors: (window.__lpErrors || []).slice(0, 8),
    text: body.slice(0, 220)
  };
})()
"#;

const MARK_SENSE: &str = r#"
(function () {
  var host = document.querySelector('.j-captcha-sense .yidun_intellisense, .yidun_intellisense');
  var control = document.querySelector('.j-captcha-sense .yidun_intelli-control, .yidun_intelli-control');
  var el = control || host;
  if (!el) return { ok: false };
  document.querySelectorAll('[data-lp-yd]').forEach(function (n) { n.removeAttribute('data-lp-yd'); });
  el.setAttribute('data-lp-yd', '1');
  var box = host || el;
  var r = box.getBoundingClientRect();
  var cr = el.getBoundingClientRect();
  return {
    ok: true,
    cls: String(el.className || '').slice(0, 80),
    host: host ? String(host.className || '').slice(0, 80) : '',
    w: Math.round(r.width), h: Math.round(r.height),
    x: Math.round(r.x), y: Math.round(r.y),
    ew: Math.round(cr.width), eh: Math.round(cr.height),
    cx: r.left + Math.max(r.width, 20) / 2,
    cy: r.top + Math.max(r.height, 20) / 2
  };
})()
"#;

#[derive(Clone, Copy)]
enum OfficialKind {
    Sense,
    Jigsaw,
    Point,
}

struct OfficialCase {
    name: &'static str,
    url: &'static str,
    kind: OfficialKind,
}

struct Cursor {
    x: f64,
    y: f64,
    rng: common::Rng,
}

impl Cursor {
    fn new() -> Self {
        Self {
            x: 48.0,
            y: 62.0,
            rng: common::Rng::new(),
        }
    }
}

/// Official Yidun trial pages. Icon / inference still need other solvers.
const OFFICIAL: &[OfficialCase] = &[
    OfficialCase {
        name: "智能无感知-独立按钮",
        url: "https://dun.163.com/trial/sense",
        kind: OfficialKind::Sense,
    },
    OfficialCase {
        name: "滑动拼图-触发式",
        url: "https://dun.163.com/trial/jigsaw",
        kind: OfficialKind::Jigsaw,
    },
    OfficialCase {
        name: "文字点选-触发式",
        url: "https://dun.163.com/trial/picture-click",
        kind: OfficialKind::Point,
    },
];

fn open_page(url: &str) -> Result<Browser, wisp::Error> {
    unsafe {
        std::env::set_var("TZ", "Asia/Shanghai");
        std::env::set_var("LANG", "zh_CN.UTF-8");
        std::env::set_var("LC_ALL", "zh_CN.UTF-8");
    }
    let mut browser = Browser::new()?;
    browser.set_wait_ms(18_000)?;
    browser.set_fingerprint(Fingerprint::json(PROFILE))?;
    browser.add_inject_script(HOOK)?;
    browser.open(url)?;
    let _ = browser.eval(HOOK)?;
    let _ = browser.mouse_move(48.0, 62.0);
    let _ = browser.pump(16);
    Ok(browser)
}

fn snapshot(browser: &mut Browser) -> String {
    browser
        .eval(SNAP)
        .unwrap_or_else(|err| format!("snap failed: {err}"))
}

fn widget_passed(browser: &mut Browser) -> bool {
    matches!(browser.eval(WIDGET_PASSED), Ok(s) if s.contains("true"))
}

fn play_path(
    browser: &mut Browser,
    cur: &mut Cursor,
    steps: &[common::Step],
) -> Result<(), wisp::Error> {
    for step in steps {
        browser.mouse_move(step.x, step.y)?;
        browser.pump(step.wait_ms)?;
        cur.x = step.x;
        cur.y = step.y;
    }
    Ok(())
}

fn play_path_on(
    browser: &mut Browser,
    cur: &mut Cursor,
    sel: &str,
    steps: &[common::Step],
) -> Result<(), wisp::Error> {
    for step in steps {
        browser.mouse_move(step.x, step.y)?;
        browser.mouse_move_on(sel, step.x, step.y)?;
        browser.pump(step.wait_ms)?;
        cur.x = step.x;
        cur.y = step.y;
    }
    Ok(())
}

fn human_go(browser: &mut Browser, cur: &mut Cursor, x: f64, y: f64) -> Result<(), wisp::Error> {
    let steps = common::approach(&mut cur.rng, (cur.x, cur.y), (x, y));
    play_path(browser, cur, &steps)
}

fn human_click_on(
    browser: &mut Browser,
    cur: &mut Cursor,
    sel: &str,
    x: f64,
    y: f64,
) -> Result<(), wisp::Error> {
    human_go(browser, cur, x, y)?;
    browser.mouse_move_on(sel, x, y)?;
    browser.pump(common::hover_ms(&mut cur.rng))?;
    let jx = x + cur.rng.range(-0.8, 0.8);
    let jy = y + cur.rng.range(-0.6, 0.6);
    browser.mouse_move_on(sel, jx, jy)?;
    browser.pump(cur.rng.u(12, 28))?;
    browser.mouse_down_on(sel, jx, jy)?;
    browser.pump(common::down_ms(&mut cur.rng))?;
    browser.mouse_up_on(sel, jx, jy)?;
    browser.pump(common::up_ms(&mut cur.rng))?;
    cur.x = jx;
    cur.y = jy;
    Ok(())
}

fn wander_until(browser: &mut Browser, cur: &mut Cursor, ready: &str) {
    let spots = common::wander_targets(&mut cur.rng, 8);
    for (i, &(tx, ty)) in spots.iter().enumerate() {
        if browser.wait_script(ready, 40).is_ok() {
            break;
        }
        let _ = human_go(browser, cur, tx, ty);
        let _ = browser.pump(cur.rng.u(40, 120));
        if i >= 2 && browser.wait_script(ready, 20).is_ok() {
            break;
        }
    }
}

fn parse_xy(raw: &str) -> Option<(f64, f64)> {
    let s = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let mut parts = s.split(',');
    Some((
        parts.next()?.trim().parse().ok()?,
        parts.next()?.trim().parse().ok()?,
    ))
}

fn json_f64(raw: &str, key: &str) -> Option<f64> {
    let pat = format!("\"{key}\":");
    let rest = raw.split(&pat).nth(1)?;
    let tok = rest
        .split(|c: char| c == ',' || c == '}' || c == ' ')
        .find(|s| !s.is_empty())?;
    tok.trim().parse().ok()
}

fn short_click_on(
    browser: &mut Browser,
    cur: &mut Cursor,
    sel: &str,
    x: f64,
    y: f64,
) -> Result<(), wisp::Error> {
    for i in 1..=10 {
        let t = i as f64 / 10.0;
        let nx = cur.x + (x - cur.x) * t;
        let ny = cur.y + (y - cur.y) * t;
        browser.mouse_move(nx, ny)?;
        browser.pump(16)?;
        cur.x = nx;
        cur.y = ny;
    }
    browser.mouse_move_on(sel, x, y)?;
    browser.pump(70)?;
    browser.mouse_down_on(sel, x, y)?;
    browser.pump(52)?;
    browser.mouse_up_on(sel, x, y)?;
    cur.x = x;
    cur.y = y;
    Ok(())
}

fn click_sense(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    // The visible bar is 320×40, but `.yidun_intelli-control` is the 5px
    // progress chip (skipped by the generic width filter). Hit-testing the
    // bar center lands on `.yidun_classic-wrapper`. Yidun arms on the
    // control's mouseover, so events must be forced onto that node.
    let marked = browser.eval(MARK_SENSE)?;
    println!("YIDUN_MARK={marked}");
    let (x, y) = match (json_f64(&marked, "cx"), json_f64(&marked, "cy")) {
        (Some(cx), Some(cy)) => (cx, cy),
        _ => (680.0, 480.0),
    };
    if marked.contains("\"ok\":true") {
        println!("YIDUN_CLICK sense-control {x},{y}");
        short_click_on(browser, cur, r#"[data-lp-yd="1"]"#, x, y)?;
    }
    Ok(())
}

fn click_selector(
    browser: &mut Browser,
    cur: &mut Cursor,
    selector: &str,
) -> Result<(), wisp::Error> {
    let raw = browser.eval(&format!(
        r#"(function(){{var el=document.querySelector({sel});if(!el)return null;var r=el.getBoundingClientRect();return [r.left+Math.max(r.width,20)/2,r.top+Math.max(r.height,20)/2,r.width,r.height]}})()"#,
        sel = format!("{selector:?}")
    ))?;
    let (x, y) = parse_xy(&raw).ok_or_else(|| wisp::Error {
        kind: wisp::ErrorKind::Eval,
        message: format!("{selector} xy: {raw}"),
    })?;
    println!("YIDUN_CLICK {selector} {x},{y} box={raw}");
    human_click_on(browser, cur, selector, x, y)
}

fn mark_and_click(
    browser: &mut Browser,
    cur: &mut Cursor,
    host: &str,
) -> Result<bool, wisp::Error> {
    let marked = browser.eval(&format!(
        r#"(function(){{
  var nodes = document.querySelectorAll({sel});
  for (var i = 0; i < nodes.length; i++) {{
    var y = nodes[i];
    var hide = (y.getAttribute('style') || '').indexOf('display: none') >= 0
      || (y.getAttribute('style') || '').indexOf('display:none') >= 0;
    if (hide) continue;
    var r = y.getBoundingClientRect();
    if (r.width < 40 || r.height < 16) continue;
    y.setAttribute('data-lp-yd', '1');
    return {{ok:true, cls:String(y.className||'').slice(0,80), w:Math.round(r.width), h:Math.round(r.height), x:Math.round(r.x), y:Math.round(r.y)}};
  }}
  return {{ok:false, n:nodes.length}};
}})()"#,
        sel = format!("{host:?}")
    ))?;
    println!("YIDUN_MARK={marked}");
    if marked.contains("\"ok\":true") {
        click_selector(browser, cur, r#"[data-lp-yd="1"]"#)?;
        return Ok(true);
    }
    Ok(false)
}

fn open_jigsaw_panel(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    if browser.wait_script(IMAGES_READY, 400).is_ok() {
        return Ok(());
    }
    let _ = mark_and_click(
        browser,
        cur,
        ".j-captcha .yidun, .yidun, .j-captcha .yidun_control, .yidun_control",
    )?;
    if browser.wait_script(IMAGES_READY, 6_000).is_ok() {
        return Ok(());
    }
    let tab = browser
        .eval(r#"(function(){var el=document.querySelector('[captcha-mode="embed"], .tcapt-tabs__tab[captcha-mode="embed"]');if(!el)return {ok:false};el.setAttribute('data-lp-yd-tab','1');return {ok:true,t:(el.innerText||'').slice(0,20)};})()"#)
        .unwrap_or_default();
    println!("YIDUN_EMBED={tab}");
    if tab.contains("\"ok\":true") {
        click_selector(browser, cur, r#"[data-lp-yd-tab="1"]"#)?;
    }
    browser
        .wait_script(IMAGES_READY, 10_000)
        .map_err(|err| wisp::Error {
            kind: wisp::ErrorKind::Timeout,
            message: format!("jigsaw images never ready: {err}\n{}", snapshot(browser)),
        })
}

fn solve_jigsaw(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    const ADJ: [f64; 7] = [0.0, -4.0, 4.0, 8.0, -8.0, 12.0, -12.0];
    let mut adj_i = 0usize;
    let mut zeros = 0u32;
    for attempt in 0..12 {
        if snapshot(browser).contains("\"maxerror\":true") {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("slide maxerror\n{}", snapshot(browser)),
            });
        }
        if browser.wait_script(IMAGES_READY, 6_000).is_err() {
            open_jigsaw_panel(browser, cur)?;
        }
        let _ = browser.pump(if attempt == 0 { 1_100 } else { 500 });
        println!(
            "YIDUN_HOST_CLS={}",
            browser
                .eval(r#"(function(){var el=document.querySelector('.yidun');return el?String(el.className):''})()"#)
                .unwrap_or_default()
        );
        if attempt == 0 {
            println!(
                "YIDUN_SIZES={}",
                browser
                    .eval(
                        r#"(function(){function i(s){var el=document.querySelector(s);if(!el)return null;var r=el.getBoundingClientRect();return{s:s,ow:el.offsetWidth,cw:el.clientWidth,w:Math.round(r.width),h:Math.round(r.height)};}return{host:i('.yidun'),slider:i('.yidun_slider'),bg:i('.yidun_bgimg'),piece:i('img.yidun_jigsaw'),ctrl:i('.yidun_control')};})()"#
                    )
                    .unwrap_or_default()
            );
        }
        let meta = browser.eval(SLIDE_META)?;
        println!("YIDUN_SLIDE_META={meta}");
        let (bg, piece, nat_w) = parse_slide_meta(&meta).ok_or_else(|| wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: format!("slide meta: {meta}"),
        })?;
        let raw = find_gap(&bg, &piece).ok_or_else(|| wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: "gap not found".into(),
        })?;
        let disp = json_num(&meta, "w")
            .or_else(|| json_nested_num(&meta, "bgBox", "w"))
            .unwrap_or(320.0);
        let scale = if nat_w > 80.0 && disp > 80.0 {
            disp / nat_w
        } else {
            1.0
        };
        let slider_w = json_nested_num(&meta, "slider", "w").unwrap_or(40.0);
        let piece_w = json_num(&meta, "pieceW")
            .or_else(|| json_nested_num(&meta, "pieceBox", "w"))
            .unwrap_or(60.0);
        let rail = (slider_w - piece_w) / 2.0;
        let adj = ADJ[adj_i.min(ADJ.len() - 1)];
        // Core writes jigsaw.style.left from slider left plus (sliderW-pieceW)/2.
        let gap = ((raw - rail + adj) * scale).clamp(48.0, 280.0);
        println!(
            "YIDUN_GAP_TRY attempt={attempt} raw={raw} rail={rail} adj={adj} scale={scale} gap={gap} nat={nat_w} disp={disp}"
        );
        let moved = drag_slider(browser, cur, gap)?;
        if browser.wait_script(WIDGET_PASSED, 3_200).is_ok() || widget_passed(browser) {
            return Ok(());
        }
        let snap = snapshot(browser);
        println!("YIDUN_SLIDE_RETRY {snap}");
        if snap.contains("网络错误") || snap.contains("\"maxerror\":true") {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("slide rejected: {snap}"),
            });
        }
        if !moved {
            zeros += 1;
            if zeros >= 5 {
                return Err(wisp::Error {
                    kind: wisp::ErrorKind::Eval,
                    message: format!("slider never moved\n{snap}"),
                });
            }
            let _ = browser.pump(400);
            continue;
        }
        zeros = 0;
        adj_i += 1;
        if adj_i >= ADJ.len() {
            break;
        }
        let prev = json_str(&meta, "bg").unwrap_or_default();
        let _ = refresh_slider(browser, cur);
        for _ in 0..24 {
            browser.pump(120)?;
            let next = browser.eval(SLIDE_META).unwrap_or_default();
            let bg_url = json_str(&next, "bg").unwrap_or_default();
            if !bg_url.is_empty() && bg_url != prev {
                break;
            }
        }
    }
    Err(wisp::Error {
        kind: wisp::ErrorKind::Timeout,
        message: format!("slider not accepted\n{}", snapshot(browser)),
    })
}

fn drag_slider(browser: &mut Browser, cur: &mut Cursor, gap: f64) -> Result<bool, wisp::Error> {
    let _ = browser.eval(
        r#"(function(){var el=document.querySelector('.yidun_slider');if(el)el.setAttribute('data-lp-yd-sl','1');return el?el.className:''})()"#,
    );
    let _ = browser.wait_script(SLIDER_BOUND, 4_000);
    let _ = browser.pump(400);
    let (sx, sy) = parse_xy(&browser.eval(BUTTON_XY)?).ok_or_else(|| wisp::Error {
        kind: wisp::ErrorKind::Eval,
        message: "slider button missing".into(),
    })?;
    let _ = browser.eval(ARM_SLIDER);
    println!(
        "YIDUN_DRAG start={sx},{sy} gap={gap} bound={}",
        browser.eval("!!window.__lpYdBound").unwrap_or_default()
    );
    // Yidun binds pointerdown on `.yidun_slider` and pointerleave-as-end on the
    // float host. Stay on the handle; do not retarget moves onto body.
    const SEL: &str = ".yidun_slider";
    human_go(browser, cur, sx, sy)?;
    browser.mouse_move_on(SEL, sx, sy)?;
    browser.pump(common::hover_ms(&mut cur.rng))?;
    browser.mouse_down_on(SEL, sx, sy)?;
    browser.pump(common::down_ms(&mut cur.rng))?;
    let path = common::drag_x(&mut cur.rng, sx, sy, gap);
    play_path_on(browser, cur, SEL, &path)?;
    browser.mouse_move_on(SEL, sx + gap, sy)?;
    browser.pump(cur.rng.u(70, 120))?;
    browser.mouse_up_on(SEL, sx + gap, sy)?;
    browser.pump(500)?;
    let after = browser.eval(SLIDER_AFTER).unwrap_or_default();
    println!("YIDUN_AFTER_DRAG={after}");
    let moved = json_str(&after, "btnLeft")
        .and_then(|s| s.trim_end_matches("px").parse::<f64>().ok())
        .unwrap_or(0.0)
        > 4.0
        || json_num(&after, "btnOl").unwrap_or(0.0) > 4.0;
    Ok(moved)
}

fn refresh_slider(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    let raw = browser.eval(REFRESH_XY).unwrap_or_default();
    if let Some((x, y)) = parse_xy(&raw) {
        human_click_on(browser, cur, ".yidun_refresh", x, y)?;
    }
    Ok(())
}

fn parse_slide_meta(raw: &str) -> Option<(Vec<u8>, Vec<u8>, f64)> {
    let bg = json_str(raw, "bg")?;
    let piece = json_str(raw, "piece")?;
    if bg.len() < 8 || piece.len() < 8 {
        return None;
    }
    let nat_w = json_num(raw, "bgW").unwrap_or(320.0);
    let bg_bytes = curl_bytes(&bg)?;
    let piece_bytes = curl_bytes(&piece)?;
    println!(
        "YIDUN_IMGS bg={} piece={} natW={nat_w}",
        bg_bytes.len(),
        piece_bytes.len()
    );
    Some((bg_bytes, piece_bytes, nat_w))
}

fn json_str(raw: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\":");
    let rest = raw.split_once(&needle)?.1.trim();
    if rest.starts_with("null") {
        return Some(String::new());
    }
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

fn json_num(raw: &str, key: &str) -> Option<f64> {
    let needle = format!("\"{key}\":");
    let rest = raw.split_once(&needle)?.1.trim();
    let num: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    num.parse().ok()
}

fn json_nested_num(raw: &str, obj: &str, key: &str) -> Option<f64> {
    let start = raw.find(&format!("\"{obj}\":"))?;
    json_num(&raw[start..], key)
}

fn curl_bytes(url: &str) -> Option<Vec<u8>> {
    let out = std::process::Command::new("curl")
        .args([
            "-sL",
            "--max-time",
            "15",
            "-A",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36",
            url,
        ])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.len() < 80 {
        println!("YIDUN_CURL_FAIL {url} len={}", out.stdout.len());
        return None;
    }
    Some(out.stdout)
}

fn find_gap(bg: &[u8], piece: &[u8]) -> Option<f64> {
    let bg = match image::load_from_memory(bg) {
        Ok(img) => img.to_rgba8(),
        Err(err) => {
            println!("YIDUN_IMG_BG {err}");
            return None;
        }
    };
    let piece = match image::load_from_memory(piece) {
        Ok(img) => img.to_rgba8(),
        Err(err) => {
            println!("YIDUN_IMG_PIECE {err}");
            return None;
        }
    };
    let matched = match_piece(&bg, &piece);
    let edged = hole_edge(&bg);
    let skip = piece.width().max(48) as f64;
    let right = bg.width().saturating_sub(24) as f64;
    let x = match (matched, edged) {
        (Some(m), Some(e)) if m <= skip + 4.0 && e > skip && e < right => e,
        (Some(m), Some(e)) if (m - e).abs() > 50.0 && e > skip && e < right && m <= skip + 4.0 => e,
        (Some(m), _) if m > skip + 4.0 => m,
        (_, Some(e)) if e > skip && e < right => e,
        (Some(m), _) => m,
        _ => return None,
    };
    println!(
        "YIDUN_GAP_SCORE x={x} match={matched:?} edge={edged:?} bg={}x{} piece={}x{}",
        bg.width(),
        bg.height(),
        piece.width(),
        piece.height()
    );
    Some(x)
}

fn match_piece(bg: &RgbaImage, piece: &RgbaImage) -> Option<f64> {
    let bw = bg.width();
    let bh = bg.height();
    let pw = piece.width();
    let ph = piece.height().min(bh);
    if bw < 80 || pw < 16 || ph < 16 {
        return None;
    }
    let has_alpha = (0..ph)
        .step_by(4)
        .any(|y| (0..pw).step_by(4).any(|x| piece.get_pixel(x, y).0[3] < 200));
    // The piece rests on the left of the rail; the hole is further right.
    let skip = pw.max(48);
    let end = bw.saturating_sub(pw).max(skip + 1);
    let mut best_x = skip;
    let mut best = i64::MIN;
    for x in skip..end {
        let mut dark = 0i64;
        let mut n = 0i64;
        let mut edge = 0i64;
        for py in 0..ph {
            for px in 0..pw {
                let p = piece.get_pixel(px, py).0;
                if has_alpha && p[3] < 160 {
                    continue;
                }
                let b = bg.get_pixel(x + px, py).0;
                let lum = b[0] as i64 + b[1] as i64 + b[2] as i64;
                dark += 420 - lum;
                n += 1;
                if has_alpha {
                    let left_a = if px == 0 {
                        0
                    } else {
                        piece.get_pixel(px - 1, py).0[3]
                    };
                    if left_a < 160 && x + px > 0 {
                        let a = bg.get_pixel(x + px - 1, py).0;
                        edge += a[0].abs_diff(b[0]) as i64
                            + a[1].abs_diff(b[1]) as i64
                            + a[2].abs_diff(b[2]) as i64;
                    }
                }
            }
        }
        let score = if n > 0 {
            dark / n + edge / 90
        } else {
            i64::MIN
        };
        if score > best {
            best = score;
            best_x = x;
        }
    }
    println!("YIDUN_MATCH best={best_x} score={best} alpha={has_alpha}");
    if best < -80 {
        return None;
    }
    Some(best_x as f64)
}

fn hole_edge(bg: &RgbaImage) -> Option<f64> {
    let w = bg.width();
    let h = bg.height();
    if w < 80 || h < 20 {
        return None;
    }
    let mut scores = vec![0u64; w as usize];
    for x in 1..w {
        for y in 0..h {
            let a = bg.get_pixel(x - 1, y).0;
            let b = bg.get_pixel(x, y).0;
            let d = a[0].abs_diff(b[0]) as u64
                + a[1].abs_diff(b[1]) as u64
                + a[2].abs_diff(b[2]) as u64;
            if d > 28 {
                scores[x as usize] += d;
            }
        }
    }
    let skip = 36u32;
    let mut best_x = skip;
    let mut best = 0u64;
    for x in skip..w.saturating_sub(24) {
        if scores[x as usize] > best {
            best = scores[x as usize];
            best_x = x;
        }
    }
    println!("YIDUN_EDGE peak={best_x} score={best}");
    if best < 800 {
        return None;
    }
    Some(best_x as f64)
}

fn popup_kind(browser: &mut Browser) -> String {
    browser
        .eval(POPUP_KIND)
        .unwrap_or_default()
        .trim()
        .trim_matches('"')
        .to_string()
}

fn wait_popup(browser: &mut Browser, ms: u32) -> String {
    let steps = (ms / 200).max(1);
    for _ in 0..steps {
        let kind = popup_kind(browser);
        if kind == "point" || kind == "jigsaw" {
            return kind;
        }
        let _ = browser.pump(200);
    }
    popup_kind(browser)
}

fn open_point_panel(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    if browser.wait_script(POINT_READY, 400).is_ok() {
        return Ok(());
    }
    let _ = mark_and_click(
        browser,
        cur,
        ".j-captcha .yidun, .yidun, .j-captcha .yidun_control, .yidun_control",
    )?;
    if browser.wait_script(POINT_READY, 6_000).is_ok() {
        return Ok(());
    }
    browser
        .wait_script(POINT_READY, 10_000)
        .map_err(|err| wisp::Error {
            kind: wisp::ErrorKind::Timeout,
            message: format!("point image never ready: {err}\n{}", snapshot(browser)),
        })
}

fn solve_point(browser: &mut Browser, cur: &mut Cursor) -> Result<(), wisp::Error> {
    let font = common::point::load_cjk_font().ok_or_else(|| wisp::Error {
        kind: wisp::ErrorKind::Eval,
        message: "no CJK font (set YIDUN_FONT or install YaHei / Noto Sans CJK)".into(),
    })?;
    for attempt in 0..6 {
        if snapshot(browser).contains("\"maxerror\":true") {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("point maxerror\n{}", snapshot(browser)),
            });
        }
        if browser.wait_script(POINT_READY, 6_000).is_err() {
            open_point_panel(browser, cur)?;
        }
        let _ = browser.pump(if attempt == 0 { 700 } else { 360 });
        let meta = browser.eval(POINT_META)?;
        println!("YIDUN_POINT_META={meta}");
        let tip = browser.eval(POINT_TIP).unwrap_or_default();
        let mut chars = common::point::parse_tip_chars(&tip);
        if chars.len() < 2 {
            chars = common::point::parse_tip_chars(&meta);
        }
        println!("YIDUN_POINT_CHARS={chars:?} tip={tip}");
        if chars.len() < 2 {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("point tip has no chars: {tip}"),
            });
        }
        let bg_url = json_str(&meta, "bg").unwrap_or_default();
        let bg_bytes = curl_bytes(&bg_url).ok_or_else(|| wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: format!("point bg download failed: {bg_url}"),
        })?;
        let bg = image::load_from_memory(&bg_bytes)
            .map_err(|err| wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("point bg decode: {err}"),
            })?
            .to_rgba8();
        let nat_w = json_num(&meta, "bgW").unwrap_or(bg.width() as f64);
        let disp = json_nested_num(&meta, "bgBox", "w").unwrap_or(320.0);
        let scale = if nat_w > 40.0 && disp > 40.0 {
            disp / nat_w
        } else {
            1.0
        };
        let box_x = json_nested_num(&meta, "bgBox", "x").unwrap_or(520.0);
        let box_y = json_nested_num(&meta, "bgBox", "y").unwrap_or(380.0);
        let pts = match common::point::find_chars(&bg, &chars, &font) {
            Some(p) => p,
            None => {
                let _ = bg.save("/tmp/yd-point-bg.png");
                println!("YIDUN_POINT_DUMP=/tmp/yd-point-bg.png");
                let _ = refresh_slider(browser, cur);
                continue;
            }
        };
        println!("YIDUN_POINT_XY attempt={attempt} scale={scale} pts={pts:?}");
        const SEL: &str = "img.yidun_bg-img";
        for (x, y) in &pts {
            let cx = box_x + x * scale;
            let cy = box_y + y * scale;
            println!("YIDUN_POINT_CLICK {cx:.1},{cy:.1}");
            human_click_on(browser, cur, SEL, cx, cy)?;
            browser.pump(cur.rng.u(160, 320))?;
        }
        if browser.wait_script(WIDGET_PASSED, 3_400).is_ok() || widget_passed(browser) {
            return Ok(());
        }
        let snap = snapshot(browser);
        println!("YIDUN_POINT_RETRY {snap}");
        if snap.contains("网络错误") || snap.contains("\"maxerror\":true") {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("point rejected: {snap}"),
            });
        }
        let prev = bg_url;
        let _ = refresh_slider(browser, cur);
        for _ in 0..20 {
            browser.pump(120)?;
            let next = browser.eval(POINT_META).unwrap_or_default();
            let url = json_str(&next, "bg").unwrap_or_default();
            if !url.is_empty() && url != prev {
                break;
            }
        }
    }
    Err(wisp::Error {
        kind: wisp::ErrorKind::Timeout,
        message: format!("point not accepted\n{}", snapshot(browser)),
    })
}

fn finish_passed(browser: &mut Browser, case: &str, kind: &str) -> Result<(), wisp::Error> {
    let snap = snapshot(browser);
    let ok = widget_passed(browser);
    println!(
        "YIDUN_{}={} case={}",
        kind.to_ascii_uppercase(),
        if ok { "pass" } else { "fail" },
        case
    );
    println!("{snap}");
    if ok {
        Ok(())
    } else {
        Err(wisp::Error {
            kind: wisp::ErrorKind::Timeout,
            message: format!("{case} {kind} did not pass\n{snap}"),
        })
    }
}

fn run_official(case: &OfficialCase) -> Result<(), wisp::Error> {
    println!("YIDUN_CASE={}", case.name);
    let mut browser = open_page(case.url)?;
    let mut cur = Cursor::new();
    println!(
        "YIDUN_ENV={}",
        browser
            .eval(ENV)
            .unwrap_or_else(|err| format!("env failed: {err}"))
    );
    match case.kind {
        OfficialKind::Sense => {
            wander_until(&mut browser, &mut cur, SENSE_READY);
            browser
                .wait_script(SENSE_READY, 25_000)
                .map_err(|err| wisp::Error {
                    kind: wisp::ErrorKind::Timeout,
                    message: format!(
                        "sense widget never ready: {err}\n{}",
                        snapshot(&mut browser)
                    ),
                })?;
            println!("YIDUN_BEFORE={}", snapshot(&mut browser));
            if !widget_passed(&mut browser) {
                click_sense(&mut browser, &mut cur)?;
            }
            if browser.wait_script(WIDGET_PASSED, 8_000).is_ok() || widget_passed(&mut browser) {
                return finish_passed(&mut browser, case.name, "sense");
            }
            match wait_popup(&mut browser, 5_000).as_str() {
                "jigsaw" => {
                    println!("YIDUN_SENSE_DOWNGRADE=jigsaw");
                    solve_jigsaw(&mut browser, &mut cur)?;
                }
                "point" => {
                    println!("YIDUN_SENSE_DOWNGRADE=point");
                    solve_point(&mut browser, &mut cur)?;
                }
                other => {
                    println!("YIDUN_SENSE_DOWNGRADE={other}");
                }
            }
            finish_passed(&mut browser, case.name, "sense")
        }
        OfficialKind::Jigsaw => {
            wander_until(&mut browser, &mut cur, BAR_READY);
            browser
                .wait_script(BAR_READY, 25_000)
                .map_err(|err| wisp::Error {
                    kind: wisp::ErrorKind::Timeout,
                    message: format!("jigsaw bar never ready: {err}\n{}", snapshot(&mut browser)),
                })?;
            println!("YIDUN_BEFORE={}", snapshot(&mut browser));
            open_jigsaw_panel(&mut browser, &mut cur)?;
            solve_jigsaw(&mut browser, &mut cur)?;
            finish_passed(&mut browser, case.name, "jigsaw")
        }
        OfficialKind::Point => {
            wander_until(&mut browser, &mut cur, BAR_READY);
            browser
                .wait_script(BAR_READY, 25_000)
                .map_err(|err| wisp::Error {
                    kind: wisp::ErrorKind::Timeout,
                    message: format!("point bar never ready: {err}\n{}", snapshot(&mut browser)),
                })?;
            println!("YIDUN_BEFORE={}", snapshot(&mut browser));
            open_point_panel(&mut browser, &mut cur)?;
            solve_point(&mut browser, &mut cur)?;
            finish_passed(&mut browser, case.name, "point")
        }
    }
}

#[test]
#[ignore = "hits live official Yidun trials; run with --ignored --nocapture"]
fn yidun_official_env() {
    let mut browser = open_page(URL).expect("start lightpanda");
    println!(
        "YIDUN_ENV={}",
        browser
            .eval(ENV)
            .unwrap_or_else(|err| format!("env failed: {err}"))
    );
}

#[test]
#[ignore = "hits live official Yidun trials; run with --ignored --nocapture"]
fn yidun_official_all_levels() {
    let filter = std::env::var("YIDUN_ONLY").unwrap_or_default();
    if let Ok(url) = std::env::var("YIDUN_CHILD_URL") {
        let case = OFFICIAL
            .iter()
            .find(|c| c.url == url)
            .unwrap_or_else(|| panic!("unknown official url {url}"));
        run_official(case).unwrap_or_else(|err| panic!("{err}"));
        return;
    }

    let exe = std::env::current_exe().expect("test exe");
    let mut failed = Vec::new();
    let mut ran = 0u32;
    for case in OFFICIAL {
        if !filter.is_empty()
            && case.name != filter
            && !case.name.contains(&filter)
            && !case.url.contains(&filter)
            && !(filter == "point" && matches!(case.kind, OfficialKind::Point))
            && !(filter == "jigsaw" && matches!(case.kind, OfficialKind::Jigsaw))
            && !(filter == "sense" && matches!(case.kind, OfficialKind::Sense))
        {
            continue;
        }
        ran += 1;
        let mut cmd = std::process::Command::new(&exe);
        cmd.env("YIDUN_CHILD_URL", case.url).args([
            "--ignored",
            "--nocapture",
            "--exact",
            "yidun_official_all_levels",
        ]);
        let status = cmd.status().expect("spawn official child");
        if status.success() {
            println!("YIDUN_PASS {}", case.name);
        } else {
            println!("YIDUN_FAIL {} status={status}", case.name);
            failed.push(format!("{}: {status}", case.name));
        }
    }
    assert!(ran > 0, "YIDUN_ONLY matched no official case: {filter:?}");
    assert!(
        failed.is_empty(),
        "official Yidun levels failed:\n{}",
        failed.join("\n")
    );
}

#[test]
fn yidun_tip_chars() {
    assert_eq!(
        common::point::parse_tip_chars(r#"请依次点击 "鼠" "建" "围""#),
        vec!['鼠', '建', '围']
    );
    assert_eq!(
        common::point::parse_tip_chars("请依次点击红、奖、累"),
        vec!['红', '奖', '累']
    );
    assert!(common::point::parse_tip_chars("拖动滑块填充拼图").is_empty());
}

#[test]
fn yidun_point_sample_scan() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/_yd_point_sample.jpg");
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skip: no sample jpg");
        return;
    };
    let Some(font) = common::point::load_cjk_font() else {
        eprintln!("skip: no CJK font");
        return;
    };
    let img = image::load_from_memory(&bytes).expect("jpeg").to_rgba8();
    let found = common::point::find_chars(&img, &['智', '来', '奏', '安'], &font).expect("locate");
    println!("YIDUN_SAMPLE_FOUND={found:?}");
    assert_eq!(found.len(), 4);
    for i in 0..found.len() {
        for j in i + 1..found.len() {
            let d = (found[i].0 - found[j].0).hypot(found[i].1 - found[j].1);
            assert!(d > 28.0, "glyphs collapsed {found:?}");
        }
    }
}

#[test]
fn yidun_point_match_synthetic() {
    let Some(font) = common::point::load_cjk_font() else {
        eprintln!("skip: no CJK font");
        return;
    };
    let chars = ['永', '和', '九'];
    let mut canvas = RgbaImage::from_pixel(320, 160, image::Rgba([236, 228, 210, 255]));
    let placed = [(36u32, 42u32), (138, 58), (232, 38)];
    for (ch, (x, y)) in chars.iter().zip(placed) {
        let glyph = common::point::paint_char(&font, *ch, 34.0).expect("raster");
        for sy in 0..glyph.height() {
            for sx in 0..glyph.width() {
                let dx = x + sx;
                let dy = y + sy;
                if dx < canvas.width() && dy < canvas.height() {
                    canvas.put_pixel(dx, dy, *glyph.get_pixel(sx, sy));
                }
            }
        }
    }
    let found = common::point::find_chars(&canvas, &chars, &font).expect("locate");
    for (i, ((x, y), (px, py))) in found.iter().zip(placed).enumerate() {
        let expect_x = px as f64 + 17.0;
        let expect_y = py as f64 + 17.0;
        assert!(
            (x - expect_x).abs() < 22.0 && (y - expect_y).abs() < 22.0,
            "char {} at {x:.1},{y:.1} want ~{expect_x:.1},{expect_y:.1}",
            chars[i]
        );
    }
}
