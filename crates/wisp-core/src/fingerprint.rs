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

mod presets;

use crate::{Error, ErrorKind, Result};
use serde_json::Value;
use std::path::Path;

macro_rules! strings {
    ($($field:ident),+ $(,)?) => {
        $(pub fn $field(mut self, value:impl Into<String>)->Self {
            self.$field=Some(value.into());
            self
        })+
    }
}
macro_rules! numbers {
    ($($field:ident:$ty:ty),+ $(,)?)=>{
        $(pub fn $field(mut self, value:$ty)->Self {
            self.$field=Some(value);
            self
        })+
    }
}
macro_rules! nested {
    ($($name:ident: $group:ident.$field:ident => $ty:ty),+ $(,)?)=>{
        $(pub fn $name(mut self,value:$ty)->Self{
            self.$group.get_or_insert_default().$field=Some(value);
            self
        })+
    }
}
macro_rules! gl_fields {
    ($($name:ident:$field:ident),+ $(,)?)=>{
        $(pub fn $name(mut self,value:impl Into<String>)->Self{
            self.webgl.get_or_insert_default().$field=Some(value.into());
            self
        })+
    }
}

impl Fingerprint {
    /// Empty opt-in profile. Omitting BrowserBuilder::fingerprint entirely keeps normal browsing.
    pub fn new() -> Self {
        Self::default()
    }

    strings!(
        preset,
        user_agent,
        ua_full_version,
        platform,
        architecture,
        language,
        timezone,
        locale,
        accept_language,
        vendor
    );
    numbers!(hardware_concurrency:u32,device_memory:f64,max_touch_points:u32,connection_rtt:u32,connection_downlink:f64,webdriver:bool);
    nested!(
        screen_width:screen.width=>u32,screen_height:screen.height=>u32,
        available_width:screen.avail_width=>u32,available_height:screen.avail_height=>u32,
        viewport_width:viewport.width=>u32,viewport_height:viewport.height=>u32,
        outer_width:viewport.outer_width=>u32,outer_height:viewport.outer_height=>u32,
        screen_x:viewport.screen_x=>i32,screen_y:viewport.screen_y=>i32,
        dpr:viewport.device_scale_factor=>f32,canvas_seed:canvas.seed=>u64
    );
    gl_fields!(webgl_vendor:vendor,webgl_renderer:renderer,
        webgl_unmasked_vendor:unmasked_vendor,webgl_unmasked_renderer:unmasked_renderer);

    /// Replace just the ordered list. The first item must match language at launch.
    pub fn languages(mut self, values: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        self.languages = Some(values.into_iter().map(|v| v.as_ref().to_owned()).collect());
        self
    }

    /// Set the five related language/Intl values together. A bare language has no fallback.
    pub fn region(self, tag: &str, zone: &str) -> Self {
        let fp = self.language(tag).locale(tag).timezone(zone);
        match tag.split_once('-') {
            Some((base, _)) => fp
                .languages([tag, base])
                .accept_language(format!("{tag},{base};q=0.8")),
            None => fp.languages([tag]).accept_language(tag),
        }
    }
    pub fn screen(self, width: u32, height: u32) -> Self {
        self.screen_width(width).screen_height(height)
    }
    pub fn available_screen(self, width: u32, height: u32) -> Self {
        self.available_width(width).available_height(height)
    }
    pub fn viewport(self, width: u32, height: u32) -> Self {
        self.viewport_width(width).viewport_height(height)
    }
    pub fn outer_size(self, width: u32, height: u32) -> Self {
        self.outer_width(width).outer_height(height)
    }
    pub fn screen_position(self, x: i32, y: i32) -> Self {
        self.screen_x(x).screen_y(y)
    }

    /// Parse the existing camelCase structure, not a named preset.
    pub fn from_json(data: impl AsRef<str>) -> Result<Self> {
        let raw = data.as_ref();
        if !raw.trim_start().starts_with('{') {
            return Err(invalid("profile must be a JSON object"));
        }
        serde_json::from_str(raw).map_err(invalid)
    }

    /// Read a caller-selected local UTF-8 file. Not needed for built-in fixtures.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_json(std::fs::read_to_string(path).map_err(invalid)?)
    }

    // serde_json converts non-finite floats to null. Never silently clear an override.
    fn serializable(&self) -> Result<()> {
        if self.device_memory.is_some_and(|v| !v.is_finite())
            || self.connection_downlink.is_some_and(|v| !v.is_finite())
            || self
                .viewport
                .as_ref()
                .and_then(|v| v.device_scale_factor)
                .is_some_and(|v| !v.is_finite())
        {
            return Err(invalid("profile contains a non-finite number"));
        }
        Ok(())
    }
    pub fn to_json(&self) -> Result<String> {
        self.serializable()?;
        serde_json::to_string(self).map_err(invalid)
    }

    /// Merge nested keys, replace arrays and scalars, clear optional values with null.
    /// Validation involving multiple fields is deferred until engine startup.
    pub fn apply(self, patch: Value) -> Result<Self> {
        if !patch.is_object() {
            return Err(invalid("profile patch must be a JSON object"));
        }
        self.serializable()?;
        let mut data = serde_json::to_value(self).map_err(invalid)?;
        merge(&mut data, patch);
        serde_json::from_value(data).map_err(invalid)
    }
}

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::new(ErrorKind::Invalid, e.to_string())
}

fn merge(base: &mut Value, patch: Value) {
    match (base, patch) {
        (Value::Object(fields), Value::Object(updates)) => {
            for (name, value) in updates {
                merge(fields.entry(name).or_insert(Value::Null), value);
            }
        }
        (slot, value) => *slot = value,
    }
}
