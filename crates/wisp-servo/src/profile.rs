//! Immutable, process-local compatibility settings for controlled HTTP loopback tests.
use crate::Result;
use servo::{
    DeviceIntPoint, DeviceIntRect, DeviceIntSize, Preferences, ScreenGeometry, Servo,
    UserContentManager, UserScript,
};
use std::{rc::Rc, sync::Arc};
use wisp_core::{Config, Fingerprint, Viewport};
use wisp_navigation::FixtureHeaders;

pub(super) struct Fixture {
    pub headers: Arc<FixtureHeaders>,
    pub manager: Rc<UserContentManager>,
    pub viewport: Viewport,
    pub geometry: ScreenGeometry,
}

fn chrome(p: &Fingerprint) -> bool {
    p.preset
        .as_deref()
        .is_some_and(|s| s.to_ascii_lowercase().contains("chrom"))
        || chrome_version(p).is_some()
}
fn chrome_version(p: &Fingerprint) -> Option<&str> {
    p.user_agent
        .as_deref()?
        .split_ascii_whitespace()
        .find_map(|token| {
            token
                .strip_prefix("Chrome/")
                .or_else(|| token.strip_prefix("Chromium/"))
        })
}

fn hints(p: &Fingerprint) -> Result<Option<[String; 4]>> {
    if !chrome(p) {
        return Ok(None);
    }
    let version = p
        .ua_full_version
        .as_deref()
        .or_else(|| chrome_version(p))
        .ok_or("Chrome fixture requires a version")?;
    let major = version.split('.').next().unwrap_or_default();
    if version
        .split('.')
        .any(|v| v.parse::<u32>().is_err() || !v.bytes().all(|b| b.is_ascii_digit()))
        || chrome_version(p).is_some_and(|v| v.split('.').next() != Some(major))
    {
        return Err("invalid or inconsistent UA version".into());
    }
    let ua = p.user_agent.as_deref().unwrap_or_default();
    let platform = p.platform.as_deref().unwrap_or_default();
    let os = if ua.contains("Android") || platform.contains("Android") {
        "Android"
    } else if ua.contains("iPhone") || ua.contains("iPad") || platform.starts_with('i') {
        "iOS"
    } else if platform.starts_with("Win") || ua.contains("Windows") {
        "Windows"
    } else if platform.starts_with("Mac") || ua.contains("Macintosh") {
        "macOS"
    } else if platform.starts_with("Linux") || ua.contains("Linux") {
        "Linux"
    } else {
        ""
    };
    let brands = |v: &str| format!(r#""Chromium";v="{v}", "Google Chrome";v="{v}""#);
    Ok(Some([
        brands(major),
        if ua.contains("Mobile") { "?1" } else { "?0" }.into(),
        format!("\"{os}\""),
        brands(version),
    ]))
}

pub fn validate_profile(p: &Fingerprint, c: Config) -> Result<()> {
    for v in [
        &p.user_agent,
        &p.accept_language,
        &p.language,
        &p.locale,
        &p.ua_full_version,
    ]
    .into_iter()
    .flatten()
    .chain(p.languages.iter().flatten())
    {
        if v.trim().is_empty() || v.len() > 4096 || v.bytes().any(|b| !(32..127).contains(&b)) {
            return Err("invalid fixture header or locale".into());
        }
    }
    if let Some(list) = &p.languages
        && (list.is_empty() || p.language.as_ref().is_some_and(|l| list.first() != Some(l)))
    {
        return Err("languages must start with language".into());
    }
    if p.hardware_concurrency == Some(0)
        || p.device_memory.is_some_and(|x| !x.is_finite() || x <= 0.0)
        || p.connection_downlink
            .is_some_and(|x| !x.is_finite() || x < 0.0)
    {
        return Err("invalid device metrics".into());
    }
    if let Some(v) = &p.viewport {
        let d = v.device_scale_factor.unwrap_or(1.);
        if !(0.5..=8.).contains(&d)
            || [v.width.unwrap_or(c.width), v.height.unwrap_or(c.height)]
                .into_iter()
                .any(|n| n == 0 || n > 8192 || !(1.0..=8192.0).contains(&(n as f32 * d).round()))
        {
            return Err("invalid fixture viewport or scale".into());
        }
        if [v.screen_x, v.screen_y]
            .into_iter()
            .flatten()
            .any(|n| n.unsigned_abs() > 1_000_000)
            || [v.outer_width, v.outer_height]
                .into_iter()
                .flatten()
                .any(|n| n > 1_000_000)
        {
            return Err("fixture window geometry out of bounds".into());
        }
    }
    if let Some(s) = &p.screen
        && [s.width, s.height, s.avail_width, s.avail_height]
            .into_iter()
            .flatten()
            .any(|n| n > 1_000_000)
    {
        return Err("fixture screen geometry out of bounds".into());
    }
    hints(p)?;
    Ok(())
}

pub(super) fn preferences(p: &Fingerprint) -> Preferences {
    let mut prefs = Preferences::default();
    prefs.network_http_proxy_uri.clear();
    prefs.network_https_proxy_uri.clear();
    if let Some(ua) = &p.user_agent {
        prefs.user_agent.clone_from(ua);
    }
    if let Some(lang) = p
        .language
        .as_ref()
        .or_else(|| p.languages.as_ref()?.first())
    {
        prefs.intl_locale_override.clone_from(lang);
    }
    prefs
}

impl Fixture {
    pub fn new(servo: &Servo, p: &Fingerprint) -> Result<Self> {
        let manager = Rc::new(UserContentManager::new(servo));
        let mut fields = serde_json::to_value(p).map_err(|e| e.to_string())?;
        if chrome(p) && p.vendor.is_none() {
            fields["vendor"] = "Google Inc.".into();
        }
        if let Some(seed) = p.canvas.as_ref().and_then(|v| v.seed) {
            fields["canvas"]["seed"] = seed.to_string().into();
        }
        let media = if p.canvas.is_some() || p.webgl.is_some() {
            include_str!("media.js")
        } else {
            "null"
        };
        let script = format!("({})({fields}, {media})", include_str!("profile.js"));
        manager.add_script(Rc::new(UserScript::new(script, None)));
        let headers = Arc::new(FixtureHeaders {
            language: p.accept_language.clone(),
            hints: hints(p)?,
        });
        let viewport = p.viewport.clone().unwrap_or_default();
        let d = viewport.device_scale_factor.unwrap_or(1.);
        let pixels = |n: Option<u32>| (n.unwrap_or_default() as f32 * d).round() as i32;
        let offset = |n: Option<i32>| (n.unwrap_or_default() as f32 * d).round() as i32;
        let s = p.screen.clone().unwrap_or_default();
        let geometry = ScreenGeometry {
            size: DeviceIntSize::new(pixels(s.width), pixels(s.height)),
            available_size: DeviceIntSize::new(pixels(s.avail_width), pixels(s.avail_height)),
            window_rect: DeviceIntRect::from_origin_and_size(
                DeviceIntPoint::new(offset(viewport.screen_x), offset(viewport.screen_y)),
                DeviceIntSize::new(pixels(viewport.outer_width), pixels(viewport.outer_height)),
            ),
        };
        Ok(Self {
            headers,
            manager,
            viewport,
            geometry,
        })
    }
}
