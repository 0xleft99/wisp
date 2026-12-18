use super::*;
use webrender_api::IdNamespace;

fn encoded(value: u8, alpha: bool) -> Arc<Vec<u8>> {
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, 256, 128);
        encoder.set_color(if alpha {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        });
        let mut writer = encoder.write_header().unwrap();
        let pixel = if alpha {
            vec![value, 73, 231, 121]
        } else {
            vec![value, 73, 231]
        };
        writer.write_image_data(&pixel.repeat(256 * 128)).unwrap();
    }
    Arc::new(data)
}

#[test]
fn png_rows_match_servo_and_alpha_falls_back() {
    let pool = RasterPool::default();
    for alpha in [false, true] {
        let src = encoded(19, alpha);
        let expected = pixels::load_from_memory(&src, CorsStatus::Safe).unwrap();
        assert_eq!(rgb_png(&src, CorsStatus::Safe).is_none(), alpha);
        let got = pool.decode(&src, CorsStatus::Safe, true).unwrap();
        assert_eq!(got.metadata, expected.metadata);
        if !alpha {
            assert!(!got.bytes.materialized());
            let copy = got.clone();
            assert_eq!(copy.bytes.identity(), got.bytes.identity());
            assert!(!copy.bytes.materialized());
            let _ = copy.as_snapshot();
            assert!(!copy.bytes.materialized());
        }
        assert_eq!(got.bytes.as_slice(), expected.bytes.as_slice());
        assert_eq!(got.is_opaque, expected.is_opaque);
        assert_eq!(got.first_frame().bytes, expected.first_frame().bytes);
    }
    let bad = Arc::new(encoded(0, false)[..32].to_vec());
    assert!(pool.decode(&bad, CorsStatus::Safe, true).is_none());
}

#[test]
fn no_sharing_across_scopes_or_content_and_no_strong_retention() {
    let pool = RasterPool::default();
    let src = encoded(91, false);
    let a = pool.decode(&src, CorsStatus::Safe, true).unwrap();
    let weak = Arc::downgrade(&a.bytes);
    for other in [
        pool.decode(&src, CorsStatus::Safe, false),
        pool.decode(&src, CorsStatus::Unsafe, true),
        RasterPool::default().decode(&src, CorsStatus::Safe, true),
        pool.decode(&encoded(92, false), CorsStatus::Safe, true),
    ] {
        assert!(!Arc::ptr_eq(&a.bytes, &other.unwrap().bytes));
    }
    drop(a);
    assert!(weak.upgrade().is_none());
    assert!(pool.decode(&src, CorsStatus::Safe, true).is_some());
    pool.clear();
    assert!(pool.slots.lock().unwrap().is_empty());
}

#[test]
fn single_flight_and_last_owner_deletion() {
    let pool = RasterPool::default();
    let src = encoded(91, false);
    let mut images = std::thread::scope(|scope| {
        let joins: Vec<_> = (0..8)
            .map(|_| scope.spawn(|| pool.decode(&src, CorsStatus::Safe, true).unwrap()))
            .collect();
        joins
            .into_iter()
            .map(|h| h.join().unwrap())
            .collect::<Vec<_>>()
    });
    assert_eq!(pool.rgb.load(Ordering::Relaxed), 1);
    assert_eq!(pool.hits.load(Ordering::Relaxed), 7);
    let mut registry = Textures::default();
    for (i, img) in images.iter_mut().enumerate() {
        let key = ImageKey::new(IdNamespace(1), i as u32);
        let prior = registry.alias(img, key);
        assert_eq!(prior.is_some(), i != 0);
        img.id = Some(prior.unwrap_or(key));
        assert_eq!(img.id, Some(ImageKey::new(IdNamespace(1), 0)));
    }
    let other = pool
        .decode(&encoded(73, false), CorsStatus::Safe, true)
        .unwrap();
    assert!(
        registry
            .alias(&other, ImageKey::new(IdNamespace(1), 100))
            .is_none()
    );
    for (i, img) in images.iter().rev().enumerate() {
        assert_eq!(registry.release(img), i == 7);
    }
    assert_eq!(registry.live.len(), 1);
}

#[test]
fn animated_frames_are_not_shared_or_rekeyed() {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, 128, 128);
        enc.set_color(png::ColorType::Rgb);
        enc.set_animated(2, 0).unwrap();
        let mut out = enc.write_header().unwrap();
        for color in [32, 95] {
            out.write_image_data(&vec![color; 128 * 128 * 3]).unwrap();
        }
    }
    let data = Arc::new(bytes);
    assert!(rgb_png(&data, CorsStatus::Safe).is_none());
    let pool = RasterPool::default();
    let a = pool.decode(&data, CorsStatus::Safe, true).unwrap();
    let b = pool.decode(&data, CorsStatus::Safe, true).unwrap();
    assert_eq!(a.frames.len(), 2);
    assert!(!Arc::ptr_eq(&a.bytes, &b.bytes));
    assert!(a.should_animate());
    assert_ne!(a.frame(0).unwrap().bytes, a.frame(1).unwrap().bytes);
    assert!(!immutable(&a));
}

#[test]
fn directory_is_bounded_even_during_decodes() {
    let pool = RasterPool::default();
    let _slots: Vec<_> = (0..100)
        .map(|i| pool.slot(&Arc::new(vec![i; MAX_SOURCE])))
        .collect();
    let entries = pool.slots.lock().unwrap();
    assert!(entries.len() <= MAX_ENTRIES);
    assert!(entries.iter().map(|e| e.encoded.capacity()).sum::<usize>() <= SOURCE_BUDGET);
}
