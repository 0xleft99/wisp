//! Synthetic, deterministic inputs for the HTTP loopback fixture. No host probing.
use super::Fingerprint;
use crate::{Error, ErrorKind, Result};
use std::str::FromStr;

struct Fixture {
    name: &'static str,
    os: &'static str,
    platform: &'static str,
    architecture: &'static str,
    region: (&'static str, &'static str),
    viewport: (u32, u32, f32),
    mobile: bool,
    safari: bool,
}

impl Fixture {
    fn into_profile(self) -> Fingerprint {
        let (w, h, scale) = self.viewport;
        let (tag, zone) = self.region;
        let browser = if self.safari {
            "Safari/17.0"
        } else {
            "Chrome/120.0.0.0"
        };
        let suffix = if self.mobile { " Mobile" } else { "" };
        let ua = format!("WispFixture/1.0 ({}) {browser}{suffix}", self.os);
        let mut fp = Fingerprint::new()
            .preset(self.name)
            .user_agent(ua)
            .platform(self.platform)
            .architecture(self.architecture)
            .region(tag, zone)
            .vendor(if self.safari {
                "Apple Computer, Inc."
            } else {
                "Google Inc."
            })
            .hardware_concurrency(if self.mobile { 4 } else { 8 })
            .device_memory(if self.mobile { 4.0 } else { 8.0 })
            .max_touch_points(if self.mobile { 5 } else { 0 })
            .webdriver(true)
            .screen(w, h + 100)
            .available_screen(w, h + 80)
            .viewport(w, h)
            .outer_size(w, h + 64)
            .screen_position(0, 0)
            .dpr(scale);
        if !self.safari {
            fp = fp.ua_full_version("120.1.2.3");
        }
        fp
    }
}

impl Fingerprint {
    /// Synthetic Windows desktop fixture.
    pub fn windows() -> Self {
        Fixture {
            name: "windows-chrome",
            os: "Windows",
            platform: "Win32",
            architecture: "x86",
            region: ("zh-CN", "Asia/Shanghai"),
            viewport: (1280, 720, 1.0),
            mobile: false,
            safari: false,
        }
        .into_profile()
    }

    /// Synthetic macOS Chromium-family fixture.
    pub fn mac() -> Self {
        Fixture {
            name: "macos-chrome",
            os: "macOS",
            platform: "MacIntel",
            architecture: "arm",
            region: ("en-US", "America/Los_Angeles"),
            viewport: (1280, 800, 2.0),
            mobile: false,
            safari: false,
        }
        .into_profile()
    }

    /// Synthetic Linux desktop fixture.
    pub fn linux() -> Self {
        Fixture {
            name: "linux-chrome",
            os: "Linux",
            platform: "Linux x86_64",
            architecture: "x86",
            region: ("de-DE", "Europe/Berlin"),
            viewport: (1366, 768, 1.0),
            mobile: false,
            safari: false,
        }
        .into_profile()
    }

    /// Synthetic desktop Safari fixture. Does not switch the Servo engine.
    pub fn safari() -> Self {
        Fixture {
            name: "macos-safari",
            os: "macOS",
            platform: "MacIntel",
            architecture: "arm",
            region: ("fr-FR", "Europe/Paris"),
            viewport: (1152, 720, 2.0),
            mobile: false,
            safari: true,
        }
        .into_profile()
    }

    /// Synthetic iOS mobile Safari fixture.
    pub fn ios() -> Self {
        Fixture {
            name: "ios-safari",
            os: "iOS",
            platform: "iPhone",
            architecture: "arm",
            region: ("ja-JP", "Asia/Tokyo"),
            viewport: (390, 760, 3.0),
            mobile: true,
            safari: true,
        }
        .into_profile()
    }

    /// Synthetic Android mobile fixture.
    pub fn android() -> Self {
        Fixture {
            name: "android-chrome",
            os: "Android",
            platform: "Linux armv8l",
            architecture: "arm",
            region: ("zh-CN", "Asia/Shanghai"),
            viewport: (412, 800, 2.0),
            mobile: true,
            safari: false,
        }
        .into_profile()
    }
}

/// Resolve a CLI name explicitly. Deserializing a JSON preset field never expands it.
impl FromStr for Fingerprint {
    type Err = Error;
    fn from_str(name: &str) -> Result<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "windows" | "win" | "windows-chrome" => Ok(Self::windows()),
            "mac" | "macos" | "macos-chrome" => Ok(Self::mac()),
            "linux" | "linux-chrome" => Ok(Self::linux()),
            "safari" | "macos-safari" => Ok(Self::safari()),
            "ios" | "ios-safari" => Ok(Self::ios()),
            "android" | "android-chrome" => Ok(Self::android()),
            _ => Err(Error::new(
                ErrorKind::Invalid,
                "expected win, mac, linux, safari, ios or android",
            )),
        }
    }
}
