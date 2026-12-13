//! Live fingerprint read. Canvas, WebGL and the audio analyser only exist in
//! the page, so those calls stay in one script. Hashing and the struct the
//! example sees are Rust.

use crate::{Browser, Error, ErrorKind, Result};

/// Live fingerprint surface plus the prototype chains of the host objects
/// the current document actually has. The page is walked; nothing here is a
/// hand-copied site environment.
#[derive(Clone, Debug, PartialEq)]
pub struct FingerprintExport {
    pub values: serde_json::Value,
    pub prototypes: serde_json::Value,
    pub instances: serde_json::Value,
}

const EXPORT_JS: &str = include_str!("fp_export.js");

/// Values read back from the current document after a fingerprint is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FingerprintSample {
    pub user_agent: String,
    pub platform: String,
    pub renderer: String,
    pub max_texture_size: u32,
    pub max_texture_image_units: u32,
    pub fragment_high_precision: i32,
    pub fragment_medium_range_max: i32,
    /// FNV-1a of the 220×30 text canvas `toDataURL()`.
    pub canvas_hash: String,
    /// FNV-1a of 16 analyser bins from an unstarted `OfflineAudioContext`.
    pub audio_hash: String,
}

const SAMPLE_JS: &str = r#"(function(){
  var c = document.createElement("canvas");
  c.width = 220;
  c.height = 30;
  var ctx2d = c.getContext("2d");
  ctx2d.textBaseline = "top";
  ctx2d.font = "14px Arial";
  ctx2d.fillText("qimei", 2, 15);
  var gl = document.createElement("canvas").getContext("webgl");
  var dbg = gl.getExtension("WEBGL_debug_renderer_info");
  var prec = gl.getShaderPrecisionFormat(gl.FRAGMENT_SHADER, gl.HIGH_FLOAT);
  var med = gl.getShaderPrecisionFormat(gl.FRAGMENT_SHADER, gl.MEDIUM_FLOAT);
  var actx = new OfflineAudioContext(1, 32, 44100);
  var an = actx.createAnalyser();
  var bins = new Float32Array(16);
  an.getFloatFrequencyData(bins);
  return {
    ua: navigator.userAgent,
    platform: navigator.platform,
    renderer: String(gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL)),
    tex: gl.getParameter(gl.MAX_TEXTURE_SIZE),
    units: gl.getParameter(gl.MAX_TEXTURE_IMAGE_UNITS),
    highp: prec.precision,
    medium: med.rangeMax,
    png: c.toDataURL(),
    bins: Array.prototype.map.call(bins, String)
  };
})()"#;

impl Browser {
    /// Export the fingerprint values and prototype chains of the current document.
    pub fn export_fingerprint(&mut self) -> Result<FingerprintExport> {
        let v = self.eval_value(EXPORT_JS)?;
        Ok(FingerprintExport {
            values: v.get("values").cloned().unwrap_or(serde_json::Value::Null),
            prototypes: v
                .get("prototypes")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
            instances: v
                .get("instances")
                .cloned()
                .unwrap_or(serde_json::Value::Null),
        })
    }

    /// Read the fingerprint the current document actually exposes.
    pub fn fingerprint_sample(&mut self) -> Result<FingerprintSample> {
        let v = self.eval_value(SAMPLE_JS)?;
        Ok(FingerprintSample {
            user_agent: string_field(&v, "ua")?,
            platform: string_field(&v, "platform")?,
            renderer: string_field(&v, "renderer")?,
            max_texture_size: u32_field(&v, "tex")?,
            max_texture_image_units: u32_field(&v, "units")?,
            fragment_high_precision: i32_field(&v, "highp")?,
            fragment_medium_range_max: i32_field(&v, "medium")?,
            canvas_hash: fnv1a(&string_field(&v, "png")?),
            audio_hash: fnv1a(&join_bins(&v)?),
        })
    }
}

fn string_field(v: &serde_json::Value, key: &str) -> Result<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::to_string)
        .ok_or_else(|| missing(key))
}

fn u32_field(v: &serde_json::Value, key: &str) -> Result<u32> {
    v.get(key)
        .and_then(|x| x.as_u64())
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| missing(key))
}

fn i32_field(v: &serde_json::Value, key: &str) -> Result<i32> {
    v.get(key)
        .and_then(|x| x.as_i64())
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| missing(key))
}

fn join_bins(v: &serde_json::Value) -> Result<String> {
    let bins = v
        .get("bins")
        .and_then(|x| x.as_array())
        .ok_or_else(|| missing("bins"))?;
    let mut parts = Vec::with_capacity(bins.len());
    for bin in bins {
        let s = bin.as_str().ok_or_else(|| missing("bins"))?;
        parts.push(s);
    }
    Ok(parts.join(","))
}

/// One `navigator.userAgentData` brand, low-entropy or full version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UaBrand {
    pub brand: String,
    pub version: String,
}

/// `navigator.userAgentData`, including `getHighEntropyValues`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserAgentData {
    pub brands: Vec<UaBrand>,
    pub platform: String,
    pub mobile: bool,
    pub architecture: String,
    pub bitness: String,
    pub model: String,
    pub platform_version: String,
    pub ua_full_version: String,
    pub full_version_list: Vec<UaBrand>,
    pub wow64: bool,
    pub form_factors: Vec<String>,
}

/// Whether `for...of` can walk a page object.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IterState {
    pub iterable: bool,
    pub yielded: bool,
    pub error: String,
}

impl std::fmt::Display for IterState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.error.is_empty() {
            return write!(f, "err {}", self.error);
        }
        if !self.iterable {
            return write!(f, "missing");
        }
        if self.yielded {
            write!(f, "yield")
        } else {
            write!(f, "empty")
        }
    }
}

/// Iterability of the objects qimei and the login page walk with `for...of`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageIterators {
    pub fonts: IterState,
    pub plugins: IterState,
    pub mime_types: IterState,
    pub brands: IterState,
}

const UA_DATA_JS: &str = r#"(async function(){
  function brands(list) {
    return Array.prototype.map.call(list || [], function(b) {
      return { brand: String(b.brand || ""), version: String(b.version || "") };
    });
  }
  var u = navigator.userAgentData;
  if (!u || typeof u.getHighEntropyValues !== "function") return null;
  var high = await u.getHighEntropyValues([
    "uaFullVersion", "platformVersion", "architecture", "bitness", "fullVersionList"
  ]);
  var forms = high.formFactors || high.formFactor || [];
  return {
    brands: brands(u.brands),
    platform: String(u.platform || ""),
    mobile: !!u.mobile,
    architecture: String(high.architecture || ""),
    bitness: String(high.bitness || ""),
    model: String(high.model || ""),
    platformVersion: String(high.platformVersion || ""),
    uaFullVersion: String(high.uaFullVersion || ""),
    fullVersionList: brands(high.fullVersionList),
    wow64: !!high.wow64,
    formFactors: Array.prototype.map.call(forms, String)
  };
})()"#;

const ITER_JS: &str = r#"(function(){
  function state(v) {
    var iterable = false;
    try { iterable = !!(v && v[Symbol.iterator]); }
    catch (e) { return { iterable: false, yielded: false, error: String(e).slice(0, 80) }; }
    if (!iterable) return { iterable: false, yielded: false, error: "" };
    try {
      for (var _ of v) return { iterable: true, yielded: true, error: "" };
      return { iterable: true, yielded: false, error: "" };
    } catch (e) {
      return { iterable: true, yielded: false, error: String(e).slice(0, 80) };
    }
  }
  var data = navigator.userAgentData;
  return {
    fonts: state(document.fonts),
    plugins: state(navigator.plugins),
    mimes: state(navigator.mimeTypes),
    brands: state(data && data.brands)
  };
})()"#;

impl Browser {
    /// Read `navigator.userAgentData` and its high-entropy values.
    pub fn user_agent_data(&mut self) -> Result<UserAgentData> {
        let v = self.eval_value(UA_DATA_JS)?;
        if v.is_null() {
            return Err(missing("userAgentData"));
        }
        Ok(UserAgentData {
            brands: brand_list(&v, "brands")?,
            platform: string_field(&v, "platform")?,
            mobile: bool_field(&v, "mobile")?,
            architecture: string_field(&v, "architecture")?,
            bitness: string_field(&v, "bitness")?,
            model: string_field(&v, "model")?,
            platform_version: string_field(&v, "platformVersion")?,
            ua_full_version: string_field(&v, "uaFullVersion")?,
            full_version_list: brand_list(&v, "fullVersionList")?,
            wow64: bool_field(&v, "wow64")?,
            form_factors: string_list(&v, "formFactors")?,
        })
    }

    /// Walk `document.fonts`, plugins, mime types, and UA brands with `for...of`.
    pub fn page_iterators(&mut self) -> Result<PageIterators> {
        let v = self.eval_value(ITER_JS)?;
        Ok(PageIterators {
            fonts: iter_state(&v, "fonts")?,
            plugins: iter_state(&v, "plugins")?,
            mime_types: iter_state(&v, "mimes")?,
            brands: iter_state(&v, "brands")?,
        })
    }
}

fn brand_list(v: &serde_json::Value, key: &str) -> Result<Vec<UaBrand>> {
    let items = v
        .get(key)
        .and_then(|x| x.as_array())
        .ok_or_else(|| missing(key))?;
    let mut brands = Vec::with_capacity(items.len());
    for item in items {
        brands.push(UaBrand {
            brand: string_field(item, "brand")?,
            version: string_field(item, "version")?,
        });
    }
    Ok(brands)
}

fn string_list(v: &serde_json::Value, key: &str) -> Result<Vec<String>> {
    let items = v
        .get(key)
        .and_then(|x| x.as_array())
        .ok_or_else(|| missing(key))?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let s = item.as_str().ok_or_else(|| missing(key))?;
        out.push(s.to_string());
    }
    Ok(out)
}

fn bool_field(v: &serde_json::Value, key: &str) -> Result<bool> {
    v.get(key)
        .and_then(|x| x.as_bool())
        .ok_or_else(|| missing(key))
}

fn iter_state(v: &serde_json::Value, key: &str) -> Result<IterState> {
    let item = v.get(key).ok_or_else(|| missing(key))?;
    Ok(IterState {
        iterable: bool_field(item, "iterable")?,
        yielded: bool_field(item, "yielded")?,
        error: string_field(item, "error")?,
    })
}

fn missing(key: &str) -> Error {
    Error {
        kind: ErrorKind::Eval,
        message: format!("fingerprint sample missing {key}"),
    }
}

/// FNV-1a 32-bit, same digest the old probe printed (`>>> 0` then hex).
fn fnv1a(text: &str) -> String {
    let mut hash: u32 = 2_166_136_261;
    for unit in text.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    format!("{hash:x}")
}

#[cfg(test)]
mod tests {
    use super::fnv1a;

    #[test]
    fn fnv_matches_the_page_hash() {
        assert_eq!(fnv1a("qimei"), "47445230");
    }
}
