//! Official GeeTest demo probe (`demos.geetest.com` + `gt4.geetest.com` only).
//!
//! Covers one-click / slide / bind / invisible login demos. Does not include
//! 九宫格 / 五子棋 / 消消乐 / 文字点选 / 图标 / 语音 — those need puzzle solvers.
//!
//! ```text
//! cargo test --manifest-path sdk/lightpanda/Cargo.toml --test geetest -- --ignored --nocapture geetest_official_all_levels
//! GEETEST_ONLY=fullpage cargo test --manifest-path sdk/lightpanda/Cargo.toml --test geetest -- --ignored --nocapture geetest_official_all_levels
//! ```

mod common;

use image::RgbaImage;
use wisp::{Browser, Fingerprint};

const URL: &str = "https://demos.geetest.com/fullpage.html";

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
  if (window.__lpGtReady) return 'hooked';
  window.__lpGtReady = true;
  window.__lpAlerts = [];
  window.__lpErrors = [];
  window.__lpImgs = [];
  window.__lpSlideMeta = null;
  window.__lpPtr = null;
  window.addEventListener('pointermove', function (e) {
    if (!e.isTrusted || window.__lpPtr) return;
    window.__lpPtr = {
      trusted: e.isTrusted,
      pointerId: e.pointerId,
      pointerType: e.pointerType,
      isPrimary: e.isPrimary,
      pressure: e.pressure,
      coalesced: typeof e.getCoalescedEvents === 'function' ? e.getCoalescedEvents().length : -1,
      sourceCaps: e.sourceCapabilities ? e.sourceCapabilities.firesTouchEvents : null,
      view: e.view === window,
      pageX: e.pageX,
      screenY: e.screenY
    };
  }, true);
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
    secure: window.isSecureContext,
    readyState: document.readyState,
    hasJq: typeof window.jQuery === 'function',
    hasInit: typeof window.initGeetest === 'function',
    audio: typeof OfflineAudioContext,
    webkitAudio: typeof webkitOfflineAudioContext,
    pluginId: navigator.plugins[0] === navigator.plugins.item(0),
    plugin0: navigator.plugins[0] ? navigator.plugins[0].name : '',
    langsSame: navigator.languages === navigator.languages,
    connection: navigator.connection ? navigator.connection.effectiveType : '',
    battery: typeof navigator.getBattery,
    osc: typeof OscillatorNode,
    analyser: typeof AnalyserNode,
    coalesced: typeof PointerEvent.prototype.getCoalescedEvents,
    sourceCaps: 'sourceCapabilities' in UIEvent.prototype,
    media: !!(navigator.mediaDevices && navigator.mediaDevices.enumerateDevices),
    speech: typeof speechSynthesis !== 'undefined',
    voices: (typeof speechSynthesis !== 'undefined') ? speechSynthesis.getVoices().length : -1,
    locale: (function () { try { return Intl.DateTimeFormat().resolvedOptions().locale || ''; } catch (e) { return ''; } })(),
    runtimeId: window.chrome && window.chrome.runtime ? typeof window.chrome.runtime.id : '',
    runtimeConnect: !!(window.chrome && window.chrome.runtime && window.chrome.runtime.connect),
    userAct: navigator.userActivation ? { a: navigator.userActivation.isActive, h: navigator.userActivation.hasBeenActive } : null,
    sw: !!navigator.serviceWorker,
    clip: !!navigator.clipboard,
    cred: !!navigator.credentials,
    locks: !!navigator.locks,
    kb: !!navigator.keyboard,
    gp: typeof navigator.getGamepads,
    rtc: typeof RTCPeerConnection,
    clientInfo: window.clientInformation === navigator,
    chromeApp: !!(window.chrome && window.chrome.app && typeof window.chrome.app.getDetails === 'function'),
    csi: (function () { try { return chrome.csi().pageT >= 0; } catch (e) { return false; } })(),
    iframeChrome: (function () {
      try {
        var f = document.createElement('iframe');
        f.src = 'about:blank';
        document.body.appendChild(f);
        var ok = !!(f.contentWindow && f.contentWindow.chrome && f.contentWindow.chrome.runtime);
        f.remove();
        return ok;
      } catch (e) { return String(e); }
    })(),
    onMove: 'onmousemove' in window,
    onDown: 'onmousedown' in window,
    onKey: 'onkeydown' in window,
    onTouchWin: 'ontouchstart' in window,
    timeOriginUnix: performance.timeOrigin > 1e12,
    navStart: performance.timing.navigationStart,
    navStartUnix: performance.timing.navigationStart > 1e12,
    timingToJson: (function () {
      try {
        var j = performance.timing.toJSON();
        return !!(j && j.navigationStart > 1e12 && j.fetchStart >= j.navigationStart);
      } catch (e) { return String(e); }
    })(),
    csiUnix: (function () { try { return chrome.csi().startE > 1e12; } catch (e) { return false; } })(),
    hasFocus: document.hasFocus(),
    hidden: document.hidden,
    vis: document.visibilityState,
    notif: (typeof Notification !== 'undefined') ? Notification.permission : '',
    process: typeof process,
    buffer: typeof Buffer,
    dpr: window.devicePixelRatio,
    chromeH: window.outerHeight - window.innerHeight,
    tzNative: Function.prototype.toString.call(Date.prototype.getTimezoneOffset).indexOf('[native code]') >= 0,
    hover: (function () { try { return matchMedia('(hover: hover)').matches; } catch (e) { return false; } })(),
    pointerFine: (function () { try { return matchMedia('(pointer: fine)').matches; } catch (e) { return false; } })(),
    touchCtor: typeof TouchEvent,
    maxTouch: navigator.maxTouchPoints,
    hookClean: (function () {
      try {
        var d = Object.getOwnPropertyDescriptor(HTMLScriptElement.prototype, 'src');
        return !!(d && d.set && Function.prototype.toString.call(d.set).indexOf('[native code]') >= 0);
      } catch (e) { return false; }
    })(),
    tz: tz,
    tzOff: new Date().getTimezoneOffset(),
    ptr: window.__lpPtr || null,
    inner: [window.innerWidth, window.innerHeight],
    outer: [window.outerWidth, window.outerHeight],
    screen: [screen.width, screen.height, screen.availHeight],
    scripts: document.scripts.length,
    fonts: (function () {
      try {
        return {
          arial: document.fonts.check('16px Arial'),
          times: document.fonts.check('16px Times New Roman'),
          fake: document.fonts.check('16px DefinitelyNotAFont'),
          arialW: (function () { var c = document.createElement('canvas').getContext('2d'); c.font = '72px Arial'; return c.measureText('mmmmmmmmmmlli').width; })(),
          timesW: (function () { var c = document.createElement('canvas').getContext('2d'); c.font = '72px Times New Roman'; return c.measureText('mmmmmmmmmmlli').width; })()
        };
      } catch (e) { return String(e); }
    })(),
    audioHash: (function () {
      try {
        var ctx = new OfflineAudioContext(1, 44100, 44100);
        var osc = ctx.createOscillator();
        osc.type = 'triangle';
        osc.frequency.value = 10000;
        var comp = ctx.createDynamicsCompressor();
        osc.connect(comp);
        comp.connect(ctx.destination);
        osc.start(0);
        var st0 = ctx.state;
        ctx.startRendering();
        return { st0: st0, st1: ctx.state };
      } catch (e) { return String(e); }
    })(),
    canvasDraw: (function () {
      try {
        var c = document.createElement('canvas');
        c.width = 220; c.height = 30;
        var x = c.getContext('2d');
        var a = c.toDataURL();
        x.textBaseline = 'top';
        x.font = '14px Arial';
        x.fillText('Cwm fjordbank glyphs vext quiz, \\ud83d\\ude00', 2, 2);
        var b = c.toDataURL();
        var img = document.createElement('img');
        x.drawImage(img, 0, 0);
        var d = c.toDataURL();
        return { sized: c.width === 220 && c.height === 30, drew: a !== b, img: b !== d, aLen: a.length, bLen: b.length, big: b.length > 400 };
      } catch (e) { return String(e); }
    })(),
    ptrCap: typeof Element.prototype.setPointerCapture,
    share: typeof navigator.share,
    mimeKeys: Object.keys({ ...navigator.mimeTypes }).length,
    imgNat: (function () {
      try {
        var i = new Image();
        i.src = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAACklEQVR4nGMAAQAABQABDQottAAAAABJRU5ErkJggg==';
        return { nw: i.naturalWidth, w: i.width };
      } catch (e) { return String(e); }
    })(),
    webgl: (function () {
      try {
        var two = !!document.createElement('canvas').getContext('2d');
        var c = document.createElement('canvas');
        var g = null;
        try { g = c.getContext('webgl'); } catch (e1) { return { err: String(e1), two: two, tag: c.tagName }; }
        if (!g) {
          try { g = document.createElement('canvas').getContext('experimental-webgl'); } catch (e2) { return { err: String(e2), two: two }; }
        }
        if (!g) return { err: 'null', two: two, tag: c.tagName };
        return {
          vendor: g.getParameter(g.VENDOR || 0x1F00),
          renderer: g.getParameter(g.RENDERER || 0x1F01),
          max: g.getParameter(g.MAX_TEXTURE_SIZE || 0x0D33),
          mem: !!(performance.memory && performance.memory.jsHeapSizeLimit)
        };
      } catch (e) { return { err: String(e) }; }
    })()
  };
})()
"#;

const RADAR_READY: &str = r#"
!!document.querySelector('.geetest_radar_click_ready')
  || (!!document.querySelector('.geetest_radar_tip') && !document.querySelector('.geetest_slider'))
  || !!document.querySelector('.geetest_btn_click')
  || !!document.querySelector('.geetest_box .geetest_btn')
"#;

const SLIDER_UP: &str = r#"
!!document.querySelector('.geetest_slider_button')
"#;

const RADAR_XY: &str = r#"
(function () {
  const el =
    document.querySelector('.geetest_radar_tip')
    || document.querySelector('.geetest_radar_btn')
    || document.querySelector('.geetest_btn_click')
    || document.querySelector('.geetest_box .geetest_btn')
    || document.querySelector('.geetest_holder');
  if (!el) return null;
  const r = el.getBoundingClientRect();
  return [r.left + Math.max(r.width, 20) / 2, r.top + Math.max(r.height, 20) / 2];
})()
"#;

const WIDGET_PASSED: &str = r#"
(function () {
  const holder = document.querySelector('.geetest_holder');
  const cls = holder ? String(holder.className) : '';
  if (cls.indexOf('geetest_radar_success') >= 0 || cls.indexOf('geetest_success') >= 0) {
    return true;
  }
  const nodes = document.querySelectorAll('.geetest_success_radar_tip_content, .geetest_radar_tip, .geetest_result_tip');
  for (let i = 0; i < nodes.length; i++) {
    const t = nodes[i].textContent || '';
    if (/验证成功|Success/i.test(t)) return true;
  }
  return false;
})()
"#;

const SNAPSHOT: &str = r#"
(function () {
  const holders = document.querySelectorAll('.geetest_holder, [class*="geetest"]');
  const classes = [];
  for (let i = 0; i < holders.length && classes.length < 24; i++) {
    classes.push(holders[i].className);
  }
  const tip = document.querySelector('.geetest_radar_tip, .geetest_success_radar_tip_content');
  return {
    url: location.href,
    title: document.title,
    ready: !!document.querySelector('.geetest_holder, .geetest_radar_tip'),
    passed: (function () {
      const holder = document.querySelector('.geetest_holder');
      const cls = holder ? String(holder.className) : '';
      if (cls.indexOf('geetest_radar_success') >= 0 || cls.indexOf('geetest_success') >= 0) return true;
      const t = tip ? (tip.textContent || '') : '';
      return /验证成功|Success/i.test(t);
    })(),
    tip: tip ? (tip.textContent || '').trim() : '',
    classes: classes,
    alerts: window.__lpAlerts || [],
    errors: window.__lpErrors || [],
    hasJq: typeof window.jQuery === 'function',
    hasInit: typeof window.initGeetest === 'function',
    text: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 400)
  };
})()
"#;

const FILL: &str = r#"
(function () {
  const user = document.getElementById('username2') || document.querySelector('input[type="text"]');
  const pass = document.getElementById('password2') || document.querySelector('input[type="password"]');
  if (user) user.value = 'lightpanda';
  if (pass) pass.value = 'lightpanda';
  return 'filled';
})()
"#;

const SUBMIT: &str = r#"
(function () {
  const user = document.getElementById('username2') || document.querySelector('input[type="text"]');
  const pass = document.getElementById('password2') || document.querySelector('input[type="password"]');
  const btn = document.getElementById('btn');
  if (user) user.value = 'lightpanda';
  if (pass) pass.value = 'lightpanda';
  if (btn) btn.click();
  else if (window.jQuery) window.jQuery('#btn').click();
  return 'submitted';
})()
"#;

const LOGIN_OK: &str = r#"
(function () {
  const alerts = window.__lpAlerts || [];
  for (let i = 0; i < alerts.length; i++) {
    const t = String(alerts[i]);
    if (/登录成功|Login Success/i.test(t)) return true;
  }
  return false;
})()
"#;

#[derive(Clone, Copy)]
enum OfficialKind {
    /// Radar / one-click sits on the page; submit after pass.
    Float,
    /// `#btn` calls verify()/showCaptcha(); success auto-posts login.
    Bind,
}

struct OfficialCase {
    name: &'static str,
    url: &'static str,
    kind: OfficialKind,
}

/// Official GeeTest demo pages only (`demos.geetest.com` + `gt4.geetest.com`).
/// One-click, slide, bind, invisible. Not 九宫格 / 五子棋 / 消消乐 / 点选 / 语音.
const OFFICIAL: &[OfficialCase] = &[
    OfficialCase {
        name: "gt3-一键通过-float",
        url: "https://demos.geetest.com/fullpage.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt3-一键通过-bind",
        url: "https://demos.geetest.com/fullpage-bind.html",
        kind: OfficialKind::Bind,
    },
    OfficialCase {
        name: "gt3-滑动-float",
        url: "https://demos.geetest.com/slide-float.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt3-滑动-popup",
        url: "https://demos.geetest.com/slide-popup.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt3-滑动-bind",
        url: "https://demos.geetest.com/slide-bind.html",
        kind: OfficialKind::Bind,
    },
    OfficialCase {
        name: "gt3-滑动-英文",
        url: "https://demos.geetest.com/slide-en.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt4-一键通过-float",
        url: "https://gt4.geetest.com/demov4/ai-float-zh.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt4-滑动-float",
        url: "https://gt4.geetest.com/demov4/slide-float-zh.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt4-滑动-popup",
        url: "https://gt4.geetest.com/demov4/slide-popup-zh.html",
        kind: OfficialKind::Float,
    },
    OfficialCase {
        name: "gt4-滑动-bind",
        url: "https://gt4.geetest.com/demov4/slide-bind-zh.html",
        kind: OfficialKind::Bind,
    },
    OfficialCase {
        name: "gt4-无感探针-bind",
        url: "https://gt4.geetest.com/demov4/invisible-bind-zh.html",
        kind: OfficialKind::Bind,
    },
];

fn open_page(url: &str) -> Result<Browser, wisp::Error> {
    unsafe {
        std::env::set_var("TZ", "Asia/Shanghai");
        std::env::set_var("LANG", "zh_CN.UTF-8");
        std::env::set_var("LC_ALL", "zh_CN.UTF-8");
    }
    let mut browser = Browser::new()?;
    browser.set_wait_ms(15_000)?;
    browser.set_fingerprint(Fingerprint::json(PROFILE))?;
    browser.add_inject_script(HOOK)?;
    browser.open(url)?;
    let _ = browser.eval(HOOK)?;
    let _ = browser.mouse_move(48.0, 62.0);
    let _ = browser.pump(16);
    Ok(browser)
}

fn open_demo() -> Result<Browser, wisp::Error> {
    open_page(URL)
}

fn fill_demo_form(browser: &mut Browser) -> Result<(), wisp::Error> {
    let _ = browser.eval(FILL);
    Ok(())
}

fn click_submit_btn(browser: &mut Browser) -> Result<(), wisp::Error> {
    let raw = browser.eval(
        r#"(function(){var el=document.getElementById('btn');if(!el)return null;var r=el.getBoundingClientRect();return [r.left+r.width/2,r.top+r.height/2]})()"#,
    )?;
    let (x, y) = parse_xy(&raw).ok_or_else(|| wisp::Error {
        kind: wisp::ErrorKind::Eval,
        message: format!("#btn xy: {raw}"),
    })?;
    let mut rng = common::Rng::new();
    let steps = common::approach(&mut rng, (420.0, 360.0), (x, y));
    for step in steps {
        browser.mouse_move(step.x, step.y)?;
        browser.pump(step.wait_ms)?;
    }
    browser.mouse_move_on("#btn", x, y)?;
    browser.pump(common::hover_ms(&mut rng))?;
    browser.mouse_down_on("#btn", x, y)?;
    browser.pump(common::down_ms(&mut rng))?;
    browser.mouse_up_on("#btn", x, y)?;
    browser.pump(common::up_ms(&mut rng))?;
    Ok(())
}

fn wander_until_ready(browser: &mut Browser) -> (f64, f64) {
    let mut rng = common::Rng::new();
    let mut hx = 48.0;
    let mut hy = 62.0;
    for (tx, ty) in common::wander_targets(&mut rng, 7) {
        if browser.wait_script(RADAR_READY, 40).is_ok() {
            break;
        }
        let steps = common::approach(&mut rng, (hx, hy), (tx, ty));
        for step in steps {
            let _ = browser.mouse_move(step.x, step.y);
            let _ = browser.pump(step.wait_ms);
            hx = step.x;
            hy = step.y;
        }
        let _ = browser.pump(rng.u(30, 90));
    }
    (hx, hy)
}

fn complete_widget(browser: &mut Browser, hx: f64, hy: f64) -> Result<(), wisp::Error> {
    if widget_passed(browser) {
        return Ok(());
    }
    if browser.wait_script(SLIDER_UP, 400).is_ok() {
        return solve_slider(browser);
    }
    if browser.wait_script(RADAR_READY, 8_000).is_ok() {
        human_click_radar(browser, hx, hy)?;
        if browser.wait_script(WIDGET_PASSED, 3_500).is_ok() || widget_passed(browser) {
            return Ok(());
        }
        if browser.wait_script(SLIDER_UP, 4_000).is_ok() {
            return solve_slider(browser);
        }
    }
    if browser.wait_script(SLIDER_UP, 6_000).is_ok() {
        return solve_slider(browser);
    }
    if widget_passed(browser) {
        return Ok(());
    }
    Err(wisp::Error {
        kind: wisp::ErrorKind::Timeout,
        message: format!("widget not passed\n{}", snapshot(browser)),
    })
}

fn run_official(case: &OfficialCase) -> Result<(), wisp::Error> {
    println!("GEETEST_CASE={}", case.name);
    let mut browser = open_page(case.url)?;
    println!(
        "GEETEST_ENV={}",
        browser
            .eval(ENV)
            .unwrap_or_else(|err| format!("env failed: {err}"))
    );
    let (hx, hy) = wander_until_ready(&mut browser);
    match case.kind {
        OfficialKind::Float => {
            browser
                .wait_script(RADAR_READY, 25_000)
                .or_else(|_| browser.wait_script(SLIDER_UP, 2_000))?;
            complete_widget(&mut browser, hx, hy)?;
            fill_demo_form(&mut browser)?;
            click_submit_btn(&mut browser)?;
        }
        OfficialKind::Bind => {
            browser
                .wait_script(
                    r#"typeof window.initGeetest==='function'||typeof window.initGeetest4==='function'||!!document.getElementById('btn')"#,
                    25_000,
                )?;
            fill_demo_form(&mut browser)?;
            click_submit_btn(&mut browser)?;
            if browser.wait_script(LOGIN_OK, 4_000).is_ok() {
                println!("GEETEST_LOGIN=pass case={}", case.name);
                return Ok(());
            }
            complete_widget(&mut browser, hx + 10.0, hy + 8.0)?;
        }
    }
    let login = browser.wait_script(LOGIN_OK, 18_000).is_ok();
    let snap = snapshot(&mut browser);
    println!(
        "GEETEST_LOGIN={} case={}",
        if login { "pass" } else { "fail" },
        case.name
    );
    println!("{snap}");
    if login {
        Ok(())
    } else {
        Err(wisp::Error {
            kind: wisp::ErrorKind::Timeout,
            message: format!("{} login failed\n{snap}", case.name),
        })
    }
}

#[test]
#[ignore = "hits live official Geetest demos; run with --ignored --nocapture"]
fn geetest_official_env() {
    let mut browser = open_page(URL).expect("start lightpanda");
    println!(
        "GEETEST_ENV={}",
        browser
            .eval(ENV)
            .unwrap_or_else(|err| format!("env failed: {err}"))
    );
}

#[test]
#[ignore = "hits live official Geetest demos; run with --ignored --nocapture"]
fn geetest_official_all_levels() {
    let filter = std::env::var("GEETEST_ONLY").unwrap_or_default();
    if let Ok(url) = std::env::var("GEETEST_CHILD_URL") {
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
        {
            continue;
        }
        ran += 1;
        let mut cmd = std::process::Command::new(&exe);
        cmd.env("GEETEST_CHILD_URL", case.url).args([
            "--ignored",
            "--nocapture",
            "--exact",
            "geetest_official_all_levels",
        ]);
        let status = cmd.status().expect("spawn official child");
        if status.success() {
            println!("GEETEST_PASS {}", case.name);
        } else {
            println!("GEETEST_FAIL {} status={status}", case.name);
            failed.push(format!("{}: {status}", case.name));
        }
    }
    assert!(ran > 0, "GEETEST_ONLY matched no official case: {filter:?}");
    assert!(
        failed.is_empty(),
        "official Geetest levels failed:\n{}",
        failed.join("\n")
    );
}

#[test]
#[ignore = "hits live Geetest; run with --ignored --nocapture"]
fn geetest_fullpage_one_click() {
    let mut browser = open_demo().expect("start lightpanda");
    println!(
        "GEETEST_ENV={}",
        browser
            .eval(ENV)
            .unwrap_or_else(|err| format!("env failed: {err}"))
    );

    let mut hx = 42.0;
    let mut hy = 58.0;
    for i in 1..=90 {
        if browser.wait_script(RADAR_READY, 30).is_ok() {
            break;
        }
        hx += 6.0 + ((i as f64) * 0.61).sin() * 2.2;
        hy += 3.0 + ((i as f64) * 0.47).cos() * 1.6;
        let _ = browser.mouse_move(hx, hy);
        let _ = browser.pump(16);
    }
    browser
        .wait_script(RADAR_READY, 25_000)
        .unwrap_or_else(|err| panic!("radar never loaded: {err}\n{}", snapshot(&mut browser)));

    human_click_radar(&mut browser, hx, hy)
        .unwrap_or_else(|err| panic!("native click: {err}\n{}", snapshot(&mut browser)));
    if browser.wait_script(WIDGET_PASSED, 3_500).is_err() {
        solve_slider(&mut browser)
            .unwrap_or_else(|err| panic!("slider: {err}\n{}", snapshot(&mut browser)));
        browser
            .wait_script(WIDGET_PASSED, 20_000)
            .unwrap_or_else(|err| panic!("widget did not pass: {err}\n{}", snapshot(&mut browser)));
    }

    let _ = browser.eval(SUBMIT);
    let login = browser.wait_script(LOGIN_OK, 15_000).is_ok();
    let snap = snapshot(&mut browser);
    println!("GEETEST_WIDGET=pass");
    println!("GEETEST_LOGIN={}", if login { "pass" } else { "fail" });
    println!("{snap}");
    assert!(login, "widget passed but server login did not\n{snap}");
}

fn snapshot(browser: &mut Browser) -> String {
    browser
        .eval(SNAPSHOT)
        .unwrap_or_else(|err| format!("snapshot failed: {err}"))
}

fn parse_xy(raw: &str) -> Option<(f64, f64)> {
    let s = raw.trim().trim_start_matches('[').trim_end_matches(']');
    let mut parts = s.split(',');
    let x = parts.next()?.trim().parse().ok()?;
    let y = parts.next()?.trim().parse().ok()?;
    Some((x, y))
}

fn human_click_radar(browser: &mut Browser, x: f64, y: f64) -> Result<(), wisp::Error> {
    let _ = browser.pump(420);
    let (tx, ty) = parse_xy(&browser.eval(RADAR_XY)?).expect("radar xy");
    let mut rng = common::Rng::new();
    let steps = common::approach(&mut rng, (x, y), (tx, ty));
    for step in steps {
        browser.mouse_move(step.x, step.y)?;
        browser.pump(step.wait_ms)?;
    }
    let sel = ".geetest_radar_tip";
    browser.mouse_move_on(sel, tx, ty)?;
    browser.pump(common::hover_ms(&mut rng))?;
    let jx = tx + rng.range(-0.7, 0.7);
    let jy = ty + rng.range(-0.5, 0.5);
    browser.mouse_move_on(sel, jx, jy)?;
    browser.pump(rng.u(12, 28))?;
    browser.mouse_down_on(sel, jx, jy)?;
    browser.pump(common::down_ms(&mut rng))?;
    browser.mouse_up_on(sel, jx, jy)?;
    browser.pump(common::up_ms(&mut rng))?;
    Ok(())
}

const SLIDE_META: &str = r#"
(function () {
  var m = window.__lpSlideMeta || {};
  if (!m.bg || !m.fullbg) {
    for (var k in window) {
      try {
        var v = window[k];
        if (v && typeof v === 'object' && v.bg && v.fullbg) { m = v; break; }
      } catch (e) {}
    }
  }
  if (!m.bg) {
    var html = document.documentElement.innerHTML;
    var pics = html.match(/pictures\/gt\/[^"'\\\s)]+/g) || [];
    if (pics.length >= 2) {
      m = { bg: pics[0], fullbg: pics[1], ypos: m.ypos || 40 };
    }
  }
  return {
    bg: m.bg || '',
    fullbg: m.fullbg || '',
    ypos: m.ypos || 0,
    xpos: m.xpos || 0,
    width: m.width || 0,
    height: m.height || 0,
    slice: m.slice || '',
    server: (m.static_servers && m.static_servers[0]) || m.server || 'static.geetest.com',
    keys: m && typeof m === 'object' ? Object.keys(m) : [],
    imgs: window.__lpImgs || []
  };
})()
"#;

const BUTTON_XY: &str = r#"
(function () {
  var el = document.querySelector('.geetest_slider_button');
  if (!el) return null;
  var r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()
"#;

const SLIDER_BOXES: &str = r#"
(function () {
  function box(el, sel) {
    if (!el) return {sel: sel};
    var r = el.getBoundingClientRect();
    return {sel: sel || el.className, x: r.x, y: r.y, w: r.width, h: r.height, ow: el.offsetWidth, cw: el.clientWidth, ol: el.offsetLeft, tag: el.tagName};
  }
    var canvases = [];
  var cs = document.querySelectorAll('canvas');
  for (var i = 0; i < cs.length && i < 6; i++) {
    var b = box(cs[i], cs[i].className || ('canvas'+i));
    b.bw = cs[i].width;
    b.bh = cs[i].height;
    canvases.push(b);
  }
  return {
    button: box(document.querySelector('.geetest_slider_button'), '.geetest_slider_button'),
    slider: box(document.querySelector('.geetest_slider'), '.geetest_slider'),
    window: box(document.querySelector('.geetest_window'), '.geetest_window'),
    tip: ((document.body && document.body.innerText) || '').replace(/\s+/g, ' ').slice(0, 160),
    canvases: canvases
  };
})()
"#;

const SLIDER_AFTER: &str = r#"
(function () {
  var b = document.querySelector('.geetest_slider_button');
  var canvases = [];
  var cs = document.querySelectorAll('canvas');
  for (var i = 0; i < cs.length && i < 6; i++) {
    var r = cs[i].getBoundingClientRect();
    canvases.push({
      cls: cs[i].className,
      left: cs[i].style.left,
      top: cs[i].style.top,
      transform: cs[i].style.transform,
      w: cs[i].width,
      h: cs[i].height,
      cw: cs[i].clientWidth,
      x: r.x
    });
  }
  return {
    btnLeft: b ? b.style.left : '',
    btnTrans: b ? b.style.transform : '',
    btnX: b ? b.getBoundingClientRect().x : -1,
    btnOl: b ? b.offsetLeft : -1,
    canvases: canvases,
    div: (function () {
      var d = document.querySelector('.geetest_div_slice');
      if (!d) return null;
      var r = d.getBoundingClientRect();
      return {cls: d.className, left: d.style.left, trans: d.style.transform, x: r.x, y: r.y, w: r.width, h: r.height};
    })(),
    moved: (function () {
      var out = [];
      var els = document.querySelectorAll('[class*=geetest]');
      for (var i = 0; i < els.length; i++) {
        var t = els[i].style.transform || '';
        var l = els[i].style.left || '';
        if ((t && t !== 'none' && t !== 'translate(0px, 0px)') || l) {
          out.push({c: els[i].className, t: t, l: l});
        }
      }
      return out;
    })(),
    chain: (function () {
      var b = document.querySelector('.geetest_slider_button');
      var p = b;
      var c = [];
      while (p && c.length < 12) {
        c.push(p.className || p.nodeName);
        p = p.parentElement;
      }
      return c;
    })(),
    got: window.__lpBtnEv || []
  };
})()
"#;

const ARM_SLIDER: &str = r#"
(function () {
  var b = document.querySelector('.geetest_slider_button');
  if (!b) return 'no-btn';
  if (b.__lpTap) return 'armed';
  b.__lpTap = true;
  window.__lpBtnEv = [];
  ['pointerdown','pointermove','pointerup','mousedown','mousemove','mouseup','touchstart','touchmove','touchend'].forEach(function (t) {
    b.addEventListener(t, function (e) {
      if (window.__lpBtnEv.length >= 16) return;
      var x = e.clientX;
      if ((x === undefined || x === 0) && e.changedTouches && e.changedTouches[0]) x = e.changedTouches[0].clientX;
      window.__lpBtnEv.push({ t: t, x: x, btn: e.buttons, trusted: e.isTrusted, pt: e.pointerType || '' });
    }, true);
  });
  return 'armed';
})()
"#;

const REFRESH_XY: &str = r#"
(function () {
  var el = document.querySelector('.geetest_refresh')
    || document.querySelector('.geetest_refresh_1')
    || document.querySelector('[class*="geetest_refresh"]');
  if (!el) return null;
  var r = el.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
})()
"#;

fn widget_passed(browser: &mut Browser) -> bool {
    matches!(browser.eval(WIDGET_PASSED), Ok(s) if s.contains("true"))
}

fn display_scale(browser: &mut Browser) -> f64 {
    let raw = browser
        .eval(
            r#"(function(){
  var c=document.querySelector('.geetest_canvas_bg')
    ||document.querySelector('.geetest_canvas_img')
    ||document.querySelector('canvas.geetest_canvas');
  if(c){
    var css=c.getBoundingClientRect().width;
    if(css>80) return css;
  }
  var s=document.querySelector('.geetest_slider');
  if(s){
    var w=s.getBoundingClientRect().width;
    if(w>80) return w;
  }
  return 260;
})()"#,
        )
        .unwrap_or_else(|_| "260".into());
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|w| *w > 80.0)
        .map(|w| w / 260.0)
        .unwrap_or(1.0)
}

fn solve_slider(browser: &mut Browser) -> Result<(), wisp::Error> {
    const ADJ: [f64; 5] = [0.0, -4.0, 4.0, 8.0, -8.0];
    for (attempt, adj) in ADJ.iter().enumerate() {
        if !wait_slider(browser) {
            recover_radar(browser, 40.0 + attempt as f64 * 8.0, 50.0)?;
            if !wait_slider(browser) {
                continue;
            }
        }
        browser.pump(400)?;
        let boxes = browser.eval(SLIDER_BOXES).unwrap_or_default();
        println!("GEETEST_BOXES={boxes}");
        let meta = browser.eval(SLIDE_META)?;
        println!("GEETEST_SLIDE_META={meta}");
        let (bg, full, ypos) = parse_slide_meta(&meta).ok_or_else(|| wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: format!("slide meta: {meta}"),
        })?;
        let raw = find_gap(&full, &bg, ypos).ok_or_else(|| wisp::Error {
            kind: wisp::ErrorKind::Eval,
            message: "gap not found".into(),
        })?;
        let scale = display_scale(browser);
        let gap = ((raw + adj) * scale).clamp(40.0, 220.0);
        println!("GEETEST_GAP_TRY attempt={attempt} raw={raw} adj={adj} scale={scale} gap={gap}");
        drag_slider(browser, gap)?;
        if browser.wait_script(WIDGET_PASSED, 2_800).is_ok() || widget_passed(browser) {
            return Ok(());
        }
        println!("GEETEST_SLIDE_RETRY {}", snapshot(browser));
        let snap = snapshot(browser);
        if snap.contains("113") || snap.contains("网络不给力") || snap.contains("forbidden") {
            return Err(wisp::Error {
                kind: wisp::ErrorKind::Eval,
                message: format!("slide forbidden: {snap}"),
            });
        }
        let prev = json_str(&meta, "bg").unwrap_or_default();
        let _ = refresh_slider(browser);
        for _ in 0..20 {
            browser.pump(120)?;
            let next = browser.eval(SLIDE_META).unwrap_or_default();
            let bg = json_str(&next, "bg").unwrap_or_default();
            if !bg.is_empty() && bg != prev {
                break;
            }
        }
    }
    Err(wisp::Error {
        kind: wisp::ErrorKind::Timeout,
        message: "slider not accepted".into(),
    })
}

fn wait_slider(browser: &mut Browser) -> bool {
    browser.wait_script(SLIDER_UP, 8_000).is_ok()
}

fn recover_radar(browser: &mut Browser, x: f64, y: f64) -> Result<(), wisp::Error> {
    println!("GEETEST_RECOVER_RADAR");
    let _ = human_click_radar(browser, x, y);
    if browser.wait_script(WIDGET_PASSED, 2_000).is_ok() {
        return Ok(());
    }
    if browser.wait_script(SLIDER_UP, 4_000).is_ok() {
        return Ok(());
    }
    let _ = human_click_radar(browser, x + 12.0, y + 8.0);
    let _ = browser.wait_script(SLIDER_UP, 6_000);
    Ok(())
}

fn drag_slider(browser: &mut Browser, gap: f64) -> Result<(), wisp::Error> {
    let (sx, sy) = parse_xy(&browser.eval(BUTTON_XY)?).ok_or_else(|| wisp::Error {
        kind: wisp::ErrorKind::Eval,
        message: "slider button missing".into(),
    })?;
    let sel = ".geetest_slider_button";
    let _ = browser.eval(ARM_SLIDER);
    let mut rng = common::Rng::new();
    let approach = common::approach(&mut rng, (sx - 18.0, sy + 6.0), (sx, sy));
    for step in approach {
        browser.mouse_move(step.x, step.y)?;
        browser.pump(step.wait_ms)?;
    }
    browser.mouse_move_on(sel, sx, sy)?;
    browser.pump(common::hover_ms(&mut rng))?;
    browser.mouse_down_on(sel, sx, sy)?;
    browser.pump(common::down_ms(&mut rng))?;
    let path = common::drag_x(&mut rng, sx, sy, gap);
    for (i, step) in path.iter().enumerate() {
        browser.mouse_move_on(sel, step.x, step.y)?;
        browser.pump(step.wait_ms)?;
        if i == path.len() / 2 {
            println!(
                "GEETEST_MID_DRAG={}",
                browser.eval(SLIDER_AFTER).unwrap_or_default()
            );
        }
    }
    browser.mouse_move_on(sel, sx + gap, sy)?;
    browser.pump(rng.u(70, 130))?;
    browser.mouse_up_on(sel, sx + gap, sy)?;
    browser.pump(400)?;
    let after = browser.eval(SLIDER_AFTER).unwrap_or_default();
    println!("GEETEST_AFTER_DRAG={after}");
    Ok(())
}

fn refresh_slider(browser: &mut Browser) -> Result<(), wisp::Error> {
    let raw = browser.eval(REFRESH_XY).unwrap_or_default();
    if let Some((x, y)) = parse_xy(&raw) {
        let sel = ".geetest_refresh";
        browser.mouse_move_on(sel, x, y)?;
        browser.pump(40)?;
        browser.mouse_down_on(sel, x, y)?;
        browser.pump(40)?;
        browser.mouse_up_on(sel, x, y)?;
        return Ok(());
    }
    Ok(())
}

fn parse_slide_meta(raw: &str) -> Option<(Vec<u8>, Vec<u8>, u32)> {
    let bg = json_str(raw, "bg").unwrap_or_default();
    let full = json_str(raw, "fullbg").unwrap_or_default();
    let (bg, full) = if bg.is_empty() || full.is_empty() {
        pic_urls_from_raw(raw)?
    } else {
        (bg, full)
    };
    let ypos = json_num(raw, "ypos").unwrap_or(40.0) as u32;
    let server = json_str(raw, "server").unwrap_or_else(|| "static.geetest.com".into());
    let bg_url = abs_pic(&server, &bg);
    let full_url = abs_pic(&server, &full);
    let bg_bytes =
        curl_bytes(&bg_url).or_else(|| curl_bytes(&abs_pic("static.geevisit.com", &bg)))?;
    let full_bytes =
        curl_bytes(&full_url).or_else(|| curl_bytes(&abs_pic("static.geevisit.com", &full)))?;
    println!(
        "GEETEST_IMGS bg={} full={}",
        bg_bytes.len(),
        full_bytes.len()
    );
    Some((bg_bytes, full_bytes, ypos))
}

fn pic_urls_from_raw(raw: &str) -> Option<(String, String)> {
    let mut urls = Vec::new();
    let mut rest = raw;
    while let Some(idx) = rest.find("pictures/gt") {
        let head = &rest[..idx];
        let start = head.rfind("http").unwrap_or(idx);
        let slice = &rest[start..];
        let end = slice
            .find(|c: char| c == '"' || c == '\'' || c == ')' || c.is_whitespace())
            .unwrap_or(slice.len());
        let url = slice[..end].trim_end_matches('\\').to_string();
        if url.contains("pictures/gt") && !urls.contains(&url) {
            urls.push(url);
        }
        rest = &rest[idx + 12..];
    }
    if urls.len() >= 2 {
        return Some((urls[0].clone(), urls[1].clone()));
    }
    None
}

fn abs_pic(server: &str, path: &str) -> String {
    if path.starts_with("http") {
        return path.to_string();
    }
    format!("https://{server}/{}", path.trim_start_matches('/'))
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
        println!("GEETEST_CURL_FAIL {url} len={}", out.stdout.len());
        return None;
    }
    Some(out.stdout)
}

// Geetest 3 scramble: 26×2 tiles, 12px stride (10 visible + 2 gap) → 260×160.
const GT_UT: [u32; 52] = [
    39, 38, 48, 49, 41, 40, 46, 47, 35, 34, 50, 51, 33, 32, 28, 29, 27, 26, 36, 37, 31, 30, 44, 45,
    43, 42, 12, 13, 23, 22, 14, 15, 21, 20, 8, 9, 25, 24, 6, 7, 3, 2, 0, 1, 11, 10, 4, 5, 19, 18,
    16, 17,
];

fn restore_geetest(src: &RgbaImage) -> RgbaImage {
    if src.width() < 312 || src.height() < 160 {
        return src.clone();
    }
    let mut out = RgbaImage::new(260, 160);
    for i in 0..52u32 {
        let u = GT_UT[i as usize];
        let sx = u % 26 * 12 + 1;
        let sy = if u > 25 { 80 } else { 0 };
        let dx = i % 26 * 10;
        let dy = if i > 25 { 80 } else { 0 };
        for y in 0..80 {
            for x in 0..10 {
                if sx + x < src.width() && sy + y < src.height() {
                    out.put_pixel(dx + x, dy + y, *src.get_pixel(sx + x, sy + y));
                }
            }
        }
    }
    out
}

fn column_score(full: &RgbaImage, bg: &RgbaImage, x: u32, y0: u32, y1: u32) -> u64 {
    let mut score = 0u64;
    for y in y0..y1 {
        let a = full.get_pixel(x, y).0;
        let b = bg.get_pixel(x, y).0;
        let d =
            a[0].abs_diff(b[0]) as u64 + a[1].abs_diff(b[1]) as u64 + a[2].abs_diff(b[2]) as u64;
        if d > 40 {
            score += d;
        }
    }
    score
}

fn find_gap(full: &[u8], bg: &[u8], ypos: u32) -> Option<f64> {
    let full = match image::load_from_memory(full) {
        Ok(img) => restore_geetest(&img.to_rgba8()),
        Err(err) => {
            println!("GEETEST_IMG_FULL {err}");
            return None;
        }
    };
    let bg = match image::load_from_memory(bg) {
        Ok(img) => restore_geetest(&img.to_rgba8()),
        Err(err) => {
            println!("GEETEST_IMG_BG {err}");
            return None;
        }
    };
    let w = full.width().min(bg.width());
    let h = full.height().min(bg.height());
    if w < 20 || h < 20 {
        println!("GEETEST_IMG_SMALL {w}x{h}");
        return None;
    }
    let y0 = ypos.min(h.saturating_sub(10));
    let y1 = (ypos.saturating_add(80)).min(h);
    let skip = 40u32;
    let mut best_x = 0u32;
    let mut best = 0u64;
    for x in skip..w {
        let score = column_score(&full, &bg, x, y0, y1);
        if score > best {
            best = score;
            best_x = x;
        }
    }
    let mut scores = vec![0u64; w as usize];
    for x in 0..w {
        scores[x as usize] = column_score(&full, &bg, x, y0, y1);
    }
    let win = 48u32.min(w.saturating_sub(1)).max(24);
    let mut best_sum = 0u64;
    let mut best_start = skip;
    for x in skip..=w.saturating_sub(win) {
        let sum: u64 = (0..win).map(|i| scores[(x + i) as usize]).sum();
        if sum > best_sum {
            best_sum = sum;
            best_start = x;
        }
    }
    let mean = best_sum / win as u64;
    let thresh = mean / 3;
    let mut left = best_start;
    while left + 8 < w && scores[left as usize] < thresh {
        left += 1;
    }
    println!(
        "GEETEST_GAP_SCORE peak={best_x} left={left} score={best} win={best_start}+{win} sum={best_sum} size={w}x{h} ypos={ypos}"
    );
    if best < 800 || best_sum < 8_000 {
        return None;
    }
    Some(left as f64)
}
