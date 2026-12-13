//! Windows Chrome machines. Feature `fp-win` (crate default).
//! ANGLE + D3D11 only — no Metal, no Apple silicon.

use super::*;

impl Fingerprint {
    /// Default Windows desktop: Chrome + GTX 1080 + 1080p. Complete profile.
    pub fn chrome_win() -> Self {
        Self::chrome_win_gtx1080()
    }

    pub fn firefox_win() -> Self {
        Self::preset(Preset::FirefoxWin)
            .platform("Win32")
            .architecture("x86")
            .webdriver(false)
            .max_touch_points(0)
    }

    pub fn chrome_win_gtx1080() -> Self {
        Self::desktop_win(
            8,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::nvidia_gtx_1080(),
            "gtx1080",
            "153.0.8010.48",
        )
        .window_chrome()
    }

    pub fn chrome_win_rtx3060() -> Self {
        Self::desktop_win(
            12,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::nvidia_rtx_3060(),
            "rtx3060",
            "153.0.8010.59",
        )
        .window_chrome()
    }

    /// This desktop, measured from the local Chrome that passes traceless
    /// login: 3440×1440, 24 cores, 32 GB, a touch screen, and a 1536×864
    /// window. Chrome 155.0.8059.84, `4g` with rtt 150. Canvas seed 0 is
    /// that capture. Other presets keep their own seed.
    pub fn chrome_win_rtx4070() -> Self {
        Self::desktop_win(
            24,
            Screen {
                width: 3440,
                height: 1440,
                avail_width: Some(3440),
                avail_height: Some(1392),
            },
            Viewport {
                width: 1520,
                height: 769,
                device_scale_factor: Some(1.0),
            },
            Webgl::nvidia_rtx_4070(),
            "rtx4070",
            "155.0.8059.84",
        )
        .max_touch_points(10)
        .outer(1536, 864)
        .screen_position(10, 10)
        .canvas(Canvas::new(0, 0))
        .connection(150, 1.55)
        .chrome_build("155.0.8059.84")
    }

    /// The desktop Chrome that completed a query: screen and window are both
    /// 1536×864, no touch screen, 8 cores, 8 GB. The work area matches the
    /// screen, so the 864-tall window stays on it. Canvas bytes stay the capture.
    pub fn chrome_win_desk() -> Self {
        Self::desktop_win(
            8,
            Screen {
                width: 1536,
                height: 864,
                avail_width: Some(1536),
                avail_height: Some(864),
            },
            Viewport {
                width: 1520,
                height: 713,
                device_scale_factor: Some(1.0),
            },
            Webgl::nvidia_rtx_4070(),
            "desk",
            "155.0.8059.84",
        )
        .outer(1536, 864)
        .connection(100, 1.5)
        .canvas(Canvas::new(0, 0))
        .chrome_build("155.0.8059.84")
    }

    pub fn chrome_win_rtx4090() -> Self {
        Self::desktop_win(
            24,
            Screen::uhd(),
            Viewport::uhd_win(),
            Webgl::nvidia_rtx_4090(),
            "rtx4090",
            "153.0.8010.71",
        )
        .window_chrome()
    }

    pub fn chrome_win_amd() -> Self {
        Self::desktop_win(
            16,
            Screen::qhd(),
            Viewport::qhd_win(),
            Webgl::amd_rx_6800(),
            "rx6800",
            "153.0.8010.78",
        )
        .window_chrome()
    }

    pub fn chrome_win_intel() -> Self {
        Self::desktop_win(
            8,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::intel_uhd_630(),
            "uhd630",
            "153.0.8010.82",
        )
        .window_chrome()
    }

    /// 14-inch Iris Xe panel at 125%. The CSS screen is 1536×864.
    pub fn chrome_win_laptop() -> Self {
        Self::desktop_win(
            8,
            Screen::new(1536, 864),
            Viewport {
                width: 1280,
                height: 720,
                device_scale_factor: Some(1.25),
            },
            Webgl::intel_iris_xe(),
            "iris-xe",
            "153.0.8010.91",
        )
        .device_memory(16)
        .window_chrome()
    }

    /// 1680×1050 desktop with a 1660 SUPER. Twelve logical processors, 16 GB.
    pub fn chrome_win_gtx1660() -> Self {
        Self::desktop_win(
            12,
            Screen::new(1680, 1050),
            Viewport::fhd(),
            Webgl::nvidia_gtx_1660_super(),
            "gtx1660s",
            "153.0.8010.41",
        )
        .window_chrome()
    }

    /// 21:9 ultrawide. The CSS screen is 2560×1080.
    pub fn chrome_win_rtx2060() -> Self {
        Self::desktop_win(
            12,
            Screen::new(2560, 1080),
            Viewport::fhd(),
            Webgl::nvidia_rtx_2060(),
            "rtx2060",
            "153.0.8010.45",
        )
        .window_chrome()
    }

    /// 1920×1200 panel, eight cores, 16 GB.
    pub fn chrome_win_rtx3060ti() -> Self {
        Self::desktop_win(
            8,
            Screen::new(1920, 1200),
            Viewport::fhd(),
            Webgl::nvidia_rtx_3060_ti(),
            "rtx3060ti",
            "153.0.8010.52",
        )
        .device_memory(16)
        .window_chrome()
    }

    pub fn chrome_win_rtx3070() -> Self {
        Self::desktop_win(
            16,
            Screen::qhd(),
            Viewport::qhd_win(),
            Webgl::nvidia_rtx_3070(),
            "rtx3070",
            "153.0.8010.63",
        )
        .window_chrome()
    }

    /// Maximized 3440×1440. This is not the captured 4070 window.
    pub fn chrome_win_rtx3080() -> Self {
        Self::desktop_win(
            16,
            Screen {
                width: 3440,
                height: 1440,
                avail_width: Some(3440),
                avail_height: Some(1400),
            },
            Viewport::fhd(),
            Webgl::nvidia_rtx_3080(),
            "rtx3080",
            "153.0.8010.67",
        )
        .device_memory(32)
        .window_chrome()
    }

    /// 1600×900 desktop, eight cores, 16 GB.
    pub fn chrome_win_rtx4060() -> Self {
        Self::desktop_win(
            8,
            Screen::new(1600, 900),
            Viewport::hd(),
            Webgl::nvidia_rtx_4060(),
            "rtx4060",
            "153.0.8010.74",
        )
        .device_memory(16)
        .window_chrome()
    }

    /// 2560×1600 desktop, 24 cores, 32 GB.
    pub fn chrome_win_rtx4070ti() -> Self {
        Self::desktop_win(
            24,
            Screen::new(2560, 1600),
            Viewport::qhd_win(),
            Webgl::nvidia_rtx_4070_ti(),
            "rtx4070ti",
            "153.0.8010.76",
        )
        .window_chrome()
    }

    /// 4K panel at 125%. The CSS screen is 3072×1728.
    pub fn chrome_win_rtx4080() -> Self {
        Self::desktop_win(
            24,
            Screen::new(3072, 1728),
            Viewport {
                width: 1920,
                height: 1080,
                device_scale_factor: Some(1.25),
            },
            Webgl::nvidia_rtx_4080(),
            "rtx4080",
            "153.0.8010.80",
        )
        .window_chrome()
    }

    /// 1080p RX 6600, six cores, 16 GB.
    pub fn chrome_win_rx6600() -> Self {
        Self::desktop_win(
            6,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::amd_rx_6600(),
            "rx6600",
            "153.0.8010.85",
        )
        .device_memory(16)
        .window_chrome()
    }

    pub fn chrome_win_rx7800() -> Self {
        Self::desktop_win(
            16,
            Screen::qhd(),
            Viewport::qhd_win(),
            Webgl::amd_rx_7800(),
            "rx7800",
            "153.0.8010.88",
        )
        .device_memory(32)
        .window_chrome()
    }

    /// Small 1366×768 laptop with UHD 620. Four cores, 8 GB.
    pub fn chrome_win_uhd620() -> Self {
        Self::desktop_win(
            4,
            Screen::hd(),
            Viewport::hd(),
            Webgl::intel_uhd_620(),
            "uhd620",
            "153.0.8010.93",
        )
        .window_chrome()
    }

    /// Desktop iGPU. Sixteen cores, 32 GB, 1080p.
    pub fn chrome_win_uhd770() -> Self {
        Self::desktop_win(
            16,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::intel_uhd_770(),
            "uhd770",
            "153.0.8010.96",
        )
        .device_memory(32)
        .window_chrome()
    }

    fn windows_chrome_ua() -> String {
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36".into()
    }

    fn desktop_win(
        cores: u32,
        screen: Screen,
        viewport: Viewport,
        webgl: Webgl,
        id: &str,
        build: &str,
    ) -> Self {
        Self::machine(
            Preset::ChromeWin,
            cores,
            if cores >= 24 {
                32
            } else if cores >= 12 {
                16
            } else {
                8
            },
            screen,
            viewport,
            webgl,
            "x86",
            "Win32",
            id,
        )
        .user_agent(Self::windows_chrome_ua())
        .ua_full_version(build)
    }

    pub(crate) const WIN_MACHINES: &[fn() -> Self] = &[
        Self::chrome_win_gtx1080,
        Self::chrome_win_gtx1660,
        Self::chrome_win_rtx2060,
        Self::chrome_win_rtx3060,
        Self::chrome_win_rtx3060ti,
        Self::chrome_win_rtx3070,
        Self::chrome_win_rtx3080,
        Self::chrome_win_rtx4060,
        Self::chrome_win_rtx4070,
        Self::chrome_win_rtx4070ti,
        Self::chrome_win_rtx4080,
        Self::chrome_win_rtx4090,
        Self::chrome_win_rx6600,
        Self::chrome_win_amd,
        Self::chrome_win_rx7800,
        Self::chrome_win_uhd620,
        Self::chrome_win_intel,
        Self::chrome_win_uhd770,
        Self::chrome_win_laptop,
        Self::chrome_win_desk,
    ];

    /// The twenty Windows Chrome machines. Random selection draws from this list.
    pub fn chrome_win_catalog() -> Vec<Self> {
        Self::WIN_MACHINES.iter().map(|make| make()).collect()
    }

    pub fn chrome_win_random() -> Self {
        Self::pick_random(Self::WIN_MACHINES, entropy())
    }

    pub fn chrome_win_random_seed(seed: u64) -> Self {
        Self::pick_random(Self::WIN_MACHINES, seed)
    }

    /// Random Windows machine. Same platform as the crate default.
    pub fn random() -> Self {
        Self::chrome_win_random()
    }

    pub fn random_seed(seed: u64) -> Self {
        Self::chrome_win_random_seed(seed)
    }
}
