// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Engine-level browser fingerprint profiles. Zig Web APIs and HTTP headers
// read the active profile through the C ABI below; values are not injected
// as page JavaScript.

use std::sync::Mutex;

use serde::Deserialize;
use serde_json::Value;

pub const MAX_LANGS: usize = 8;
pub const MAX_BRANDS: usize = 8;
pub const UNSET_U32: u32 = u32::MAX;
pub const UNSET_I32: i32 = i32::MIN;
pub const UNSET_F64: f64 = f64::NAN;
pub const UNSET_U8: u8 = 255;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LpStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl LpStr {
    const EMPTY: Self = Self {
        ptr: std::ptr::null(),
        len: 0,
    };

    fn from_opt(s: &Option<String>) -> Self {
        match s {
            Some(v) => Self {
                ptr: v.as_ptr(),
                len: v.len(),
            },
            None => Self::EMPTY,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LpBrand {
    pub brand: LpStr,
    pub version: LpStr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct LpFingerprint {
    pub user_agent: LpStr,
    pub platform: LpStr,
    pub ua_platform: LpStr,
    pub language: LpStr,
    pub vendor: LpStr,
    pub product: LpStr,
    pub app_version: LpStr,
    pub app_name: LpStr,
    pub app_code_name: LpStr,
    pub do_not_track: LpStr,
    pub timezone: LpStr,
    pub locale: LpStr,
    pub accept_language: LpStr,
    pub sec_ch_ua: LpStr,
    pub sec_ch_ua_full: LpStr,
    pub webgl_vendor: LpStr,
    pub webgl_renderer: LpStr,
    pub webgl_version: LpStr,
    pub architecture: LpStr,
    pub bitness: LpStr,
    pub model: LpStr,
    pub platform_version: LpStr,
    pub ua_full_version: LpStr,
    pub form_factor: LpStr,
    pub orientation_type: LpStr,
    pub canvas_data_url: LpStr,
    pub canvas_png: LpStr,
    pub vendor_sub: LpStr,
    pub product_sub: LpStr,

    pub languages: [LpStr; MAX_LANGS],
    pub languages_len: u32,
    pub brands: [LpBrand; MAX_BRANDS],
    pub brands_len: u32,

    pub hardware_concurrency: u32,
    pub max_touch_points: u32,
    pub screen_width: u32,
    pub screen_height: u32,
    pub avail_width: u32,
    pub avail_height: u32,
    pub color_depth: u32,
    pub pixel_depth: u32,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub screen_x: u32,
    pub screen_y: u32,
    pub outer_width: u32,
    pub outer_height: u32,
    pub canvas_noise: u32,
    pub orientation_angle: i32,
    pub device_memory: f64,
    pub device_scale_factor: f64,
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
    pub canvas_seed: u64,

    pub webdriver: u8,
    pub cookie_enabled: u8,
    pub on_line: u8,
    pub global_privacy_control: u8,
    pub mobile: u8,
    pub wow64: u8,
    pub has_geolocation: u8,
    pub pdf_viewer_enabled: u8,
    pub connection_rtt: u32,
    pub connection_downlink: f64,
}

#[derive(Default, Clone)]
struct Brand {
    brand: String,
    version: String,
}

#[derive(Default, Clone)]
struct Profile {
    user_agent: Option<String>,
    platform: Option<String>,
    ua_platform: Option<String>,
    language: Option<String>,
    languages: Vec<String>,
    vendor: Option<String>,
    product: Option<String>,
    app_version: Option<String>,
    app_name: Option<String>,
    app_code_name: Option<String>,
    do_not_track: Option<String>,
    timezone: Option<String>,
    locale: Option<String>,
    accept_language: Option<String>,
    sec_ch_ua: Option<String>,
    sec_ch_ua_full: Option<String>,
    webgl_vendor: Option<String>,
    webgl_renderer: Option<String>,
    webgl_version: Option<String>,
    architecture: Option<String>,
    bitness: Option<String>,
    model: Option<String>,
    platform_version: Option<String>,
    ua_full_version: Option<String>,
    form_factor: Option<String>,
    orientation_type: Option<String>,
    canvas_data_url: Option<String>,
    canvas_png: Option<Vec<u8>>,
    vendor_sub: Option<String>,
    product_sub: Option<String>,

    brands: Vec<Brand>,

    hardware_concurrency: Option<u32>,
    max_touch_points: Option<u32>,
    screen_width: Option<u32>,
    screen_height: Option<u32>,
    avail_width: Option<u32>,
    avail_height: Option<u32>,
    color_depth: Option<u32>,
    pixel_depth: Option<u32>,
    viewport_width: Option<u32>,
    viewport_height: Option<u32>,
    screen_x: Option<u32>,
    screen_y: Option<u32>,
    outer_width: Option<u32>,
    outer_height: Option<u32>,
    canvas_noise: Option<u32>,
    orientation_angle: Option<i32>,
    device_memory: Option<f64>,
    device_scale_factor: Option<f64>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    accuracy: Option<f64>,
    canvas_seed: Option<u64>,

    webdriver: Option<bool>,
    cookie_enabled: Option<bool>,
    on_line: Option<bool>,
    global_privacy_control: Option<bool>,
    mobile: Option<bool>,
    wow64: Option<bool>,
    pdf_viewer_enabled: Option<bool>,
    connection_rtt: Option<u32>,
    connection_downlink: Option<f64>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    preset: Option<String>,
    user_agent: Option<String>,
    platform: Option<String>,
    ua_platform: Option<String>,
    language: Option<String>,
    languages: Option<Vec<String>>,
    vendor: Option<String>,
    product: Option<String>,
    app_version: Option<String>,
    app_name: Option<String>,
    app_code_name: Option<String>,
    do_not_track: Option<Value>,
    timezone: Option<String>,
    locale: Option<String>,
    accept_language: Option<String>,
    vendor_sub: Option<String>,
    product_sub: Option<String>,
    pdf_viewer_enabled: Option<bool>,
    screen_x: Option<u32>,
    screen_y: Option<u32>,
    outer_width: Option<u32>,
    outer_height: Option<u32>,
    hardware_concurrency: Option<u32>,
    device_memory: Option<f64>,
    max_touch_points: Option<u32>,
    connection_rtt: Option<u32>,
    connection_downlink: Option<f64>,
    webdriver: Option<bool>,
    cookie_enabled: Option<bool>,
    on_line: Option<bool>,
    global_privacy_control: Option<bool>,
    mobile: Option<bool>,
    wow64: Option<bool>,
    screen_width: Option<u32>,
    screen_height: Option<u32>,
    avail_width: Option<u32>,
    avail_height: Option<u32>,
    color_depth: Option<u32>,
    pixel_depth: Option<u32>,
    orientation_angle: Option<i32>,
    orientation_type: Option<String>,
    viewport_width: Option<u32>,
    viewport_height: Option<u32>,
    device_scale_factor: Option<f64>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    accuracy: Option<f64>,
    webgl_vendor: Option<String>,
    webgl_renderer: Option<String>,
    webgl_version: Option<String>,
    canvas_seed: Option<u64>,
    canvas_noise: Option<u32>,
    seed: Option<u64>,
    brands: Option<Vec<BrandIn>>,
    architecture: Option<String>,
    bitness: Option<String>,
    model: Option<String>,
    platform_version: Option<String>,
    ua_full_version: Option<String>,
    form_factor: Option<String>,
    screen: Option<ScreenIn>,
    viewport: Option<ViewportIn>,
    geolocation: Option<GeoIn>,
    webgl: Option<WebglIn>,
    canvas: Option<CanvasIn>,
    user_agent_data: Option<UaDataIn>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BrandIn {
    brand: String,
    version: String,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScreenIn {
    width: Option<u32>,
    height: Option<u32>,
    avail_width: Option<u32>,
    avail_height: Option<u32>,
    color_depth: Option<u32>,
    pixel_depth: Option<u32>,
    orientation_angle: Option<i32>,
    orientation_type: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ViewportIn {
    width: Option<u32>,
    height: Option<u32>,
    device_scale_factor: Option<f64>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeoIn {
    latitude: Option<f64>,
    longitude: Option<f64>,
    accuracy: Option<f64>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WebglIn {
    vendor: Option<String>,
    renderer: Option<String>,
    version: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CanvasIn {
    seed: Option<u64>,
    noise: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UaDataIn {
    brands: Option<Vec<BrandIn>>,
    architecture: Option<String>,
    bitness: Option<String>,
    model: Option<String>,
    platform_version: Option<String>,
    ua_full_version: Option<String>,
    form_factor: Option<String>,
    mobile: Option<bool>,
    wow64: Option<bool>,
    platform: Option<String>,
}

struct State {
    profile: Option<Profile>,
}

static STATE: Mutex<State> = Mutex::new(State { profile: None });

fn opt_overwrite<T>(dst: &mut Option<T>, src: Option<T>) {
    if src.is_some() {
        *dst = src;
    }
}

fn parse_dnt(v: Option<Value>) -> Option<String> {
    match v {
        None => None,
        Some(Value::Null) => Some(String::new()),
        Some(Value::String(s)) => Some(s),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(true)) => Some("1".into()),
        Some(Value::Bool(false)) => Some("0".into()),
        Some(_) => None,
    }
}

fn preset(name: &str) -> Result<Profile, i32> {
    let key = name.trim().to_ascii_lowercase();
    let p = match key.as_str() {
        "chrome-win" => chrome("Win32", "Windows", "x86", "19.0.0",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36"),
        "chrome-mac" => chrome("MacIntel", "macOS", "arm", "15.0.0",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36"),
        "chrome-linux" => chrome("Linux x86_64", "Linux", "x86", "6.8.0",
            "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36"),
        "firefox-win" => firefox("Win32", "Windows",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:140.0) Gecko/20100101 Firefox/140.0"),
        "firefox-mac" => firefox("MacIntel", "macOS",
            "Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:140.0) Gecko/20100101 Firefox/140.0"),
        "safari-mac" => safari(),
        _ => return Err(-2),
    };
    Ok(p)
}

const CHROME_MAJOR: usize = 153;
const CHROME_FULL: &str = "153.0.8010.54";

/// GREASE brand and order follow Chromium `GenerateBrandVersionList` for this major.
fn chrome_brands() -> Vec<Brand> {
    const CHARS: [&str; 11] = [" ", "(", ":", "-", ".", "/", ")", ";", "=", "?", "_"];
    const VERSIONS: [&str; 3] = ["8", "99", "24"];
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let seed = CHROME_MAJOR;
    let grease = format!(
        "Not{}A{}Brand",
        CHARS[seed % CHARS.len()],
        CHARS[(seed + 1) % CHARS.len()]
    );
    let list = [
        Brand {
            brand: grease,
            version: format!("{}.0.0.0", VERSIONS[seed % VERSIONS.len()]),
        },
        Brand {
            brand: "Chromium".into(),
            version: CHROME_FULL.into(),
        },
        Brand {
            brand: "Google Chrome".into(),
            version: CHROME_FULL.into(),
        },
    ];
    let order = ORDERS[seed % ORDERS.len()];
    // Chromium ShuffleBrandList writes shuffled[order[i]] = list[i].
    let mut shuffled = vec![
        Brand {
            brand: String::new(),
            version: String::new(),
        },
        Brand {
            brand: String::new(),
            version: String::new(),
        },
        Brand {
            brand: String::new(),
            version: String::new(),
        },
    ];
    for i in 0..3 {
        shuffled[order[i]] = list[i].clone();
    }
    shuffled
}

fn is_grease_brand(brand: &str) -> bool {
    brand.contains("Not")
}

fn chrome(platform: &str, ua_platform: &str, arch: &str, plat_ver: &str, ua: &str) -> Profile {
    let mut p = Profile {
        user_agent: Some(ua.into()),
        platform: Some(platform.into()),
        ua_platform: Some(ua_platform.into()),
        language: Some("en-US".into()),
        languages: vec!["en-US".into(), "en".into()],
        vendor: Some("Google Inc.".into()),
        product: Some("Gecko".into()),
        app_name: Some("Netscape".into()),
        app_code_name: Some("Mozilla".into()),
        app_version: Some(app_version_from_ua(ua)),
        hardware_concurrency: Some(8),
        device_memory: Some(8.0),
        max_touch_points: Some(0),
        webdriver: Some(false),
        cookie_enabled: Some(true),
        on_line: Some(true),
        global_privacy_control: Some(false),
        mobile: Some(false),
        wow64: Some(false),
        screen_width: Some(1920),
        screen_height: Some(1080),
        avail_width: Some(1920),
        avail_height: Some(1040),
        color_depth: Some(24),
        pixel_depth: Some(24),
        orientation_angle: Some(0),
        orientation_type: Some("landscape-primary".into()),
        viewport_width: Some(1920),
        viewport_height: Some(969),
        device_scale_factor: Some(1.0),
        webgl_vendor: Some("Google Inc. (NVIDIA)".into()),
        webgl_renderer: Some("ANGLE (NVIDIA, NVIDIA GeForce GTX 1080 (0x00001B80) Direct3D11 vs_5_0 ps_5_0, D3D11)".into()),
        webgl_version: Some("WebGL 1.0 (OpenGL ES 2.0 Chromium)".into()),
        architecture: Some(arch.into()),
        bitness: Some("64".into()),
        model: Some(String::new()),
        platform_version: Some(plat_ver.into()),
        ua_full_version: Some(CHROME_FULL.into()),
        form_factor: Some("Desktop".into()),
        brands: chrome_brands(),
        canvas_seed: Some(hash64(ua.as_bytes())),
        canvas_noise: Some(2),
        vendor_sub: Some(String::new()),
        product_sub: Some("20030107".into()),
        pdf_viewer_enabled: Some(true),
        connection_rtt: None,
        connection_downlink: None,
        screen_x: Some(0),
        screen_y: Some(0),
        outer_width: Some(1920),
        outer_height: Some(1040),
        timezone: Some("America/New_York".into()),
        locale: Some("en-US".into()),
        accept_language: Some("en-US,en;q=0.9".into()),
        ..Profile::default()
    };
    if platform == "MacIntel" {
        p.webgl_vendor = Some("Google Inc. (Apple)".into());
        p.webgl_renderer = Some("ANGLE (Apple, ANGLE Metal Renderer: Apple M1, Unspecified Version)".into());
    } else if platform.starts_with("Linux") {
        p.webgl_vendor = Some("Google Inc. (Intel)".into());
        p.webgl_renderer = Some("ANGLE (Intel, Mesa Intel(R) UHD Graphics 620 (KBL GT2), OpenGL 4.6)".into());
    }
    p
}

fn firefox(platform: &str, ua_platform: &str, ua: &str) -> Profile {
    Profile {
        user_agent: Some(ua.into()),
        platform: Some(platform.into()),
        ua_platform: Some(ua_platform.into()),
        language: Some("en-US".into()),
        languages: vec!["en-US".into(), "en".into()],
        vendor: Some(String::new()),
        product: Some("Gecko".into()),
        app_name: Some("Netscape".into()),
        app_code_name: Some("Mozilla".into()),
        app_version: Some(app_version_from_ua(ua)),
        hardware_concurrency: Some(8),
        device_memory: Some(8.0),
        max_touch_points: Some(0),
        webdriver: Some(false),
        cookie_enabled: Some(true),
        on_line: Some(true),
        global_privacy_control: Some(false),
        mobile: Some(false),
        wow64: Some(false),
        screen_width: Some(1920),
        screen_height: Some(1080),
        avail_width: Some(1920),
        avail_height: Some(1040),
        color_depth: Some(24),
        pixel_depth: Some(24),
        orientation_angle: Some(0),
        orientation_type: Some("landscape-primary".into()),
        viewport_width: Some(1920),
        viewport_height: Some(1080),
        device_scale_factor: Some(1.0),
        webgl_vendor: Some("Mozilla".into()),
        webgl_renderer: Some("Mozilla -- Intel(R) UHD Graphics".into()),
        webgl_version: Some("WebGL 1.0".into()),
        architecture: Some("x86".into()),
        bitness: Some("64".into()),
        model: Some(String::new()),
        platform_version: Some(String::new()),
        ua_full_version: Some("140.0".into()),
        form_factor: Some("Desktop".into()),
        brands: vec![Brand { brand: "Firefox".into(), version: "140".into() }],
        canvas_seed: Some(hash64(ua.as_bytes())),
        canvas_noise: Some(2),
        vendor_sub: Some(String::new()),
        product_sub: Some("20100101".into()),
        pdf_viewer_enabled: Some(true),
        connection_rtt: None,
        connection_downlink: None,
        screen_x: Some(0),
        screen_y: Some(0),
        outer_width: Some(1920),
        outer_height: Some(1080),
        ..Profile::default()
    }
}

fn safari() -> Profile {
    let ua = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
    Profile {
        user_agent: Some(ua.into()),
        platform: Some("MacIntel".into()),
        ua_platform: Some("macOS".into()),
        language: Some("en-US".into()),
        languages: vec!["en-US".into(), "en".into()],
        vendor: Some("Apple Computer, Inc.".into()),
        product: Some("Gecko".into()),
        app_name: Some("Netscape".into()),
        app_code_name: Some("Mozilla".into()),
        app_version: Some(app_version_from_ua(ua)),
        hardware_concurrency: Some(8),
        device_memory: Some(8.0),
        max_touch_points: Some(0),
        webdriver: Some(false),
        cookie_enabled: Some(true),
        on_line: Some(true),
        global_privacy_control: Some(false),
        mobile: Some(false),
        wow64: Some(false),
        screen_width: Some(1440),
        screen_height: Some(900),
        avail_width: Some(1440),
        avail_height: Some(875),
        color_depth: Some(30),
        pixel_depth: Some(30),
        orientation_angle: Some(0),
        orientation_type: Some("landscape-primary".into()),
        viewport_width: Some(1440),
        viewport_height: Some(900),
        device_scale_factor: Some(2.0),
        webgl_vendor: Some("Apple Inc.".into()),
        webgl_renderer: Some("Apple GPU".into()),
        webgl_version: Some("WebGL 1.0".into()),
        architecture: Some("arm".into()),
        bitness: Some("64".into()),
        model: Some(String::new()),
        platform_version: Some("14.0.0".into()),
        ua_full_version: Some("18.0".into()),
        form_factor: Some("Desktop".into()),
        brands: vec![Brand { brand: "Safari".into(), version: "18".into() }],
        canvas_seed: Some(hash64(ua.as_bytes())),
        canvas_noise: Some(2),
        vendor_sub: Some(String::new()),
        product_sub: Some("20030107".into()),
        pdf_viewer_enabled: Some(true),
        connection_rtt: None,
        connection_downlink: None,
        screen_x: Some(0),
        screen_y: Some(0),
        outer_width: Some(1440),
        outer_height: Some(900),
        ..Profile::default()
    }
}

fn app_version_from_ua(ua: &str) -> String {
    if let Some(rest) = ua.strip_prefix("Mozilla/") {
        rest.to_string()
    } else {
        ua.to_string()
    }
}

fn merge(base: &mut Profile, input: Input) {
    if let Some(screen) = input.screen {
        opt_overwrite(&mut base.screen_width, screen.width);
        opt_overwrite(&mut base.screen_height, screen.height);
        opt_overwrite(&mut base.avail_width, screen.avail_width);
        opt_overwrite(&mut base.avail_height, screen.avail_height);
        opt_overwrite(&mut base.color_depth, screen.color_depth);
        opt_overwrite(&mut base.pixel_depth, screen.pixel_depth);
        opt_overwrite(&mut base.orientation_angle, screen.orientation_angle);
        opt_overwrite(&mut base.orientation_type, screen.orientation_type);
    }
    if let Some(vp) = input.viewport {
        opt_overwrite(&mut base.viewport_width, vp.width);
        opt_overwrite(&mut base.viewport_height, vp.height);
        opt_overwrite(&mut base.device_scale_factor, vp.device_scale_factor);
    }
    if let Some(geo) = input.geolocation {
        opt_overwrite(&mut base.latitude, geo.latitude);
        opt_overwrite(&mut base.longitude, geo.longitude);
        opt_overwrite(&mut base.accuracy, geo.accuracy);
    }
    if let Some(gl) = input.webgl {
        opt_overwrite(&mut base.webgl_vendor, gl.vendor);
        opt_overwrite(&mut base.webgl_renderer, gl.renderer);
        opt_overwrite(&mut base.webgl_version, gl.version);
    }
    if let Some(cv) = input.canvas {
        opt_overwrite(&mut base.canvas_seed, cv.seed);
        opt_overwrite(&mut base.canvas_noise, cv.noise);
    }
    if let Some(ua) = input.user_agent_data {
        if let Some(brands) = ua.brands {
            base.brands = brands.into_iter().map(|b| Brand { brand: b.brand, version: b.version }).collect();
        }
        opt_overwrite(&mut base.architecture, ua.architecture);
        opt_overwrite(&mut base.bitness, ua.bitness);
        opt_overwrite(&mut base.model, ua.model);
        opt_overwrite(&mut base.platform_version, ua.platform_version);
        opt_overwrite(&mut base.ua_full_version, ua.ua_full_version);
        opt_overwrite(&mut base.form_factor, ua.form_factor);
        opt_overwrite(&mut base.mobile, ua.mobile);
        opt_overwrite(&mut base.wow64, ua.wow64);
        opt_overwrite(&mut base.ua_platform, ua.platform);
    }

    opt_overwrite(&mut base.user_agent, input.user_agent);
    opt_overwrite(&mut base.platform, input.platform);
    opt_overwrite(&mut base.ua_platform, input.ua_platform);
    opt_overwrite(&mut base.language, input.language);
    if let Some(langs) = input.languages {
        base.languages = langs;
    }
    opt_overwrite(&mut base.vendor, input.vendor);
    opt_overwrite(&mut base.product, input.product);
    opt_overwrite(&mut base.app_version, input.app_version);
    opt_overwrite(&mut base.app_name, input.app_name);
    opt_overwrite(&mut base.app_code_name, input.app_code_name);
    if let Some(dnt) = parse_dnt(input.do_not_track) {
        base.do_not_track = Some(dnt);
    }
    opt_overwrite(&mut base.timezone, input.timezone);
    opt_overwrite(&mut base.locale, input.locale);
    opt_overwrite(&mut base.accept_language, input.accept_language);
    opt_overwrite(&mut base.vendor_sub, input.vendor_sub);
    opt_overwrite(&mut base.product_sub, input.product_sub);
    opt_overwrite(&mut base.pdf_viewer_enabled, input.pdf_viewer_enabled);
    opt_overwrite(&mut base.screen_x, input.screen_x);
    opt_overwrite(&mut base.screen_y, input.screen_y);
    opt_overwrite(&mut base.outer_width, input.outer_width);
    opt_overwrite(&mut base.outer_height, input.outer_height);
    opt_overwrite(&mut base.hardware_concurrency, input.hardware_concurrency);
    opt_overwrite(&mut base.device_memory, input.device_memory);
    opt_overwrite(&mut base.max_touch_points, input.max_touch_points);
    opt_overwrite(&mut base.connection_rtt, input.connection_rtt);
    opt_overwrite(&mut base.connection_downlink, input.connection_downlink);
    opt_overwrite(&mut base.webdriver, input.webdriver);
    opt_overwrite(&mut base.cookie_enabled, input.cookie_enabled);
    opt_overwrite(&mut base.on_line, input.on_line);
    opt_overwrite(&mut base.global_privacy_control, input.global_privacy_control);
    opt_overwrite(&mut base.mobile, input.mobile);
    opt_overwrite(&mut base.wow64, input.wow64);
    opt_overwrite(&mut base.screen_width, input.screen_width);
    opt_overwrite(&mut base.screen_height, input.screen_height);
    opt_overwrite(&mut base.avail_width, input.avail_width);
    opt_overwrite(&mut base.avail_height, input.avail_height);
    opt_overwrite(&mut base.color_depth, input.color_depth);
    opt_overwrite(&mut base.pixel_depth, input.pixel_depth);
    opt_overwrite(&mut base.orientation_angle, input.orientation_angle);
    opt_overwrite(&mut base.orientation_type, input.orientation_type);
    opt_overwrite(&mut base.viewport_width, input.viewport_width);
    opt_overwrite(&mut base.viewport_height, input.viewport_height);
    opt_overwrite(&mut base.device_scale_factor, input.device_scale_factor);
    opt_overwrite(&mut base.latitude, input.latitude);
    opt_overwrite(&mut base.longitude, input.longitude);
    opt_overwrite(&mut base.accuracy, input.accuracy);
    opt_overwrite(&mut base.webgl_vendor, input.webgl_vendor);
    opt_overwrite(&mut base.webgl_renderer, input.webgl_renderer);
    opt_overwrite(&mut base.webgl_version, input.webgl_version);
    opt_overwrite(&mut base.canvas_seed, input.canvas_seed.or(input.seed));
    opt_overwrite(&mut base.canvas_noise, input.canvas_noise);
    if let Some(brands) = input.brands {
        base.brands = brands.into_iter().map(|b| Brand { brand: b.brand, version: b.version }).collect();
    }
    opt_overwrite(&mut base.architecture, input.architecture);
    opt_overwrite(&mut base.bitness, input.bitness);
    opt_overwrite(&mut base.model, input.model);
    opt_overwrite(&mut base.platform_version, input.platform_version);
    opt_overwrite(&mut base.ua_full_version, input.ua_full_version);
    opt_overwrite(&mut base.form_factor, input.form_factor);
}

fn finalize(p: &mut Profile) {
    if p.languages.is_empty() {
        if let Some(al) = &p.accept_language {
            p.languages = al
                .split(',')
                .filter_map(|part| {
                    let tag = part.split(';').next()?.trim();
                    if tag.is_empty() { None } else { Some(tag.to_string()) }
                })
                .collect();
        }
    }
    if p.language.is_none() {
        if let Some(first) = p.languages.first() {
            p.language = Some(first.clone());
        }
    }
    if p.languages.is_empty() {
        if let Some(lang) = &p.language {
            p.languages.push(lang.clone());
        }
    }
    if p.locale.is_none() {
        p.locale = p.language.clone();
    }
    if p.viewport_width.is_none() {
        p.viewport_width = p.screen_width;
    }
    if p.viewport_height.is_none() {
        p.viewport_height = p.screen_height;
    }
    if p.outer_width.is_none() {
        p.outer_width = p.screen_width.or(p.viewport_width);
    }
    if p.outer_height.is_none() {
        p.outer_height = p.screen_height.or(p.viewport_height);
    }
    // The page fits inside the window. The window can be smaller than the
    // monitor: a 3440-wide screen often has a 1700-wide Chrome window.
    if let Some(sw) = p.screen_width {
        if p.viewport_width.is_some_and(|w| w > sw) {
            p.viewport_width = Some(sw);
        }
    }
    if let Some(sh) = p.screen_height {
        if p.viewport_height.is_some_and(|h| h > sh) {
            p.viewport_height = Some(sh);
        }
    }
    if let Some(vw) = p.viewport_width {
        if p.outer_width.unwrap_or(0) < vw {
            p.outer_width = Some(vw);
        }
    }
    if let Some(vh) = p.viewport_height {
        if p.outer_height.unwrap_or(0) < vh {
            p.outer_height = Some(vh);
        }
    }
    // A preset starts at 1920×1040. A smaller monitor must pull that window
    // back onto the work area, and the page has to sit inside the window.
    if let (Some(max_w), Some(max_h)) = (p.avail_width.or(p.screen_width), p.avail_height.or(p.screen_height)) {
        let ow = p.outer_width.unwrap_or(max_w);
        let oh = p.outer_height.unwrap_or(max_h);
        if ow > max_w || oh > max_h {
            let ow = ow.min(max_w);
            let oh = oh.min(max_h);
            p.outer_width = Some(ow);
            p.outer_height = Some(oh);
            if p.viewport_width.is_some_and(|vw| vw > ow) {
                p.viewport_width = Some(ow.saturating_sub(16).max(320).min(ow));
            }
            if p.viewport_height.is_some_and(|vh| vh > oh) {
                p.viewport_height = Some(oh.saturating_sub(87).max(240).min(oh));
            }
        }
    }
    if p.language.is_none() {
        if let Some(al) = &p.accept_language {
            if let Some(first) = al.split([',', ';']).next() {
                let trimmed = first.trim();
                if !trimmed.is_empty() {
                    p.language = Some(trimmed.to_string());
                }
            }
        }
    }
    if p.accept_language.is_none() && !p.languages.is_empty() {
        p.accept_language = Some(accept_language_header(&p.languages));
    }
    if p.sec_ch_ua.is_none() && !p.brands.is_empty() {
        p.sec_ch_ua = Some(client_hint(&p.brands, false));
        p.sec_ch_ua_full = Some(client_hint(&p.brands, true));
    }
    if p.ua_full_version.is_none() {
        if let Some(b) = p.brands.iter().find(|b| !is_grease_brand(&b.brand)) {
            p.ua_full_version = Some(b.version.clone());
        } else if let Some(b) = p.brands.first() {
            p.ua_full_version = Some(b.version.clone());
        }
    }
    if let Some(full) = p.ua_full_version.clone() {
        let mut changed = false;
        for b in &mut p.brands {
            if !is_grease_brand(&b.brand) && b.version != full {
                b.version = full.clone();
                changed = true;
            }
        }
        if changed && !p.brands.is_empty() {
            p.sec_ch_ua = Some(client_hint(&p.brands, false));
            p.sec_ch_ua_full = Some(client_hint(&p.brands, true));
        }
    }
    if let Some(ua) = &p.user_agent {
        let stale = p
            .app_version
            .as_deref()
            .is_some_and(|v| v.contains("Chrome/153.0.0.0") && !ua.contains("Chrome/153.0.0.0"));
        if p.app_version.is_none() || stale {
            p.app_version = Some(app_version_from_ua(ua));
        }
    }
    if p.canvas_seed.is_none() {
        if let Some(ua) = &p.user_agent {
            p.canvas_seed = Some(hash64(ua.as_bytes()));
        }
    }
    if let Some(seed) = p.canvas_seed {
        if p.canvas_noise.unwrap_or(0) > 0 {
            let png = png_with_comment(seed);
            p.canvas_data_url = Some(format!("data:image/png;base64,{}", b64(&png)));
            p.canvas_png = Some(png);
        }
    }
}

fn accept_language_header(langs: &[String]) -> String {
    let mut out = String::new();
    for (i, lang) in langs.iter().take(MAX_LANGS).enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(lang);
        if i > 0 {
            let q = 9u32.saturating_sub(i as u32);
            out.push_str(&format!(";q=0.{q}"));
        }
    }
    out
}

fn client_hint(brands: &[Brand], full: bool) -> String {
    let mut out = String::new();
    for (i, b) in brands.iter().take(MAX_BRANDS).enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        let ver = if full { &b.version } else { b.version.split('.').next().unwrap_or(&b.version) };
        out.push('"');
        out.push_str(&b.brand);
        out.push_str("\";v=\"");
        out.push_str(ver);
        out.push('"');
    }
    out
}

fn hash64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

pub fn noise_rgba(buf: &mut [u8], width: u32, height: u32, seed: u64, strength: u32) {
    if strength == 0 || buf.is_empty() {
        return;
    }
    let pixels = (width as usize).saturating_mul(height as usize);
    let len = buf.len().min(pixels.saturating_mul(4));
    // A 1×1 read is a color probe (`#f00` must stay 255,0,0,255). Flipping
    // that pixel is how a page decides the canvas is fake. Chrome's own
    // noise hook only perturbs a few percent of a real drawing.
    if pixels <= 1 {
        return;
    }
    let mut state = seed ^ 0xA5A5_A5A5_A5A5_A5A5;
    // strength 2 → about one pixel in 25, red channel only.
    let denom = (50 / strength.clamp(1, 10)).max(1);
    let mut flipped = false;
    let mut i = 0usize;
    while i + 4 <= len {
        state = splitmix64(state);
        if buf[i + 3] != 0 && (state as u32) % denom == 0 {
            buf[i] ^= 1;
            flipped = true;
        }
        i += 4;
    }
    if !flipped {
        let mut j = 0usize;
        while j + 4 <= len {
            if buf[j + 3] != 0 {
                buf[j] ^= 1;
                break;
            }
            j += 4;
        }
    }
}

/// 1x1 transparent PNG plus a tEXt comment derived from `seed`.
fn png_with_comment(seed: u64) -> Vec<u8> {
    const BASE: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A,
        0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
        0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4, 0x89,
        0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54,
        0x78, 0x9C, 0x63, 0x00, 0x01, 0x00, 0x00, 0x05, 0x00, 0x01,
        0x0D, 0x0A, 0x2D, 0xB4,
    ];
    const IEND: &[u8] = &[
        0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    let comment = format!("Comment\0{seed:016x}");
    let mut chunk = Vec::with_capacity(12 + comment.len());
    chunk.extend_from_slice(&(comment.len() as u32).to_be_bytes());
    chunk.extend_from_slice(b"tEXt");
    chunk.extend_from_slice(comment.as_bytes());
    let crc = crc32(&chunk[4..]);
    chunk.extend_from_slice(&crc.to_be_bytes());

    let mut out = Vec::with_capacity(BASE.len() + chunk.len() + IEND.len());
    out.extend_from_slice(BASE);
    out.extend_from_slice(&chunk);
    out.extend_from_slice(IEND);
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = if crc & 1 == 1 { 0xEDB8_8320 } else { 0 };
            crc = (crc >> 1) ^ mask;
        }
    }
    !crc
}

fn b64(data: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < data.len() {
        let b0 = data[i];
        let b1 = if i + 1 < data.len() { data[i + 1] } else { 0 };
        let b2 = if i + 2 < data.len() { data[i + 2] } else { 0 };
        out.push(T[(b0 >> 2) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < data.len() {
            out.push(T[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < data.len() {
            out.push(T[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn fill_snapshot(p: &Profile, out: &mut LpFingerprint) {
    *out = LpFingerprint {
        user_agent: LpStr::from_opt(&p.user_agent),
        platform: LpStr::from_opt(&p.platform),
        ua_platform: LpStr::from_opt(&p.ua_platform),
        language: LpStr::from_opt(&p.language),
        vendor: LpStr::from_opt(&p.vendor),
        product: LpStr::from_opt(&p.product),
        app_version: LpStr::from_opt(&p.app_version),
        app_name: LpStr::from_opt(&p.app_name),
        app_code_name: LpStr::from_opt(&p.app_code_name),
        do_not_track: LpStr::from_opt(&p.do_not_track),
        timezone: LpStr::from_opt(&p.timezone),
        locale: LpStr::from_opt(&p.locale),
        accept_language: LpStr::from_opt(&p.accept_language),
        sec_ch_ua: LpStr::from_opt(&p.sec_ch_ua),
        sec_ch_ua_full: LpStr::from_opt(&p.sec_ch_ua_full),
        webgl_vendor: LpStr::from_opt(&p.webgl_vendor),
        webgl_renderer: LpStr::from_opt(&p.webgl_renderer),
        webgl_version: LpStr::from_opt(&p.webgl_version),
        architecture: LpStr::from_opt(&p.architecture),
        bitness: LpStr::from_opt(&p.bitness),
        model: LpStr::from_opt(&p.model),
        platform_version: LpStr::from_opt(&p.platform_version),
        ua_full_version: LpStr::from_opt(&p.ua_full_version),
        form_factor: LpStr::from_opt(&p.form_factor),
        orientation_type: LpStr::from_opt(&p.orientation_type),
        canvas_data_url: LpStr::from_opt(&p.canvas_data_url),
        canvas_png: match &p.canvas_png {
            Some(v) => LpStr { ptr: v.as_ptr(), len: v.len() },
            None => LpStr::EMPTY,
        },
        vendor_sub: LpStr::from_opt(&p.vendor_sub),
        product_sub: LpStr::from_opt(&p.product_sub),
        languages: [LpStr::EMPTY; MAX_LANGS],
        languages_len: 0,
        brands: [LpBrand { brand: LpStr::EMPTY, version: LpStr::EMPTY }; MAX_BRANDS],
        brands_len: 0,
        hardware_concurrency: p.hardware_concurrency.unwrap_or(UNSET_U32),
        max_touch_points: p.max_touch_points.unwrap_or(UNSET_U32),
        screen_width: p.screen_width.unwrap_or(UNSET_U32),
        screen_height: p.screen_height.unwrap_or(UNSET_U32),
        avail_width: p.avail_width.unwrap_or(UNSET_U32),
        avail_height: p.avail_height.unwrap_or(UNSET_U32),
        color_depth: p.color_depth.unwrap_or(UNSET_U32),
        pixel_depth: p.pixel_depth.unwrap_or(UNSET_U32),
        viewport_width: p.viewport_width.unwrap_or(UNSET_U32),
        viewport_height: p.viewport_height.unwrap_or(UNSET_U32),
        screen_x: p.screen_x.unwrap_or(UNSET_U32),
        screen_y: p.screen_y.unwrap_or(UNSET_U32),
        outer_width: p.outer_width.unwrap_or(UNSET_U32),
        outer_height: p.outer_height.unwrap_or(UNSET_U32),
        canvas_noise: p.canvas_noise.unwrap_or(0),
        orientation_angle: p.orientation_angle.unwrap_or(UNSET_I32),
        device_memory: p.device_memory.unwrap_or(UNSET_F64),
        device_scale_factor: p.device_scale_factor.unwrap_or(UNSET_F64),
        latitude: p.latitude.unwrap_or(UNSET_F64),
        longitude: p.longitude.unwrap_or(UNSET_F64),
        accuracy: p.accuracy.unwrap_or(UNSET_F64),
        canvas_seed: p.canvas_seed.unwrap_or(0),
        webdriver: bool_u8(p.webdriver),
        cookie_enabled: bool_u8(p.cookie_enabled),
        on_line: bool_u8(p.on_line),
        global_privacy_control: bool_u8(p.global_privacy_control),
        mobile: bool_u8(p.mobile),
        wow64: bool_u8(p.wow64),
        has_geolocation: if p.latitude.is_some() && p.longitude.is_some() { 1 } else { 0 },
        pdf_viewer_enabled: bool_u8(p.pdf_viewer_enabled),
        connection_rtt: p.connection_rtt.unwrap_or(UNSET_U32),
        connection_downlink: p.connection_downlink.unwrap_or(UNSET_F64),
    };

    out.languages_len = p.languages.len().min(MAX_LANGS) as u32;
    for (i, lang) in p.languages.iter().take(MAX_LANGS).enumerate() {
        out.languages[i] = LpStr { ptr: lang.as_ptr(), len: lang.len() };
    }
    out.brands_len = p.brands.len().min(MAX_BRANDS) as u32;
    for (i, b) in p.brands.iter().take(MAX_BRANDS).enumerate() {
        out.brands[i] = LpBrand {
            brand: LpStr { ptr: b.brand.as_ptr(), len: b.brand.len() },
            version: LpStr { ptr: b.version.as_ptr(), len: b.version.len() },
        };
    }
}

fn bool_u8(v: Option<bool>) -> u8 {
    match v {
        Some(true) => 1,
        Some(false) => 0,
        None => UNSET_U8,
    }
}

fn resolve_profile(json: &[u8], onto: Option<Profile>) -> Result<Profile, i32> {
    let input: Input = serde_json::from_slice(json).map_err(|_| -1)?;
    let mut profile = if let Some(name) = input.preset.as_deref() {
        preset(name)?
    } else {
        onto.unwrap_or_default()
    };
    merge(&mut profile, input);
    finalize(&mut profile);
    Ok(profile)
}

fn load_profile(json: &[u8]) -> Result<Profile, i32> {
    resolve_profile(json, None)
}

fn dump_profile(p: &Profile) -> String {
    let mut map = serde_json::Map::new();
    let put = |map: &mut serde_json::Map<String, Value>, k: &str, v: &Option<String>| {
        if let Some(s) = v {
            map.insert(k.into(), Value::String(s.clone()));
        }
    };
    put(&mut map, "userAgent", &p.user_agent);
    put(&mut map, "platform", &p.platform);
    put(&mut map, "uaPlatform", &p.ua_platform);
    put(&mut map, "language", &p.language);
    if !p.languages.is_empty() {
        map.insert("languages".into(), Value::Array(p.languages.iter().map(|s| Value::String(s.clone())).collect()));
    }
    put(&mut map, "vendor", &p.vendor);
    put(&mut map, "timezone", &p.timezone);
    put(&mut map, "locale", &p.locale);
    if let Some(n) = p.hardware_concurrency {
        map.insert("hardwareConcurrency".into(), n.into());
    }
    if let Some(n) = p.device_memory {
        map.insert("deviceMemory".into(), n.into());
    }
    if let Some(n) = p.max_touch_points {
        map.insert("maxTouchPoints".into(), n.into());
    }
    if let Some(n) = p.connection_rtt {
        map.insert("connectionRtt".into(), n.into());
    }
    if let Some(n) = p.connection_downlink {
        map.insert("connectionDownlink".into(), n.into());
    }
    if let Some(b) = p.webdriver {
        map.insert("webdriver".into(), b.into());
    }
    if let Some(n) = p.screen_width {
        map.insert("screenWidth".into(), n.into());
    }
    if let Some(n) = p.screen_height {
        map.insert("screenHeight".into(), n.into());
    }
    put(&mut map, "webglVendor", &p.webgl_vendor);
    put(&mut map, "webglRenderer", &p.webgl_renderer);
    if let Some(seed) = p.canvas_seed {
        map.insert("canvasSeed".into(), seed.into());
    }
    if !p.brands.is_empty() {
        let brands = p.brands.iter().map(|b| {
            let mut o = serde_json::Map::new();
            o.insert("brand".into(), Value::String(b.brand.clone()));
            o.insert("version".into(), Value::String(b.version.clone()));
            Value::Object(o)
        }).collect();
        map.insert("brands".into(), Value::Array(brands));
    }
    Value::Object(map).to_string()
}

#[no_mangle]
pub extern "C" fn lp_fp_load_json(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() {
        return -1;
    }
    let json = unsafe { std::slice::from_raw_parts(ptr, len) };
    match load_profile(json) {
        Ok(profile) => {
            if let Ok(mut state) = STATE.lock() {
                state.profile = Some(profile);
                0
            } else {
                -3
            }
        }
        Err(code) => code,
    }
}

#[no_mangle]
pub extern "C" fn lp_fp_merge_json(ptr: *const u8, len: usize) -> i32 {
    if ptr.is_null() {
        return -1;
    }
    let json = unsafe { std::slice::from_raw_parts(ptr, len) };
    let mut state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return -3,
    };
    let current = state.profile.clone();
    match resolve_profile(json, current) {
        Ok(profile) => {
            state.profile = Some(profile);
            0
        }
        Err(code) => code,
    }
}

#[no_mangle]
pub extern "C" fn lp_fp_clear() {
    if let Ok(mut state) = STATE.lock() {
        state.profile = None;
    }
}

#[no_mangle]
pub extern "C" fn lp_fp_is_active() -> u8 {
    STATE.lock().ok().and_then(|s| s.profile.as_ref().map(|_| 1)).unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn lp_fp_snapshot(out: *mut LpFingerprint) -> u8 {
    if out.is_null() {
        return 0;
    }
    let state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let Some(profile) = state.profile.as_ref() else {
        return 0;
    };
    fill_snapshot(profile, &mut *out);
    1
}

#[no_mangle]
pub unsafe extern "C" fn lp_fp_noise_rgba(buf: *mut u8, len: usize, width: u32, height: u32) {
    if buf.is_null() || len == 0 {
        return;
    }
    let state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    let Some(profile) = state.profile.as_ref() else {
        return;
    };
    let seed = profile.canvas_seed.unwrap_or(0);
    let strength = profile.canvas_noise.unwrap_or(0);
    if seed == 0 || strength == 0 {
        return;
    }
    let slice = std::slice::from_raw_parts_mut(buf, len);
    noise_rgba(slice, width, height, seed, strength);
}

#[no_mangle]
pub unsafe extern "C" fn lp_fp_canvas_data_url_mixed(
    extra: u64,
    out: *mut u8,
    cap: usize,
    written: *mut usize,
) -> i32 {
    if out.is_null() || written.is_null() {
        return -1;
    }
    let state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return -3,
    };
    let seed = state
        .profile
        .as_ref()
        .and_then(|p| p.canvas_seed)
        .unwrap_or(0)
        ^ extra;
    let png = png_with_comment(seed);
    let url = format!("data:image/png;base64,{}", b64(&png));
    if url.len() > cap {
        return -2;
    }
    std::ptr::copy_nonoverlapping(url.as_ptr(), out, url.len());
    *written = url.len();
    0
}

#[no_mangle]
pub unsafe extern "C" fn lp_fp_dump_json(out: *mut u8, cap: usize, written: *mut usize) -> i32 {
    if out.is_null() || written.is_null() {
        return -1;
    }
    let state = match STATE.lock() {
        Ok(s) => s,
        Err(_) => return -3,
    };
    let Some(profile) = state.profile.as_ref() else {
        *written = 0;
        return 0;
    };
    let json = dump_profile(profile);
    if json.len() > cap {
        return -2;
    }
    std::ptr::copy_nonoverlapping(json.as_ptr(), out, json.len());
    *written = json.len();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_chrome_win_sets_mozilla_ua() {
        let json = br#"{"preset":"chrome-win","hardwareConcurrency":16}"#;
        let p = load_profile(json).unwrap();
        assert!(p.user_agent.unwrap().contains("Mozilla/5.0"));
        assert_eq!(p.hardware_concurrency, Some(16));
        assert_eq!(p.platform.as_deref(), Some("Win32"));
        assert!(p.canvas_data_url.unwrap().starts_with("data:image/png;base64,"));
    }

    #[test]
    fn merge_keeps_existing_and_overrides() {
        let mut p = load_profile(br#"{"preset":"chrome-win"}"#).unwrap();
        let overlay: Input = serde_json::from_slice(br#"{"hardwareConcurrency":32,"platform":"Win32"}"#).unwrap();
        merge(&mut p, overlay);
        finalize(&mut p);
        assert_eq!(p.hardware_concurrency, Some(32));
        assert!(p.user_agent.as_ref().unwrap().contains("Mozilla/5.0"));
    }

    #[test]
    fn unknown_preset_fails() {
        match load_profile(br#"{"preset":"netscape"}"#) {
            Err(-2) => {}
            Ok(_) => panic!("expected -2, got Ok"),
            Err(code) => panic!("expected -2, got {code}"),
        }
    }

    #[test]
    fn chrome_client_hints_split_short_and_full() {
        let mut p = load_profile(br#"{"preset":"chrome-win"}"#).unwrap();
        finalize(&mut p);
        let short = p.sec_ch_ua.as_ref().unwrap();
        let full = p.sec_ch_ua_full.as_ref().unwrap();
        assert_eq!(
            short,
            "\"Google Chrome\";v=\"153\", \"Not_A Brand\";v=\"8\", \"Chromium\";v=\"153\""
        );
        assert!(!short.contains("153.0.8010.54"));
        assert!(full.contains("153.0.8010.54"));
        assert!(full.contains("8.0.0.0"));
        assert_eq!(p.ua_full_version.as_deref(), Some("153.0.8010.54"));
        assert!(p.user_agent.unwrap().contains("Chrome/153.0.0.0"));
    }

    #[test]
    fn canvas_noise_is_deterministic() {
        let mut a = [0u8; 16];
        let mut b = [0u8; 16];
        for px in a.chunks_mut(4) {
            px[3] = 255;
        }
        for px in b.chunks_mut(4) {
            px[3] = 255;
        }
        noise_rgba(&mut a, 2, 2, 99, 1);
        noise_rgba(&mut b, 2, 2, 99, 1);
        assert_eq!(a, b);
        let mut clear = [0u8; 16];
        for px in clear.chunks_mut(4) {
            px[3] = 255;
        }
        assert_ne!(a, clear);
    }

    #[test]
    fn smaller_monitor_pulls_the_window_onto_the_work_area() {
        let mac = load_profile(
            br#"{"preset":"chrome-mac","screen":{"width":1440,"height":900,"availWidth":1440,"availHeight":860},"viewport":{"width":1440,"height":900,"deviceScaleFactor":2}}"#,
        )
        .unwrap();
        assert_eq!(mac.outer_width, Some(1440));
        assert_eq!(mac.outer_height, Some(860));
        assert_eq!(mac.viewport_width, Some(1440));
        assert!(mac.viewport_height.unwrap() < 860);

        let kept = load_profile(
            br#"{"preset":"chrome-win","screen":{"width":3440,"height":1440,"availWidth":3440,"availHeight":1392},"viewport":{"width":1520,"height":769},"outerWidth":1536,"outerHeight":864}"#,
        )
        .unwrap();
        assert_eq!(kept.outer_width, Some(1536));
        assert_eq!(kept.outer_height, Some(864));
        assert_eq!(kept.viewport_width, Some(1520));
        assert_eq!(kept.viewport_height, Some(769));
    }

    fn canvas_noise_leaves_transparent_pixels() {
        let mut buf = [0u8; 16];
        buf[4] = 10;
        buf[7] = 255;
        noise_rgba(&mut buf, 2, 2, 99, 1);
        assert_eq!(&buf[0..4], &[0, 0, 0, 0]);
    }
}
