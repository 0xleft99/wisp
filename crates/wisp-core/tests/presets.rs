//! The old catalog files are immutable compatibility inputs, not shipped runtime configuration.
use serde_json::{Value, json};
use std::path::Path;
use wisp_core::{ErrorKind, Fingerprint, Result, Viewport};

#[test]
fn builtins_match_all_legacy_profiles() -> Result<()> {
    for (name, fp) in [
        ("win", Fingerprint::windows()),
        ("mac", Fingerprint::mac()),
        ("linux", Fingerprint::linux()),
        ("safari", Fingerprint::safari()),
        ("ios", Fingerprint::ios()),
        ("android", Fingerprint::android()),
    ] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/catalog")
            .join(format!("{name}.json"));
        let old: Fingerprint = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(fp, old, "{name}: defaults changed");
        assert_eq!(Fingerprint::from_file(path)?, old);
        assert_eq!(name.parse::<Fingerprint>()?, fp);
        assert_eq!(fp.preset.as_ref().unwrap().parse::<Fingerprint>()?, fp);
        assert_eq!(Fingerprint::from_json(fp.to_json()?)?, fp);
    }
    assert_eq!("windows".parse::<Fingerprint>()?, Fingerprint::windows());
    assert_eq!("macOS".parse::<Fingerprint>()?, Fingerprint::mac());
    assert_eq!(
        "unknown".parse::<Fingerprint>().unwrap_err().kind,
        ErrorKind::Invalid
    );
    Ok(())
}

#[test]
fn single_field_overrides_do_not_reset_siblings() {
    let base = Fingerprint::ios();
    let assert_change = |fp: Fingerprint, path: &str, value: Value| {
        let mut expected = serde_json::to_value(&base).unwrap();
        *expected.pointer_mut(path).unwrap() = value;
        assert_eq!(serde_json::to_value(fp).unwrap(), expected, "{path}");
    };
    macro_rules! change {
        ($method:ident, $path:literal, $value:expr) => {
            assert_change(base.clone().$method($value), $path, json!($value));
        };
    }
    change!(preset, "/preset", "custom");
    change!(user_agent, "/userAgent", "TestFixture/2");
    change!(ua_full_version, "/uaFullVersion", "1.2.3.4");
    change!(platform, "/platform", "Test");
    change!(architecture, "/architecture", "custom");
    change!(language, "/language", "it-IT");
    change!(languages, "/languages", ["ja-JP", "en"]);
    change!(locale, "/locale", "it-IT");
    change!(timezone, "/timezone", "UTC");
    change!(accept_language, "/acceptLanguage", "ja-JP");
    change!(vendor, "/vendor", "Test");
    change!(hardware_concurrency, "/hardwareConcurrency", 12);
    change!(device_memory, "/deviceMemory", 6.5);
    change!(max_touch_points, "/maxTouchPoints", 3);
    change!(connection_rtt, "/connectionRtt", 10);
    change!(connection_downlink, "/connectionDownlink", 6.25);
    change!(webdriver, "/webdriver", false);
    change!(screen_width, "/screen/width", 888);
    change!(screen_height, "/screen/height", 889);
    change!(available_width, "/screen/availWidth", 420);
    change!(available_height, "/screen/availHeight", 800);
    change!(viewport_width, "/viewport/width", 393);
    change!(viewport_height, "/viewport/height", 850);
    change!(outer_width, "/viewport/outerWidth", 430);
    change!(outer_height, "/viewport/outerHeight", 845);
    change!(screen_x, "/viewport/screenX", -3);
    change!(screen_y, "/viewport/screenY", 5);
    change!(dpr, "/viewport/deviceScaleFactor", 1.5);
    assert_eq!(base, Fingerprint::ios());
    assert_eq!(
        Fingerprint::new().viewport_width(10),
        Fingerprint {
            viewport: Some(Viewport {
                width: Some(10),
                ..Default::default()
            }),
            ..Default::default()
        }
    );
}

#[test]
fn region_and_grouped_overrides_are_ordered() -> Result<()> {
    let original = Fingerprint::mac();
    let localized = original.clone().region("zh-CN", "Asia/Shanghai");
    assert_eq!(
        localized,
        original.clone().apply(json!({
            "language":"zh-CN","languages":["zh-CN","zh"],"locale":"zh-CN",
            "timezone":"Asia/Shanghai","acceptLanguage":"zh-CN,zh;q=0.8"
        }))?
    );
    let plain = localized.region("fr", "Europe/Paris").timezone("UTC");
    assert_eq!(plain.languages, Some(vec!["fr".into()]));
    assert_eq!(plain.accept_language.as_deref(), Some("fr"));
    assert_eq!(plain.timezone.as_deref(), Some("UTC"));
    let grouped = original
        .clone()
        .screen(1800, 1100)
        .available_screen(1700, 1060)
        .screen_position(-2, 3)
        .outer_size(1520, 960)
        .viewport(1500, 900)
        .viewport_width(1440);
    assert_eq!(grouped,original.apply(json!({
        "screen":{"width":1800,"height":1100,"availWidth":1700,"availHeight":1060},
        "viewport":{"width":1440,"height":900,"outerWidth":1520,"outerHeight":960,"screenX":-2,"screenY":3}
    }))?);
    Ok(())
}

#[test]
fn patch_is_recursive_arrays_replace_and_null_clears() -> Result<()> {
    let base = Fingerprint::android()
        .canvas_seed(u64::MAX)
        .webgl_vendor("Fixture")
        .webgl_renderer("A")
        .webgl_unmasked_vendor("B")
        .webgl_unmasked_renderer("C");
    let next = base.clone().apply(json!({
        "viewport":{"width":400},"webgl":{"renderer":"Z"},"languages":["zh-CN"],"canvas":null
    }))?;
    let mut expected = base
        .clone()
        .viewport_width(400)
        .webgl_renderer("Z")
        .languages(["zh-CN"]);
    expected.canvas = None;
    assert_eq!(next, expected);
    assert_eq!(Fingerprint::from_json(base.to_json()?)?, base);
    assert_eq!(
        Fingerprint::new().apply(json!({"screen":{"width":800}}))?,
        Fingerprint::new().screen_width(800)
    );
    assert_eq!(
        Fingerprint::from_json(r#"{"preset":"ios-safari"}"#)?,
        Fingerprint::new().preset("ios-safari")
    );
    Ok(())
}

#[test]
fn malformed_inputs_fail_instead_of_resetting_values() {
    for patch in [
        json!(null),
        json!([]),
        json!({"viewport":{"width":-1}}),
        json!({"screen":{"typo":10}}),
        json!({"deviceMemory":"4"}),
        json!({"unsupported":null}),
    ] {
        assert_eq!(
            Fingerprint::windows().apply(patch).unwrap_err().kind,
            ErrorKind::Invalid
        );
    }
    for input in ["not json", "[]", r#"{"foo":"unknown"}"#] {
        assert_eq!(
            Fingerprint::from_json(input).unwrap_err().kind,
            ErrorKind::Invalid
        );
    }
    assert!(
        Fingerprint::from_file(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-such-file")
        )
        .is_err()
    );
    assert!(Fingerprint::new().dpr(f32::NAN).to_json().is_err());
    assert!(
        Fingerprint::new()
            .device_memory(f64::INFINITY)
            .apply(json!({}))
            .is_err()
    );
}
