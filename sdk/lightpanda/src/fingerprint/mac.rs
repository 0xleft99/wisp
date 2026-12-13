//! macOS Chrome machines. Feature `fp-mac`.
//! ANGLE Metal only — no NVIDIA, no D3D11.

use super::*;

impl Fingerprint {
    /// Default Mac: Apple M1 + 13" Air CSS size. Complete profile.
    pub fn chrome_mac() -> Self {
        Self::chrome_mac_m1()
    }

    pub fn firefox_mac() -> Self {
        Self::preset(Preset::FirefoxMac)
            .platform("MacIntel")
            .architecture("arm")
            .webdriver(false)
            .max_touch_points(0)
    }

    pub fn safari_mac() -> Self {
        Self::preset(Preset::SafariMac)
            .platform("MacIntel")
            .architecture("arm")
            .webdriver(false)
            .max_touch_points(0)
    }

    /// Intel MacBook. Metal Intel GPU, architecture `x86`.
    pub fn chrome_mac_intel() -> Self {
        Self::desktop_mac(
            8,
            Screen::macbook_air_13(),
            Viewport::retina(1440, 900),
            Webgl::mac_intel_iris_plus(),
            "x86",
            "mac-intel",
            "153.0.7692.40",
        )
    }

    pub fn chrome_mac_m1() -> Self {
        Self::apple(
            8,
            Screen::macbook_air_13(),
            Viewport::retina(1440, 900),
            Webgl::apple_m1(),
            "m1",
            "153.0.7692.51",
        )
    }

    pub fn chrome_mac_m2() -> Self {
        Self::apple(
            8,
            Screen::macbook_air_13_m2(),
            Viewport::retina(1470, 956),
            Webgl::apple_m2(),
            "m2",
            "153.0.7692.62",
        )
    }

    pub fn chrome_mac_m3() -> Self {
        Self::apple(
            8,
            Screen::macbook_pro_14(),
            Viewport::retina(1512, 982),
            Webgl::apple_m3(),
            "m3",
            "153.0.7692.73",
        )
    }

    pub fn chrome_mac_m4() -> Self {
        Self::apple(
            10,
            Screen::macbook_pro_14(),
            Viewport::retina(1512, 982),
            Webgl::apple_m4(),
            "m4",
            "153.0.7692.84",
        )
    }

    pub fn chrome_mac_m5() -> Self {
        Self::apple(
            10,
            Screen::macbook_pro_14(),
            Viewport::retina(1512, 982),
            Webgl::apple_m5(),
            "m5",
            "153.0.7692.95",
        )
    }

    /// 14" MacBook Pro. Ten CPU cores, 16 GB.
    pub fn chrome_mac_m1pro() -> Self {
        Self::pro(
            10,
            16,
            Screen::macbook_pro_14(),
            Webgl::apple_m1_pro(),
            "m1pro",
            "153.0.7692.48",
        )
    }

    /// 16" MacBook Pro. Ten CPU cores, 32 GB.
    pub fn chrome_mac_m1max() -> Self {
        Self::pro(
            10,
            32,
            Screen::macbook_pro_16(),
            Webgl::apple_m1_max(),
            "m1max",
            "153.0.7692.55",
        )
    }

    /// 14" MacBook Pro. Twelve CPU cores, 16 GB.
    pub fn chrome_mac_m2pro() -> Self {
        Self::pro(
            12,
            16,
            Screen::macbook_pro_14(),
            Webgl::apple_m2_pro(),
            "m2pro",
            "153.0.7692.66",
        )
    }

    /// 16" MacBook Pro. Twelve CPU cores, 32 GB.
    pub fn chrome_mac_m2max() -> Self {
        Self::pro(
            12,
            32,
            Screen::macbook_pro_16(),
            Webgl::apple_m2_max(),
            "m2max",
            "153.0.7692.70",
        )
    }

    /// 14" MacBook Pro. Twelve CPU cores, 16 GB.
    pub fn chrome_mac_m3pro() -> Self {
        Self::pro(
            12,
            16,
            Screen::macbook_pro_14(),
            Webgl::apple_m3_pro(),
            "m3pro",
            "153.0.7692.77",
        )
    }

    /// 16" MacBook Pro. Sixteen CPU cores, 32 GB.
    pub fn chrome_mac_m3max() -> Self {
        Self::pro(
            16,
            32,
            Screen::macbook_pro_16(),
            Webgl::apple_m3_max(),
            "m3max",
            "153.0.7692.81",
        )
    }

    /// 14" MacBook Pro. Fourteen CPU cores, 16 GB.
    pub fn chrome_mac_m4pro() -> Self {
        Self::pro(
            14,
            16,
            Screen::macbook_pro_14(),
            Webgl::apple_m4_pro(),
            "m4pro",
            "153.0.7692.88",
        )
    }

    /// 16" MacBook Pro. Sixteen CPU cores, 32 GB.
    pub fn chrome_mac_m4max() -> Self {
        Self::pro(
            16,
            32,
            Screen::macbook_pro_16(),
            Webgl::apple_m4_max(),
            "m4max",
            "153.0.7692.92",
        )
    }

    /// 2018 Mac mini on a 1080p display. Six cores, Intel UHD 630.
    pub fn chrome_mac_mini() -> Self {
        Self::desktop_mac(
            6,
            Screen::fhd(),
            Viewport::new(1920, 1080),
            Webgl::mac_intel_uhd_630(),
            "x86",
            "mac-mini",
            "153.0.7692.33",
        )
        .window_chrome()
    }

    /// 2020 27" iMac. Six cores, 16 GB, Radeon Pro 5300, 5K panel at 2x.
    pub fn chrome_mac_imac() -> Self {
        Self::desktop_mac(
            6,
            Screen::qhd(),
            Viewport::retina(2560, 1440),
            Webgl::mac_radeon_pro_5300(),
            "x86",
            "imac27",
            "153.0.7692.37",
        )
        .device_memory(16)
        .window_chrome()
    }

    fn mac_chrome_ua() -> String {
        "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36".into()
    }

    fn desktop_mac(
        cores: u32,
        screen: Screen,
        viewport: Viewport,
        webgl: Webgl,
        arch: &'static str,
        id: &str,
        build: &str,
    ) -> Self {
        Self::machine(
            Preset::ChromeMac,
            cores,
            8,
            screen,
            viewport,
            webgl,
            arch,
            "MacIntel",
            id,
        )
        .user_agent(Self::mac_chrome_ua())
        .ua_full_version(build)
    }

    fn apple(
        cores: u32,
        screen: Screen,
        viewport: Viewport,
        webgl: Webgl,
        id: &str,
        build: &str,
    ) -> Self {
        Self::desktop_mac(cores, screen, viewport, webgl, "arm", id, build)
    }

    fn pro(cores: u32, mem: u32, screen: Screen, webgl: Webgl, id: &str, build: &str) -> Self {
        Self::apple(
            cores,
            screen,
            Viewport::retina(screen.width, screen.height),
            webgl,
            id,
            build,
        )
        .device_memory(mem)
        .window_chrome()
    }

    pub(crate) const MAC_MACHINES: &[fn() -> Self] = &[
        Self::chrome_mac_intel,
        Self::chrome_mac_m1,
        Self::chrome_mac_m2,
        Self::chrome_mac_m3,
        Self::chrome_mac_m4,
        Self::chrome_mac_m5,
        Self::chrome_mac_m1pro,
        Self::chrome_mac_m1max,
        Self::chrome_mac_m2pro,
        Self::chrome_mac_m2max,
        Self::chrome_mac_m3pro,
        Self::chrome_mac_m3max,
        Self::chrome_mac_m4pro,
        Self::chrome_mac_m4max,
        Self::chrome_mac_mini,
        Self::chrome_mac_imac,
    ];

    /// The sixteen macOS Chrome machines. Random selection draws from this list.
    pub fn chrome_mac_catalog() -> Vec<Self> {
        Self::MAC_MACHINES.iter().map(|make| make()).collect()
    }

    pub fn chrome_mac_random() -> Self {
        Self::pick_random(Self::MAC_MACHINES, entropy())
    }

    pub fn chrome_mac_random_seed(seed: u64) -> Self {
        Self::pick_random(Self::MAC_MACHINES, seed)
    }
}
