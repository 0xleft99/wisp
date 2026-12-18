use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use webrender_api::{ExternalImageId, IdNamespace, ImageKey};

#[test]
fn every_pixel_of_a_dense_plane_survives_a_round_trip() {
    let (w, h) = (1024u32, 1024u32);
    let mut rgb = Vec::new();
    let mut rgba = Vec::new();
    let mut seed = 47_u32;
    for _ in 0..w * h {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let pixel = &seed.to_le_bytes()[..3];
        rgb.extend_from_slice(pixel);
        rgba.extend_from_slice(pixel);
        rgba.push(255);
    }
    let plane = Rows::from_rgb(w, h, &rgb).unwrap();
    assert_eq!(plane.size(), (1024, 1024));
    assert!(plane.storage_bytes() <= 3 * 1024 * 1024 + 4096);
    let b = Bytes::from_plane(plane);
    assert!(!b.materialized());
    let tmp = b.snapshot();
    assert_eq!(*tmp, rgba);
    let weak = Arc::downgrade(&tmp);
    drop(tmp);
    assert!(weak.upgrade().is_none());
    assert!(!b.materialized());
    assert_eq!(&b[..], rgba.as_slice());
    assert!(b.materialized());
}

#[test]
fn exact_runs_only_and_bounds() {
    let mut rows = Rows::new(512, 256).unwrap();
    assert!(rows.push(&[1, 2]).is_none());
    let mut expected = Vec::new();
    for y in 0..256 {
        let mut row = vec![7; 512 * 3];
        if y == 32 || y == 33 {
            row[127] = 8;
        }
        rows.push(&row).unwrap();
        for pixel in row.as_chunks::<3>().0 {
            expected.extend_from_slice(pixel);
            expected.push(255);
        }
    }
    assert!(rows.push(&vec![7; 512 * 3]).is_none());
    let plane = rows.finish().unwrap();
    assert_eq!(plane.rgb.len(), 512 * 3 * 3);
    assert_eq!(*plane.expanded(), expected);
    assert!(Rows::new(u32::MAX, u32::MAX).is_none());
    assert!(Rows::new(256, 256).unwrap().finish().is_none());
}

#[test]
fn uploads_survive_retirement_until_the_texture_fence() {
    let freed = Arc::new(AtomicUsize::new(0));
    let report = freed.clone();
    let mut map = Registry::new(move |_| {
        report.fetch_add(1, Ordering::Relaxed);
    });
    let mut scratch = map.scratch();
    let key = ImageKey::new(IdNamespace(1), 2);
    for i in 1..=3u64 {
        let id = ExternalImageId(i);
        let plane = Rows::from_rgb(256, 256, &vec![i as u8; 256 * 256 * 3]).unwrap();
        map.insert(key, id, plane);
        let fence = map.retire(key).unwrap();
        assert!(map.retire(key).is_none());
        let (bytes, size) = scratch.acquire(id).unwrap();
        assert_eq!(size, (256, 256));
        assert_eq!(bytes.len(), 256 * 256 * 4);
        assert_eq!(bytes[bytes.len() - 4..], [i as u8, i as u8, i as u8, 255]);
        scratch.release();
        if i == 3 {
            drop(fence);
            assert!(scratch.acquire(id).is_some());
        } else {
            fence.notify();
            assert!(scratch.acquire(id).is_none());
        }
    }
    assert_eq!(freed.load(Ordering::Relaxed), 2);
    drop(map);
    drop(scratch);
    assert_eq!(freed.load(Ordering::Relaxed), 3);
}
