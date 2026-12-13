//! Linux Chrome machines. Feature `fp-linux`.
//! ANGLE + OpenGL/Mesa only — no D3D11, no Apple chips.

use super::*;

impl Fingerprint {
    /// Default Linux desktop: Intel Mesa + 1080p. Complete profile.
    pub fn chrome_linux() -> Self {
        Self::chrome_linux_intel()
    }

    pub fn chrome_linux_intel() -> Self {
        Self::desktop_linux(
            8,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::linux_intel_uhd_620(),
            "intel",
            "153.0.7692.110",
        )
    }

    pub fn chrome_linux_nvidia() -> Self {
        Self::desktop_linux(
            12,
            Screen::fhd(),
            Viewport::fhd(),
            Webgl::linux_nvidia_rtx_3060(),
            "nvidia",
            "153.0.7692.121",
        )
    }

    pub fn chrome_linux_amd() -> Self {
        Self::desktop_linux(
            16,
            Screen::qhd(),
            Viewport::qhd_win(),
            Webgl::linux_amd_rx_6800(),
            "amd",
            "153.0.7692.132",
        )
    }

    fn linux_chrome_ua() -> String {
        "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/153.0.0.0 Safari/537.36".into()
    }

    fn desktop_linux(
        cores: u32,
        screen: Screen,
        viewport: Viewport,
        webgl: Webgl,
        id: &str,
        build: &str,
    ) -> Self {
        Self::machine(
            Preset::ChromeLinux,
            cores,
            8,
            screen,
            viewport,
            webgl,
            "x86",
            "Linux x86_64",
            id,
        )
        .user_agent(Self::linux_chrome_ua())
        .ua_full_version(build)
    }

    pub(crate) const LINUX_MACHINES: &[fn() -> Self] = &[
        Self::chrome_linux_intel,
        Self::chrome_linux_nvidia,
        Self::chrome_linux_amd,
    ];

    pub fn chrome_linux_random() -> Self {
        Self::pick_random(Self::LINUX_MACHINES, entropy())
    }

    pub fn chrome_linux_random_seed(seed: u64) -> Self {
        Self::pick_random(Self::LINUX_MACHINES, seed)
    }
}
