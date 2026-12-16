//! Explicit data for controlled loopback compatibility fixtures. No host detection.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Fingerprint {
    pub preset: Option<String>,
    pub user_agent: Option<String>,
    pub ua_full_version: Option<String>,
    pub platform: Option<String>,
    pub architecture: Option<String>,
    pub language: Option<String>,
    pub languages: Option<Vec<String>>,
    pub timezone: Option<String>,
    pub locale: Option<String>,
    pub accept_language: Option<String>,
    pub vendor: Option<String>,
    pub hardware_concurrency: Option<u32>,
    pub device_memory: Option<f64>,
    pub max_touch_points: Option<u32>,
    pub connection_rtt: Option<u32>,
    pub connection_downlink: Option<f64>,
    pub webdriver: Option<bool>,
    pub screen: Option<Screen>,
    pub viewport: Option<Viewport>,
    pub webgl: Option<WebGl>,
    pub canvas: Option<Canvas>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Screen {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub avail_width: Option<u32>,
    pub avail_height: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Viewport {
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub device_scale_factor: Option<f32>,
    pub outer_width: Option<u32>,
    pub outer_height: Option<u32>,
    pub screen_x: Option<i32>,
    pub screen_y: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct WebGl {
    pub vendor: Option<String>,
    pub renderer: Option<String>,
    pub unmasked_vendor: Option<String>,
    pub unmasked_renderer: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Canvas {
    pub seed: Option<u64>,
}
