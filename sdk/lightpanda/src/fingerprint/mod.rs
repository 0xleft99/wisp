//! Typed fingerprint builder. Completes in the IDE; serializes to the engine
//! `LP.setFingerprint` JSON.
//!
//! OS machines are **feature-gated**. Default crate feature is `fp-win` only:
//! Mac / Linux GPU strings are not compiled in. Enable `fp-mac`, `fp-linux`,
//! or `fp-all` when you need those identities.
//!
//! ```ignore
//! page.set_fingerprint(Fingerprint::chrome_win().zh_cn())?;
//! page.set_fingerprint(Fingerprint::chrome_win_rtx4070())?;
//! page.set_fingerprint(Fingerprint::chrome_win_random())?;
//! ```

mod webgl;

#[cfg(feature = "fp-linux")]
mod linux;
#[cfg(feature = "fp-mac")]
mod mac;
#[cfg(feature = "fp-win")]
mod win;

pub use webgl::Webgl;

use serde_json::{json, Map, Value};

/// Browser + OS bundle the engine ships. Unknown names are sent through and
/// the engine rejects them (`UnknownFingerprintPreset`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preset {
    ChromeWin,
    ChromeMac,
    ChromeLinux,
    FirefoxWin,
    FirefoxMac,
    SafariMac,
    Custom(String),
}

impl Preset {
    pub fn as_str(&self) -> &str {
        match self {
            Self::ChromeWin => "chrome-win",
            Self::ChromeMac => "chrome-mac",
            Self::ChromeLinux => "chrome-linux",
            Self::FirefoxWin => "firefox-win",
            Self::FirefoxMac => "firefox-mac",
            Self::SafariMac => "safari-mac",
            Self::Custom(s) => s,
        }
    }
}

impl From<&str> for Preset {
    fn from(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "chrome-win" | "chrome_win" => Self::ChromeWin,
            "chrome-mac" | "chrome_mac" => Self::ChromeMac,
            "chrome-linux" | "chrome_linux" => Self::ChromeLinux,
            "firefox-win" | "firefox_win" => Self::FirefoxWin,
            "firefox-mac" | "firefox_mac" => Self::FirefoxMac,
            "safari-mac" | "safari_mac" => Self::SafariMac,
            _ => Self::Custom(s.to_string()),
        }
    }
}

impl From<String> for Preset {
    fn from(s: String) -> Self {
        Preset::from(s.as_str())
    }
}

/// BCP 47 tag. Common ones are variants; anything else is [`Language::custom`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Language {
    ZhCn,
    ZhTw,
    ZhHk,
    Zh,
    En,
    EnUs,
    EnGb,
    Ja,
    JaJp,
    Ko,
    KoKr,
    Fr,
    FrFr,
    De,
    DeDe,
    Es,
    EsEs,
    Ru,
    RuRu,
    PtBr,
    ItIt,
    ViVn,
    ThTh,
    IdId,
    Custom(String),
}

impl Language {
    pub fn custom(tag: impl Into<String>) -> Self {
        Self::Custom(tag.into())
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::ZhHk => "zh-HK",
            Self::Zh => "zh",
            Self::En => "en",
            Self::EnUs => "en-US",
            Self::EnGb => "en-GB",
            Self::Ja => "ja",
            Self::JaJp => "ja-JP",
            Self::Ko => "ko",
            Self::KoKr => "ko-KR",
            Self::Fr => "fr",
            Self::FrFr => "fr-FR",
            Self::De => "de",
            Self::DeDe => "de-DE",
            Self::Es => "es",
            Self::EsEs => "es-ES",
            Self::Ru => "ru",
            Self::RuRu => "ru-RU",
            Self::PtBr => "pt-BR",
            Self::ItIt => "it-IT",
            Self::ViVn => "vi-VN",
            Self::ThTh => "th-TH",
            Self::IdId => "id-ID",
            Self::Custom(s) => s,
        }
    }
}

impl From<&str> for Language {
    fn from(s: &str) -> Self {
        match s {
            "zh-CN" | "zh_CN" => Self::ZhCn,
            "zh-TW" | "zh_TW" => Self::ZhTw,
            "zh-HK" | "zh_HK" => Self::ZhHk,
            "zh" => Self::Zh,
            "en" => Self::En,
            "en-US" | "en_US" => Self::EnUs,
            "en-GB" | "en_GB" => Self::EnGb,
            "ja" => Self::Ja,
            "ja-JP" | "ja_JP" => Self::JaJp,
            "ko" => Self::Ko,
            "ko-KR" | "ko_KR" => Self::KoKr,
            "fr" => Self::Fr,
            "fr-FR" | "fr_FR" => Self::FrFr,
            "de" => Self::De,
            "de-DE" | "de_DE" => Self::DeDe,
            "es" => Self::Es,
            "es-ES" | "es_ES" => Self::EsEs,
            "ru" => Self::Ru,
            "ru-RU" | "ru_RU" => Self::RuRu,
            "pt-BR" | "pt_BR" => Self::PtBr,
            "it-IT" | "it_IT" => Self::ItIt,
            "vi-VN" | "vi_VN" => Self::ViVn,
            "th-TH" | "th_TH" => Self::ThTh,
            "id-ID" | "id_ID" => Self::IdId,
            _ => Self::Custom(s.to_string()),
        }
    }
}

impl From<String> for Language {
    fn from(s: String) -> Self {
        Language::from(s.as_str())
    }
}

/// IANA timezone. [`Timezone::custom`] for any other id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Timezone {
    AsiaShanghai,
    AsiaHongKong,
    AsiaTaipei,
    AsiaTokyo,
    AsiaSeoul,
    AsiaSingapore,
    AsiaBangkok,
    AsiaKolkata,
    EuropeLondon,
    EuropeParis,
    EuropeBerlin,
    AmericaNewYork,
    AmericaChicago,
    AmericaLosAngeles,
    AmericaSaoPaulo,
    Utc,
    Custom(String),
}

impl Timezone {
    pub fn custom(id: impl Into<String>) -> Self {
        Self::Custom(id.into())
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::AsiaShanghai => "Asia/Shanghai",
            Self::AsiaHongKong => "Asia/Hong_Kong",
            Self::AsiaTaipei => "Asia/Taipei",
            Self::AsiaTokyo => "Asia/Tokyo",
            Self::AsiaSeoul => "Asia/Seoul",
            Self::AsiaSingapore => "Asia/Singapore",
            Self::AsiaBangkok => "Asia/Bangkok",
            Self::AsiaKolkata => "Asia/Kolkata",
            Self::EuropeLondon => "Europe/London",
            Self::EuropeParis => "Europe/Paris",
            Self::EuropeBerlin => "Europe/Berlin",
            Self::AmericaNewYork => "America/New_York",
            Self::AmericaChicago => "America/Chicago",
            Self::AmericaLosAngeles => "America/Los_Angeles",
            Self::AmericaSaoPaulo => "America/Sao_Paulo",
            Self::Utc => "UTC",
            Self::Custom(s) => s,
        }
    }
}

impl From<&str> for Timezone {
    fn from(s: &str) -> Self {
        match s {
            "Asia/Shanghai" => Self::AsiaShanghai,
            "Asia/Hong_Kong" => Self::AsiaHongKong,
            "Asia/Taipei" => Self::AsiaTaipei,
            "Asia/Tokyo" => Self::AsiaTokyo,
            "Asia/Seoul" => Self::AsiaSeoul,
            "Asia/Singapore" => Self::AsiaSingapore,
            "Asia/Bangkok" => Self::AsiaBangkok,
            "Asia/Kolkata" => Self::AsiaKolkata,
            "Europe/London" => Self::EuropeLondon,
            "Europe/Paris" => Self::EuropeParis,
            "Europe/Berlin" => Self::EuropeBerlin,
            "America/New_York" => Self::AmericaNewYork,
            "America/Chicago" => Self::AmericaChicago,
            "America/Los_Angeles" => Self::AmericaLosAngeles,
            "America/Sao_Paulo" => Self::AmericaSaoPaulo,
            "UTC" | "Etc/UTC" => Self::Utc,
            _ => Self::Custom(s.to_string()),
        }
    }
}

impl From<String> for Timezone {
    fn from(s: String) -> Self {
        Timezone::from(s.as_str())
    }
}

/// `Intl` / `navigator` locale. Same tags as [`Language`] plus a few locale-only ones.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Locale {
    ZhCn,
    ZhTw,
    EnUs,
    EnGb,
    JaJp,
    KoKr,
    FrFr,
    DeDe,
    EsEs,
    RuRu,
    PtBr,
    Custom(String),
}

impl Locale {
    pub fn custom(tag: impl Into<String>) -> Self {
        Self::Custom(tag.into())
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::ZhTw => "zh-TW",
            Self::EnUs => "en-US",
            Self::EnGb => "en-GB",
            Self::JaJp => "ja-JP",
            Self::KoKr => "ko-KR",
            Self::FrFr => "fr-FR",
            Self::DeDe => "de-DE",
            Self::EsEs => "es-ES",
            Self::RuRu => "ru-RU",
            Self::PtBr => "pt-BR",
            Self::Custom(s) => s,
        }
    }
}

impl From<&str> for Locale {
    fn from(s: &str) -> Self {
        match s {
            "zh-CN" | "zh_CN" => Self::ZhCn,
            "zh-TW" | "zh_TW" => Self::ZhTw,
            "en-US" | "en_US" => Self::EnUs,
            "en-GB" | "en_GB" => Self::EnGb,
            "ja-JP" | "ja_JP" => Self::JaJp,
            "ko-KR" | "ko_KR" => Self::KoKr,
            "fr-FR" | "fr_FR" => Self::FrFr,
            "de-DE" | "de_DE" => Self::DeDe,
            "es-ES" | "es_ES" => Self::EsEs,
            "ru-RU" | "ru_RU" => Self::RuRu,
            "pt-BR" | "pt_BR" => Self::PtBr,
            _ => Self::Custom(s.to_string()),
        }
    }
}

impl From<String> for Locale {
    fn from(s: String) -> Self {
        Locale::from(s.as_str())
    }
}

impl From<Language> for Locale {
    fn from(lang: Language) -> Self {
        Locale::from(lang.as_str())
    }
}

/// Chrome only reports these buckets for `navigator.deviceMemory`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DeviceMemory {
    Gb0_25,
    Gb0_5,
    Gb1,
    Gb2,
    Gb4,
    Gb8,
    Gb16,
    Gb32,
}

impl DeviceMemory {
    pub fn as_f64(self) -> f64 {
        match self {
            Self::Gb0_25 => 0.25,
            Self::Gb0_5 => 0.5,
            Self::Gb1 => 1.0,
            Self::Gb2 => 2.0,
            Self::Gb4 => 4.0,
            Self::Gb8 => 8.0,
            Self::Gb16 => 16.0,
            Self::Gb32 => 32.0,
        }
    }
}

impl From<f64> for DeviceMemory {
    fn from(n: f64) -> Self {
        if n <= 0.25 {
            Self::Gb0_25
        } else if n <= 0.5 {
            Self::Gb0_5
        } else if n <= 1.0 {
            Self::Gb1
        } else if n <= 2.0 {
            Self::Gb2
        } else if n <= 4.0 {
            Self::Gb4
        } else if n <= 8.0 {
            Self::Gb8
        } else if n <= 16.0 {
            Self::Gb16
        } else {
            Self::Gb32
        }
    }
}

impl From<u32> for DeviceMemory {
    fn from(n: u32) -> Self {
        DeviceMemory::from(n as f64)
    }
}

/// `screen.width` / `height` (and matching avail size).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub width: u32,
    pub height: u32,
    pub avail_width: Option<u32>,
    pub avail_height: Option<u32>,
}

impl Screen {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            avail_width: Some(width),
            avail_height: Some(height.saturating_sub(40)),
        }
    }

    pub fn hd() -> Self {
        Self::new(1366, 768)
    }

    pub fn fhd() -> Self {
        Self::new(1920, 1080)
    }

    pub fn qhd() -> Self {
        Self::new(2560, 1440)
    }

    pub fn uhd() -> Self {
        Self::new(3840, 2160)
    }

    pub fn wxga() -> Self {
        Self::new(1280, 800)
    }

    #[cfg(feature = "fp-mac")]
    pub fn macbook_air_13() -> Self {
        Self::new(1440, 900)
    }

    #[cfg(feature = "fp-mac")]
    pub fn macbook_pro_14() -> Self {
        Self::new(1512, 982)
    }

    #[cfg(feature = "fp-mac")]
    pub fn macbook_pro_16() -> Self {
        Self::new(1728, 1117)
    }

    #[cfg(feature = "fp-mac")]
    pub fn macbook_air_13_m2() -> Self {
        Self::new(1470, 956)
    }
}

/// CSS viewport used by `window.innerWidth` / layout.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub device_scale_factor: Option<f64>,
}

impl Viewport {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            device_scale_factor: None,
        }
    }

    pub fn fhd() -> Self {
        Self {
            width: 1920,
            height: 969,
            device_scale_factor: Some(1.0),
        }
    }

    pub fn hd() -> Self {
        Self::new(1366, 657)
    }

    pub fn qhd() -> Self {
        Self::new(2560, 1329)
    }

    pub fn retina(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            device_scale_factor: Some(2.0),
        }
    }

    pub fn qhd_win() -> Self {
        Self {
            width: 2560,
            height: 1400,
            device_scale_factor: Some(1.0),
        }
    }

    pub fn uhd_win() -> Self {
        Self {
            width: 3840,
            height: 2070,
            device_scale_factor: Some(1.0),
        }
    }
}

/// Canvas 2D noise. `noise` is how many LSBs to stir; `seed` picks the pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub seed: Option<u64>,
    pub noise: Option<u32>,
}

impl Canvas {
    pub fn new(seed: u64, noise: u32) -> Self {
        Self {
            seed: Some(seed),
            noise: Some(noise),
        }
    }

    pub fn seed(seed: u64) -> Self {
        Self {
            seed: Some(seed),
            noise: None,
        }
    }

    pub fn quiet() -> Self {
        Self {
            seed: None,
            noise: Some(0),
        }
    }
}

/// `navigator.geolocation` overlay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geo {
    pub latitude: f64,
    pub longitude: f64,
    pub accuracy: f64,
}

impl Geo {
    pub fn new(latitude: f64, longitude: f64) -> Self {
        Self {
            latitude,
            longitude,
            accuracy: 20.0,
        }
    }

    pub fn shanghai() -> Self {
        Self::new(31.2304, 121.4737)
    }

    pub fn beijing() -> Self {
        Self::new(39.9042, 116.4074)
    }

    pub fn hong_kong() -> Self {
        Self::new(22.3193, 114.1694)
    }

    pub fn taipei() -> Self {
        Self::new(25.0330, 121.5654)
    }

    pub fn tokyo() -> Self {
        Self::new(35.6762, 139.6503)
    }

    pub fn seoul() -> Self {
        Self::new(37.5665, 126.9780)
    }

    pub fn singapore() -> Self {
        Self::new(1.3521, 103.8198)
    }

    pub fn london() -> Self {
        Self::new(51.5074, -0.1278)
    }

    pub fn new_york() -> Self {
        Self::new(40.7128, -74.0060)
    }

    pub fn los_angeles() -> Self {
        Self::new(34.0522, -118.2437)
    }
}

/// Typed fingerprint sent to the engine. Chain methods; unset fields are omitted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fingerprint {
    raw: Option<String>,
    preset: Option<Preset>,
    user_agent: Option<String>,
    ua_full_version: Option<String>,
    language: Option<Language>,
    languages: Option<Vec<Language>>,
    timezone: Option<Timezone>,
    locale: Option<Locale>,
    accept_language: Option<String>,
    hardware_concurrency: Option<u32>,
    device_memory: Option<f64>,
    max_touch_points: Option<u32>,
    connection_rtt: Option<u32>,
    connection_downlink: Option<f64>,
    webdriver: Option<bool>,
    screen: Option<Screen>,
    viewport: Option<Viewport>,
    webgl: Option<Webgl>,
    canvas: Option<Canvas>,
    geo: Option<Geo>,
    platform: Option<String>,
    architecture: Option<String>,
    outer_width: Option<u32>,
    outer_height: Option<u32>,
    screen_x: Option<u32>,
    screen_y: Option<u32>,
    brands: Option<Vec<(String, String)>>,
}

impl Fingerprint {
    pub fn new() -> Self {
        Self::default()
    }

    /// Raw engine JSON. No completion; use the typed builders when you can.
    pub fn json(json: impl Into<String>) -> Self {
        Self {
            raw: Some(json.into()),
            ..Self::default()
        }
    }

    pub fn preset(name: impl Into<Preset>) -> Self {
        Self {
            preset: Some(name.into()),
            ..Self::default()
        }
    }

    /// One consistent desktop: OS preset + GPU + cores + screen + `webdriver: false`.
    pub(crate) fn machine(
        preset: Preset,
        cores: u32,
        mem: u32,
        screen: Screen,
        viewport: Viewport,
        webgl: Webgl,
        arch: &'static str,
        platform: &'static str,
        canvas_id: &str,
    ) -> Self {
        Self::preset(preset)
            .platform(platform)
            .architecture(arch)
            .hardware_concurrency(cores)
            .device_memory(mem)
            .max_touch_points(0)
            .webdriver(false)
            .screen(screen)
            .viewport(viewport)
            .webgl(webgl)
            .canvas(Canvas::new(mix64(fnv64(canvas_id)), 2))
    }

    pub(crate) fn pick_random(pool: &[fn() -> Self], seed: u64) -> Self {
        let i = (mix64(seed) as usize) % pool.len();
        let mut fp = pool[i]();
        fp.canvas = Some(Canvas::new(mix64(seed ^ 0xC0FFEE), 2));
        fp
    }

    #[must_use]
    pub fn language(mut self, language: impl Into<Language>) -> Self {
        self.language = Some(language.into());
        self
    }

    #[must_use]
    pub fn languages<I, T>(mut self, languages: I) -> Self
    where
        I: IntoIterator<Item = T>,
        T: Into<Language>,
    {
        self.languages = Some(languages.into_iter().map(Into::into).collect());
        self
    }

    #[must_use]
    pub fn timezone(mut self, timezone: impl Into<Timezone>) -> Self {
        self.timezone = Some(timezone.into());
        self
    }

    #[must_use]
    pub fn locale(mut self, locale: impl Into<Locale>) -> Self {
        self.locale = Some(locale.into());
        self
    }

    #[must_use]
    pub fn accept_language(mut self, header: impl Into<String>) -> Self {
        self.accept_language = Some(header.into());
        self
    }

    /// `zh-CN` + `Asia/Shanghai` + matching `Accept-Language`.
    #[must_use]
    pub fn zh_cn(self) -> Self {
        self.language(Language::ZhCn)
            .languages([Language::ZhCn, Language::Zh])
            .locale(Locale::ZhCn)
            .timezone(Timezone::AsiaShanghai)
            .accept_language("zh-CN,zh;q=0.9")
    }

    #[must_use]
    pub fn zh_tw(self) -> Self {
        self.language(Language::ZhTw)
            .languages([Language::ZhTw, Language::Zh, Language::En])
            .locale(Locale::ZhTw)
            .timezone(Timezone::AsiaTaipei)
            .accept_language("zh-TW,zh;q=0.9,en;q=0.8")
    }

    #[must_use]
    pub fn en_us(self) -> Self {
        self.language(Language::EnUs)
            .languages([Language::EnUs, Language::En])
            .locale(Locale::EnUs)
            .timezone(Timezone::AmericaNewYork)
            .accept_language("en-US,en;q=0.9")
    }

    #[must_use]
    pub fn en_gb(self) -> Self {
        self.language(Language::EnGb)
            .languages([Language::EnGb, Language::En])
            .locale(Locale::EnGb)
            .timezone(Timezone::EuropeLondon)
            .accept_language("en-GB,en;q=0.9")
    }

    #[must_use]
    pub fn ja_jp(self) -> Self {
        self.language(Language::JaJp)
            .languages([Language::JaJp, Language::Ja, Language::En])
            .locale(Locale::JaJp)
            .timezone(Timezone::AsiaTokyo)
            .accept_language("ja-JP,ja;q=0.9,en;q=0.8")
    }

    #[must_use]
    pub fn ko_kr(self) -> Self {
        self.language(Language::KoKr)
            .languages([Language::KoKr, Language::Ko, Language::En])
            .locale(Locale::KoKr)
            .timezone(Timezone::AsiaSeoul)
            .accept_language("ko-KR,ko;q=0.9,en;q=0.8")
    }

    #[must_use]
    pub fn hardware_concurrency(mut self, n: u32) -> Self {
        self.hardware_concurrency = Some(n);
        self
    }

    #[must_use]
    pub fn device_memory(mut self, gb: impl Into<DeviceMemory>) -> Self {
        self.device_memory = Some(gb.into().as_f64());
        self
    }

    #[must_use]
    pub fn max_touch_points(mut self, n: u32) -> Self {
        self.max_touch_points = Some(n);
        self
    }

    /// Chrome's coarsened `navigator.connection` rtt (ms) and downlink (Mbps).
    pub fn connection(mut self, rtt_ms: u32, downlink_mbps: f64) -> Self {
        self.connection_rtt = Some(rtt_ms);
        self.connection_downlink = Some(downlink_mbps);
        self
    }

    #[must_use]
    pub fn webdriver(mut self, on: bool) -> Self {
        self.webdriver = Some(on);
        self
    }

    #[must_use]
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = Some(ua.into());
        self
    }

    #[must_use]
    pub fn ua_full_version(mut self, version: impl Into<String>) -> Self {
        self.ua_full_version = Some(version.into());
        self
    }

    /// Match one Chrome release: reduced UA, full version, and the GREASE
    /// brand list Chromium builds for that major.
    #[must_use]
    pub fn chrome_build(mut self, full: impl Into<String>) -> Self {
        let full = full.into();
        let major = full.split('.').next().unwrap_or("0");
        if let Ok(n) = major.parse::<usize>() {
            if n > 0 {
                self.brands = Some(chrome_brand_list(n, &full));
                let reduced = format!("{major}.0.0.0");
                if let Some(ua) = self.user_agent.as_mut() {
                    rewrite_chrome_token(ua, &reduced);
                }
            }
        }
        self.ua_full_version = Some(full);
        self
    }

    #[must_use]
    pub fn platform(mut self, platform: impl Into<String>) -> Self {
        self.platform = Some(platform.into());
        self
    }

    #[must_use]
    pub fn architecture(mut self, architecture: impl Into<String>) -> Self {
        self.architecture = Some(architecture.into());
        self
    }

    #[must_use]
    pub fn screen(mut self, screen: Screen) -> Self {
        self.screen = Some(screen);
        self
    }

    #[must_use]
    pub fn viewport(mut self, viewport: Viewport) -> Self {
        self.viewport = Some(viewport);
        self
    }

    /// `window.outerWidth` / `outerHeight`. Must contain the viewport.
    #[must_use]
    pub fn outer(mut self, width: u32, height: u32) -> Self {
        self.outer_width = Some(width);
        self.outer_height = Some(height);
        self
    }

    /// `window.screenX` / `screenY` (and `screenLeft` / `screenTop`).
    #[must_use]
    pub fn screen_position(mut self, x: u32, y: u32) -> Self {
        self.screen_x = Some(x);
        self.screen_y = Some(y);
        self
    }

    /// Maximized desktop window. The page sits under the toolbar, inside the
    /// work area, and `outer` stays on the screen. Overlay scrollbars do not
    /// take horizontal layout space, so `innerWidth` matches `outerWidth`.
    /// A fixed side inset is a large fraction of a 1080p work area and a small
    /// fraction of 4K; the postal edge accepts the latter and rejects the former.
    #[must_use]
    pub fn window_chrome(mut self) -> Self {
        let Some(screen) = self.screen else {
            return self;
        };
        let avail_w = screen.avail_width.unwrap_or(screen.width);
        let avail_h = screen
            .avail_height
            .unwrap_or(screen.height.saturating_sub(40));
        self.outer_width = Some(avail_w);
        self.outer_height = Some(avail_h);
        let dpr = self
            .viewport
            .and_then(|v| v.device_scale_factor)
            .or(Some(1.0));
        self.viewport = Some(Viewport {
            width: avail_w.max(320),
            height: avail_h.saturating_sub(87).max(240),
            device_scale_factor: dpr,
        });
        self
    }

    #[must_use]
    pub fn webgl(mut self, webgl: Webgl) -> Self {
        self.webgl = Some(webgl);
        self
    }

    #[must_use]
    /// One launch, one canvas seed. Hardware stays; the hashed pixels do not.
    pub fn unique(self) -> Self {
        self.canvas(Canvas::new(entropy(), 2))
    }

    pub fn canvas(mut self, canvas: Canvas) -> Self {
        self.canvas = Some(canvas);
        self
    }

    #[must_use]
    pub fn geolocation(mut self, geo: Geo) -> Self {
        self.geo = Some(geo);
        self
    }

    pub fn as_json(&self) -> String {
        if let Some(raw) = &self.raw {
            return raw.clone();
        }
        self.to_value().to_string()
    }

    fn to_value(&self) -> Value {
        let mut m = Map::new();
        if let Some(p) = &self.preset {
            m.insert("preset".into(), json!(p.as_str()));
        }
        if let Some(ua) = &self.user_agent {
            m.insert("userAgent".into(), json!(ua));
        }
        if let Some(v) = &self.ua_full_version {
            m.insert("uaFullVersion".into(), json!(v));
        }
        if let Some(p) = &self.platform {
            m.insert("platform".into(), json!(p));
        }
        if let Some(a) = &self.architecture {
            m.insert("architecture".into(), json!(a));
        }
        if let Some(l) = &self.language {
            m.insert("language".into(), json!(l.as_str()));
        }
        if let Some(ls) = &self.languages {
            m.insert(
                "languages".into(),
                json!(ls.iter().map(Language::as_str).collect::<Vec<_>>()),
            );
        }
        if let Some(tz) = &self.timezone {
            m.insert("timezone".into(), json!(tz.as_str()));
        }
        if let Some(loc) = &self.locale {
            m.insert("locale".into(), json!(loc.as_str()));
        }
        if let Some(al) = &self.accept_language {
            m.insert("acceptLanguage".into(), json!(al));
        }
        if let Some(n) = self.hardware_concurrency {
            m.insert("hardwareConcurrency".into(), json!(n));
        }
        if let Some(n) = self.device_memory {
            m.insert("deviceMemory".into(), json!(n));
        }
        if let Some(n) = self.max_touch_points {
            m.insert("maxTouchPoints".into(), json!(n));
        }
        if let Some(n) = self.connection_rtt {
            m.insert("connectionRtt".into(), json!(n));
        }
        if let Some(n) = self.connection_downlink {
            m.insert("connectionDownlink".into(), json!(n));
        }
        if let Some(v) = self.webdriver {
            m.insert("webdriver".into(), json!(v));
        }
        if let Some(s) = &self.screen {
            let mut screen = Map::new();
            screen.insert("width".into(), json!(s.width));
            screen.insert("height".into(), json!(s.height));
            if let Some(w) = s.avail_width {
                screen.insert("availWidth".into(), json!(w));
            }
            if let Some(h) = s.avail_height {
                screen.insert("availHeight".into(), json!(h));
            }
            m.insert("screen".into(), Value::Object(screen));
        }
        if let Some(v) = &self.viewport {
            let mut vp = Map::new();
            vp.insert("width".into(), json!(v.width));
            vp.insert("height".into(), json!(v.height));
            if let Some(dpr) = v.device_scale_factor {
                vp.insert("deviceScaleFactor".into(), json!(dpr));
            }
            m.insert("viewport".into(), Value::Object(vp));
        }
        if let Some(w) = self.outer_width {
            m.insert("outerWidth".into(), json!(w));
        }
        if let Some(h) = self.outer_height {
            m.insert("outerHeight".into(), json!(h));
        }
        if let Some(x) = self.screen_x {
            m.insert("screenX".into(), json!(x));
        }
        if let Some(y) = self.screen_y {
            m.insert("screenY".into(), json!(y));
        }
        if let Some(g) = &self.webgl {
            let mut w = Map::new();
            w.insert("vendor".into(), json!(g.vendor));
            w.insert("renderer".into(), json!(g.renderer));
            if let Some(ver) = &g.version {
                w.insert("version".into(), json!(ver));
            }
            m.insert("webgl".into(), Value::Object(w));
        }
        if let Some(c) = &self.canvas {
            let mut canvas = Map::new();
            if let Some(seed) = c.seed {
                canvas.insert("seed".into(), json!(seed));
            }
            if let Some(noise) = c.noise {
                canvas.insert("noise".into(), json!(noise));
            }
            if !canvas.is_empty() {
                m.insert("canvas".into(), Value::Object(canvas));
            }
        }
        if let Some(brands) = &self.brands {
            m.insert(
                "brands".into(),
                Value::Array(
                    brands
                        .iter()
                        .map(|(brand, version)| json!({ "brand": brand, "version": version }))
                        .collect(),
                ),
            );
        }
        if let Some(g) = &self.geo {
            m.insert(
                "geolocation".into(),
                json!({
                    "latitude": g.latitude,
                    "longitude": g.longitude,
                    "accuracy": g.accuracy,
                }),
            );
        }
        Value::Object(m)
    }
}

fn fnv64(s: &str) -> u64 {
    let mut h = 0xcbf29ce484222325_u64;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

pub(crate) fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58476d1ce4e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    x
}

/// Chromium `GenerateBrandVersionList` for one major. Brand versions stay
/// full; the engine shortens them for `navigator.userAgentData.brands`.
fn chrome_brand_list(major: usize, full: &str) -> Vec<(String, String)> {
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
    let grease = format!(
        "Not{}A{}Brand",
        CHARS[major % CHARS.len()],
        CHARS[(major + 1) % CHARS.len()]
    );
    let list = [
        (grease, format!("{}.0.0.0", VERSIONS[major % VERSIONS.len()])),
        ("Chromium".to_string(), full.to_string()),
        ("Google Chrome".to_string(), full.to_string()),
    ];
    let order = ORDERS[major % ORDERS.len()];
    let mut shuffled = vec![
        (String::new(), String::new()),
        (String::new(), String::new()),
        (String::new(), String::new()),
    ];
    for i in 0..3 {
        shuffled[order[i]] = list[i].clone();
    }
    shuffled
}

fn rewrite_chrome_token(ua: &mut String, reduced: &str) {
    let Some(start) = ua.find("Chrome/") else {
        return;
    };
    let ver = start + "Chrome/".len();
    let end = ua[ver..]
        .find(|c: char| c.is_whitespace())
        .map(|n| ver + n)
        .unwrap_or(ua.len());
    ua.replace_range(ver..end, reduced);
}

pub(crate) fn entropy() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1);
    mix64(nanos ^ (std::process::id() as u64).wrapping_shl(32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn val(fp: &Fingerprint) -> Value {
        serde_json::from_str(&fp.as_json()).unwrap()
    }

    fn renderer(fp: &Fingerprint) -> String {
        val(fp)["webgl"]["renderer"]
            .as_str()
            .unwrap_or("")
            .to_string()
    }

    #[test]
    fn custom_preset_escapes() {
        assert_eq!(
            Fingerprint::preset(r#"x"y"#).as_json(),
            r#"{"preset":"x\"y"}"#
        );
    }

    #[test]
    fn locale_chain() {
        let v = val(&Fingerprint::preset(Preset::ChromeWin).zh_cn());
        assert_eq!(v["language"], "zh-CN");
        assert_eq!(v["timezone"], "Asia/Shanghai");
        assert_eq!(v["acceptLanguage"], "zh-CN,zh;q=0.9");
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn chrome_win_is_complete_desktop() {
        let v = val(&Fingerprint::chrome_win());
        assert_eq!(v["preset"], "chrome-win");
        assert_eq!(v["platform"], "Win32");
        assert_eq!(v["architecture"], "x86");
        assert_eq!(v["webdriver"], false);
        assert_eq!(v["maxTouchPoints"], 0);
        assert!(v["webgl"]["renderer"].as_str().unwrap().contains("D3D11"));
        assert!(!v["webgl"]["renderer"].as_str().unwrap().contains("Apple"));
        assert!(!v["webgl"]["renderer"].as_str().unwrap().contains("Metal"));
        assert_eq!(Fingerprint::chrome_win(), Fingerprint::chrome_win_gtx1080());
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn chain_overrides_default_machine() {
        let many = val(&Fingerprint::chrome_win()
            .zh_cn()
            .device_memory(8)
            .screen(Screen::fhd())
            .viewport(Viewport::fhd())
            .webgl(Webgl::nvidia_gtx_1080())
            .canvas(Canvas::new(42, 2)));
        assert_eq!(many["language"], "zh-CN");
        assert_eq!(many["canvas"]["seed"], 42);
        assert!(many["webgl"]["renderer"].as_str().unwrap().contains("1080"));
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn win_machines_stay_on_d3d11() {
        let catalog = Fingerprint::chrome_win_catalog();
        assert_eq!(catalog.len(), 20);
        let mut gpus = std::collections::HashMap::<String, usize>::new();
        for fp in &catalog {
            let r = renderer(fp);
            let v = val(fp);
            assert_eq!(v["preset"], "chrome-win");
            assert_eq!(v["platform"], "Win32");
            assert!(r.contains("D3D11"), "{r}");
            assert!(!r.contains("Apple M"), "{r}");
            assert!(!r.contains("Metal"), "{r}");
            let ua = v["userAgent"].as_str().unwrap();
            let full = v["uaFullVersion"].as_str().unwrap();
            assert!(ua.contains("Windows NT 10.0"), "{ua}");
            assert!(!ua.contains("152.0.7547"), "{ua}");
            if r.contains("RTX 4070 (0x00002786)") {
                assert!(ua.contains("Chrome/155.0.0.0"), "{ua}");
                assert_eq!(full, "155.0.8059.84");
            } else {
                assert!(ua.contains("Chrome/153.0.0.0"), "{ua}");
                assert!(full.starts_with("153.0."), "{full}");
            }
            *gpus.entry(r).or_insert(0) += 1;
        }
        for (gpu, n) in gpus {
            if gpu.contains("RTX 4070 (0x00002786)") {
                assert_eq!(n, 2, "the measured 4070 is shared with the 1536 desk");
            } else {
                assert_eq!(n, 1, "duplicate gpu {gpu}");
            }
        }
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn rtx4070_is_the_measured_desktop() {
        let v = val(&Fingerprint::chrome_win_rtx4070());
        assert_eq!(v["uaFullVersion"], "155.0.8059.84");
        assert!(v["userAgent"].as_str().unwrap().contains("Chrome/155.0.0.0"));
        let brands = v["brands"].as_array().unwrap();
        assert_eq!(brands[0]["brand"], "Google Chrome");
        assert_eq!(brands[2]["brand"], "Not(A:Brand");
        assert_eq!(v["connectionRtt"], 150);
        assert_eq!(v["hardwareConcurrency"], 24);
        assert_eq!(v["deviceMemory"], 32.0);
        assert_eq!(v["maxTouchPoints"], 10);
        assert_eq!(v["screen"]["width"], 3440);
        assert_eq!(v["screen"]["height"], 1440);
        assert_eq!(v["screen"]["availWidth"], 3440);
        assert_eq!(v["screen"]["availHeight"], 1392);
        assert_eq!(v["viewport"]["width"], 1520);
        assert_eq!(v["viewport"]["height"], 769);
        assert_eq!(v["outerWidth"], 1536);
        assert_eq!(v["outerHeight"], 864);
        assert_eq!(v["screenX"], 10);
        assert_eq!(v["screenY"], 10);
        assert_eq!(v["canvas"]["seed"], 0);
        assert!(renderer(&Fingerprint::chrome_win_rtx4070()).contains("RTX 4070"));
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn chrome_build_155_matches_the_live_desktop() {
        let v = val(
            &Fingerprint::chrome_win_rtx4070()
                .zh_cn()
                .chrome_build("155.0.8059.84"),
        );
        let ua = v["userAgent"].as_str().unwrap();
        assert!(ua.contains("Chrome/155.0.0.0"), "{ua}");
        assert!(!ua.contains("Chrome/153"), "{ua}");
        assert_eq!(v["uaFullVersion"], "155.0.8059.84");
        let brands = v["brands"].as_array().unwrap();
        assert_eq!(brands[0]["brand"], "Google Chrome");
        assert_eq!(brands[0]["version"], "155.0.8059.84");
        assert_eq!(brands[1]["brand"], "Chromium");
        assert_eq!(brands[1]["version"], "155.0.8059.84");
        assert_eq!(brands[2]["brand"], "Not(A:Brand");
        assert_eq!(brands[2]["version"], "24.0.0.0");
        assert_eq!(v["hardwareConcurrency"], 24);
        assert_eq!(v["deviceMemory"], 32.0);
        assert_eq!(v["maxTouchPoints"], 10);
        assert_eq!(v["screen"]["width"], 3440);
        assert!(renderer(&Fingerprint::chrome_win_rtx4070()).contains("RTX 4070"));
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn win_presets_are_separate_machines() {
        let mut builds = std::collections::HashSet::new();
        let mut seeds = std::collections::HashSet::new();
        let mut capture = 0u32;
        for fp in Fingerprint::chrome_win_catalog() {
            let v = val(&fp);
            let full = v["uaFullVersion"].as_str().unwrap();
            let seed = v["canvas"]["seed"].as_u64().unwrap();
            let outer_w = v["outerWidth"].as_u64().unwrap();
            let outer_h = v["outerHeight"].as_u64().unwrap();
            let avail_w = v["screen"]["availWidth"].as_u64().unwrap();
            let avail_h = v["screen"]["availHeight"].as_u64().unwrap();
            let inner_w = v["viewport"]["width"].as_u64().unwrap();
            let inner_h = v["viewport"]["height"].as_u64().unwrap();
            if seed == 0 {
                capture += 1;
                assert_eq!(full, "155.0.8059.84");
                assert!(renderer(&fp).contains("RTX 4070 (0x00002786)"));
                assert_eq!(outer_w, 1536);
                assert_eq!(outer_h, 864);
                continue;
            }
            assert_ne!(full, "153.0.8010.54");
            assert!(builds.insert(full.to_string()), "duplicate build {full}");
            assert!(seeds.insert(seed), "duplicate canvas seed");
            assert_eq!(outer_w, avail_w);
            assert_eq!(outer_h, avail_h);
            assert_eq!(inner_w, outer_w);
            assert!(inner_h < outer_h);
        }
        assert_eq!(
            capture, 2,
            "only the measured 4070 and the 1536 desk keep canvas seed 0"
        );
        let laptop = val(&Fingerprint::chrome_win_laptop());
        assert_eq!(laptop["screen"]["width"], 1536);
        assert_eq!(laptop["screen"]["height"], 864);
        assert_eq!(laptop["deviceMemory"], 16.0);
        assert_eq!(laptop["viewport"]["deviceScaleFactor"], 1.25);
        let intel = val(&Fingerprint::chrome_win_intel());
        assert_eq!(intel["hardwareConcurrency"], 8);
        assert_eq!(intel["deviceMemory"], 8.0);
        assert_ne!(
            laptop["canvas"]["seed"].as_u64(),
            intel["canvas"]["seed"].as_u64()
        );
        let wide = val(&Fingerprint::chrome_win_rtx2060());
        assert_eq!(wide["screen"]["width"], 2560);
        assert_eq!(wide["screen"]["height"], 1080);
        let small = val(&Fingerprint::chrome_win_uhd620());
        assert_eq!(small["screen"]["width"], 1366);
        assert_eq!(small["screen"]["height"], 768);
        assert_eq!(small["hardwareConcurrency"], 4);
        let scaled = val(&Fingerprint::chrome_win_rtx4080());
        assert_eq!(scaled["screen"]["width"], 3072);
        assert_eq!(scaled["screen"]["height"], 1728);
        assert_eq!(scaled["viewport"]["deviceScaleFactor"], 1.25);
        let maximized = val(&Fingerprint::chrome_win_rtx3080());
        assert_eq!(maximized["screen"]["width"], 3440);
        assert_eq!(maximized["outerWidth"], 3440);
        assert_ne!(
            maximized["outerWidth"],
            val(&Fingerprint::chrome_win_rtx4070())["outerWidth"]
        );
        let desk = val(&Fingerprint::chrome_win_desk());
        assert_eq!(desk["screen"]["availHeight"], 864);
        assert_eq!(desk["outerHeight"], 864);
        assert_eq!(desk["maxTouchPoints"], 0);
    }

    #[cfg(feature = "fp-win")]
    #[test]
    fn win_random_seed_stable() {
        let a = Fingerprint::chrome_win_random_seed(7);
        let b = Fingerprint::chrome_win_random_seed(7);
        assert_eq!(a.as_json(), b.as_json());
        assert_ne!(
            Fingerprint::chrome_win_random_seed(7).as_json(),
            Fingerprint::chrome_win_random_seed(8).as_json()
        );
        assert_eq!(val(&Fingerprint::random_seed(99))["preset"], "chrome-win");
        assert!(!renderer(&Fingerprint::chrome_win_random_seed(1)).contains("Apple M"));
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200 {
            seen.insert(renderer(&Fingerprint::chrome_win_random_seed(seed)));
        }
        assert!(
            seen.len() >= 18,
            "200 seeds only reached {} of the 20 windows",
            seen.len()
        );
    }

    #[cfg(feature = "fp-mac")]
    #[test]
    fn string_or_enum_mac() {
        let a = Fingerprint::chrome_mac().timezone(Timezone::AsiaTokyo);
        let b = Fingerprint::chrome_mac().timezone("Asia/Tokyo");
        assert_eq!(a.as_json(), b.as_json());
    }

    #[cfg(feature = "fp-mac")]
    #[test]
    fn mac_machines_are_metal_only() {
        let catalog = Fingerprint::chrome_mac_catalog();
        assert_eq!(catalog.len(), 16);
        let mut fulls = std::collections::HashSet::new();
        let mut gpus = std::collections::HashSet::new();
        for fp in &catalog {
            let r = renderer(fp);
            let v = val(fp);
            assert_eq!(v["preset"], "chrome-mac");
            assert_eq!(v["platform"], "MacIntel");
            assert_eq!(v["webdriver"], false);
            assert_eq!(v["maxTouchPoints"], 0);
            assert!(r.contains("Metal"), "{r}");
            assert!(!r.contains("NVIDIA"), "{r}");
            assert!(!r.contains("D3D11"), "{r}");
            let ua = v["userAgent"].as_str().unwrap();
            assert!(ua.contains("Macintosh"), "{ua}");
            assert!(ua.contains("Chrome/153.0.0.0"), "{ua}");
            let full = v["uaFullVersion"].as_str().unwrap();
            assert!(full.starts_with("153.0.7692."), "{full}");
            assert!(fulls.insert(full.to_string()), "duplicate full {full}");
            assert!(gpus.insert(r), "duplicate gpu");
        }
        let intel = val(&Fingerprint::chrome_mac_intel());
        assert_eq!(intel["architecture"], "x86");
        assert_eq!(intel["screen"]["width"], 1440);
        let mini = val(&Fingerprint::chrome_mac_mini());
        assert_eq!(mini["architecture"], "x86");
        assert_eq!(mini["hardwareConcurrency"], 6);
        assert_eq!(mini["screen"]["width"], 1920);
        assert_eq!(mini["screen"]["height"], 1080);
        assert!(renderer(&Fingerprint::chrome_mac_mini()).contains("UHD Graphics 630"));
        let imac = val(&Fingerprint::chrome_mac_imac());
        assert_eq!(imac["architecture"], "x86");
        assert_eq!(imac["deviceMemory"], 16.0);
        assert_eq!(imac["screen"]["width"], 2560);
        assert_eq!(imac["viewport"]["deviceScaleFactor"], 2.0);
        assert!(renderer(&Fingerprint::chrome_mac_imac()).contains("Radeon Pro 5300"));
        let wide = val(&Fingerprint::chrome_mac_m4max());
        assert_eq!(wide["architecture"], "arm");
        assert_eq!(wide["hardwareConcurrency"], 16);
        assert_eq!(wide["deviceMemory"], 32.0);
        assert_eq!(wide["screen"]["width"], 1728);
        assert_eq!(wide["outerWidth"], 1728);
        assert_eq!(wide["outerHeight"], wide["screen"]["availHeight"]);
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200 {
            seen.insert(renderer(&Fingerprint::chrome_mac_random_seed(seed)));
        }
        assert!(
            seen.len() >= 14,
            "200 seeds only reached {} of the 16 macs",
            seen.len()
        );
    }

    #[cfg(feature = "fp-linux")]
    #[test]
    fn string_or_enum_linux() {
        let c = Fingerprint::preset(Preset::ChromeLinux).language(Language::ZhCn);
        let d = Fingerprint::preset("chrome-linux").language("zh-CN");
        assert_eq!(c.as_json(), d.as_json());
    }

    #[cfg(feature = "fp-linux")]
    #[test]
    fn linux_machines_are_opengl_only() {
        let mut fulls = std::collections::HashSet::new();
        for fp in [
            Fingerprint::chrome_linux_intel(),
            Fingerprint::chrome_linux_nvidia(),
            Fingerprint::chrome_linux_amd(),
        ] {
            let r = renderer(&fp);
            let v = val(&fp);
            assert_eq!(v["preset"], "chrome-linux");
            assert_eq!(v["platform"], "Linux x86_64");
            assert!(r.contains("OpenGL"), "{r}");
            assert!(!r.contains("D3D11"), "{r}");
            assert!(!r.contains("Apple"), "{r}");
            assert!(!r.contains("Metal"), "{r}");
            let ua = v["userAgent"].as_str().unwrap();
            assert!(ua.contains("X11; Linux x86_64"), "{ua}");
            assert!(ua.contains("Chrome/153.0.0.0"), "{ua}");
            let full = v["uaFullVersion"].as_str().unwrap();
            assert!(full.starts_with("153.0."), "{full}");
            assert!(fulls.insert(full.to_string()), "duplicate full {full}");
        }
        assert!(renderer(&Fingerprint::chrome_linux_nvidia()).contains("NVIDIA"));
        assert!(!renderer(&Fingerprint::chrome_linux_random_seed(1)).contains("Apple"));
    }
}
