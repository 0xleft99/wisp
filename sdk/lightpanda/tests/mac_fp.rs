#![cfg(feature = "fp-mac")]
//! White-box check: each macOS profile is the machine the page actually reads.

use std::collections::HashMap;

use serde_json::Value;
use wisp::{Browser, ErrorKind, Fingerprint};

const READ_JS: &str = r#"(async function(){
  var ua = await navigator.userAgentData.getHighEntropyValues(["uaFullVersion"]);
  return {
    touch: navigator.maxTouchPoints,
    cores: navigator.hardwareConcurrency,
    mem: navigator.deviceMemory,
    sw: screen.width,
    sh: screen.height,
    aw: screen.availWidth,
    ah: screen.availHeight,
    dpr: window.devicePixelRatio,
    iw: window.innerWidth,
    ih: window.innerHeight,
    ow: window.outerWidth,
    oh: window.outerHeight,
    full: ua.uaFullVersion,
    ready: document.readyState
  };
})()"#;

#[test]
fn sixteen_macs_read_back_as_their_own_machines() {
    let catalog = Fingerprint::chrome_mac_catalog();
    assert_eq!(catalog.len(), 16);
    let mut canvas_owners: HashMap<String, Vec<u64>> = HashMap::new();
    let mut audio_owners: HashMap<String, Vec<u64>> = HashMap::new();

    for fp in catalog {
        let spec: Value = serde_json::from_str(&fp.as_json()).unwrap();
        let seed = spec["canvas"]["seed"].as_u64().unwrap();
        let mut page = match Browser::defaults().fingerprint(fp.zh_cn()).launch() {
            Ok(page) => page,
            Err(err) if engine_missing(&err) => return,
            Err(err) => panic!("{err}"),
        };
        page.open("about:blank").unwrap();
        let sample = page.fingerprint_sample().unwrap();
        let seen: Value = serde_json::from_str(&page.eval_json(READ_JS).unwrap()).unwrap();

        let gpu = spec["webgl"]["renderer"].as_str().unwrap();
        assert_eq!(sample.platform, "MacIntel", "{gpu}");
        assert_eq!(sample.renderer, gpu);
        assert!(
            sample.user_agent.contains("Macintosh"),
            "{}",
            sample.user_agent
        );
        assert!(
            sample.user_agent.contains("Chrome/153.0.0.0"),
            "{}",
            sample.user_agent
        );
        assert_eq!(seen["full"], spec["uaFullVersion"], "{gpu}");
        assert_eq!(seen["touch"], spec["maxTouchPoints"], "{gpu}");
        assert_eq!(seen["cores"], spec["hardwareConcurrency"], "{gpu}");
        assert_eq!(
            seen["mem"].as_f64().unwrap(),
            spec["deviceMemory"].as_f64().unwrap(),
            "{gpu}"
        );
        assert_eq!(seen["sw"], spec["screen"]["width"], "{gpu}");
        assert_eq!(seen["sh"], spec["screen"]["height"], "{gpu}");
        assert_eq!(seen["aw"], spec["screen"]["availWidth"], "{gpu}");
        assert_eq!(seen["ah"], spec["screen"]["availHeight"], "{gpu}");
        if spec.get("outerWidth").is_some() {
            assert_eq!(seen["iw"], spec["viewport"]["width"], "{gpu}");
            assert_eq!(seen["ih"], spec["viewport"]["height"], "{gpu}");
            assert_eq!(
                seen["ow"], spec["outerWidth"],
                "{gpu} ready={}",
                seen["ready"]
            );
            assert_eq!(seen["oh"], spec["outerHeight"], "{gpu}");
        }
        let dpr = spec["viewport"]["deviceScaleFactor"]
            .as_f64()
            .unwrap_or(1.0);
        assert_eq!(seen["dpr"].as_f64().unwrap(), dpr, "{gpu}");
        let tex = if gpu.contains("UHD Graphics") {
            8192
        } else if gpu.contains("Iris")
            || (gpu.contains("Apple M4") && !gpu.contains("M4 Pro") && !gpu.contains("M4 Max"))
        {
            16384
        } else {
            32768
        };
        assert_eq!(sample.max_texture_size, tex, "{gpu}");
        assert_ne!(sample.canvas_hash.len(), 0);
        canvas_owners
            .entry(sample.canvas_hash)
            .or_default()
            .push(seed);
        audio_owners
            .entry(sample.audio_hash)
            .or_default()
            .push(seed);
    }

    for seeds in canvas_owners.values().chain(audio_owners.values()) {
        assert_eq!(seeds.len(), 1, "shared hash among seeds {seeds:?}");
    }
}

fn engine_missing(err: &wisp::Error) -> bool {
    if err.kind != ErrorKind::Invalid {
        let message = err.message.to_ascii_lowercase();
        return message.contains("not linked")
            || message.contains("no native")
            || message.contains("windows");
    }
    false
}
