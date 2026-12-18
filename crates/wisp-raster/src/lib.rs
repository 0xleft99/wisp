//! Pipeline-local ownership for the Servo image cache. No global URL or pixel cache.
#![forbid(unsafe_code)]

use malloc_size_of::{MallocSizeOf, MallocSizeOfOps};
use pixels::{CorsStatus, ImageFrame, ImageMetadata, PixelFormat, RasterImage};
use std::collections::{HashMap, VecDeque};
use std::io::Cursor;
use std::sync::{
    Arc, Mutex, OnceLock, Weak,
    atomic::{AtomicUsize, Ordering},
};
use webrender_api::ImageKey;

const MAX_ENTRIES: usize = 64;
const SOURCE_BUDGET: usize = 1024 * 1024;
const MAX_SOURCE: usize = 128 * 1024;
const MIN_PIXELS_BYTES: usize = 64 * 1024;

fn raster(
    metadata: ImageMetadata,
    bytes: Arc<Vec<u8>>,
    cors_status: CorsStatus,
    is_opaque: bool,
) -> RasterImage {
    let frame = ImageFrame {
        delay: None,
        byte_range: 0..bytes.len(),
        width: metadata.width,
        height: metadata.height,
    };
    RasterImage {
        metadata,
        format: PixelFormat::RGBA8,
        id: None,
        cors_status,
        load_time: None,
        bytes,
        frames: vec![frame],
        is_opaque,
        loop_count: None,
    }
}

// Decode ordinary RGB8 PNGs one scanline at a time into the final RGBA allocation.
// Anything outside this lossless path stays on Servo's normal decoder.
fn rgb_png(data: &[u8], cors: CorsStatus) -> Option<RasterImage> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || data.get(24..26) != Some(&[8, 2]) {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_ignore_text_chunk(false);
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.interlaced
        || info.animation_control.is_some()
        || info.trns.is_some()
        || info.exif_metadata.is_some()
        || reader.output_color_type() != (png::ColorType::Rgb, png::BitDepth::Eight)
    {
        return None;
    }
    let (width, height) = (info.width, info.height);
    let len = pixels::compute_rgba8_byte_length_if_within_limit(width as usize, height as usize)?;
    if !(MIN_PIXELS_BYTES..=64 * 1024 * 1024).contains(&len) {
        return None;
    }
    let mut rgba = Vec::new();
    rgba.try_reserve_exact(len).ok()?;
    rgba.resize(len, 0);
    for dest in rgba.chunks_exact_mut(width as usize * 4) {
        let row = reader.next_row().ok()??;
        if row.data().len() != width as usize * 3 {
            return None;
        }
        for (output, &[r, g, b]) in dest
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(row.data().as_chunks::<3>().0)
        {
            *output = [r, g, b, 255];
        }
    }
    reader.finish().ok()?;
    Some(raster(
        ImageMetadata { width, height },
        Arc::new(rgba),
        cors,
        true,
    ))
}

fn immutable(img: &RasterImage) -> bool {
    img.cors_status == CorsStatus::Safe
        && img.format == PixelFormat::RGBA8
        && img.frames.len() == 1
        && img.loop_count.is_none()
        && img.frames[0].delay.is_none()
        && img.frames[0].byte_range == (0..img.bytes.len())
        && img.bytes.len() >= MIN_PIXELS_BYTES
}

struct Saved {
    data: Weak<Vec<u8>>,
    metadata: ImageMetadata,
    opaque: bool,
}
struct Entry {
    encoded: Arc<Vec<u8>>,
    decoded: OnceLock<Option<Saved>>,
}
#[derive(Default)]
pub struct RasterPool {
    slots: Mutex<VecDeque<Arc<Entry>>>,
    rgb: AtomicUsize,
    hits: AtomicUsize,
}
fn tracing() -> bool {
    std::env::var_os("WISP_PERF_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"))
}
impl Drop for RasterPool {
    fn drop(&mut self) {
        let hits = self.hits.load(Ordering::Relaxed);
        let rows = self.rgb.load(Ordering::Relaxed);
        if hits + rows > 0 && tracing() {
            eprintln!("WISP_RASTER streamed={rows} hits={hits}");
        }
    }
}
impl RasterPool {
    fn slot(&self, encoded: &Arc<Vec<u8>>) -> Arc<Entry> {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.retain(|e| match e.decoded.get() {
            None => true,
            Some(value) => value.as_ref().is_some_and(|s| s.data.strong_count() != 0),
        });
        // Compare every compressed byte, not just a checksum, URL or dimensions.
        if let Some(entry) = slots.iter().find(|e| e.encoded == *encoded) {
            return Arc::clone(entry);
        }
        let mut size =
            encoded.capacity() + slots.iter().map(|e| e.encoded.capacity()).sum::<usize>();
        while slots.len() >= MAX_ENTRIES || size > SOURCE_BUDGET {
            if let Some(old) = slots.pop_front() {
                size -= old.encoded.capacity();
            } else {
                break;
            }
        }
        let entry = Arc::new(Entry {
            encoded: Arc::clone(encoded),
            decoded: OnceLock::new(),
        });
        slots.push_back(entry.clone());
        entry
    }

    /// Call after transport completion only. A single pipeline owns this pool.
    /// Never serialize unrelated decodes under the directory lock.
    pub fn decode(
        &self,
        bytes: &Arc<Vec<u8>>,
        cors: CorsStatus,
        same_origin: bool,
    ) -> Option<RasterImage> {
        let decode = || {
            rgb_png(bytes, cors)
                .inspect(|_| {
                    self.rgb.fetch_add(1, Ordering::Relaxed);
                })
                .or_else(|| pixels::load_from_memory(bytes, cors))
        };
        if !same_origin || cors != CorsStatus::Safe || bytes.capacity() > MAX_SOURCE {
            return decode();
        }
        let slot = self.slot(bytes);
        let mut first = None;
        let prior = slot.decoded.get_or_init(|| {
            first = Some(decode());
            let image = first.as_ref()?.as_ref()?;
            immutable(image).then(|| Saved {
                data: Arc::downgrade(&image.bytes),
                metadata: image.metadata,
                opaque: image.is_opaque,
            })
        });
        if let Some(result) = first {
            return result;
        }
        if let Some(saved) = prior
            && let Some(data) = saved.data.upgrade()
        {
            self.hits.fetch_add(1, Ordering::Relaxed);
            return Some(raster(saved.metadata, data, cors, saved.opaque));
        }
        decode()
    }

    pub fn clear(&self) {
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}
impl MallocSizeOf for RasterPool {
    fn size_of(&self, _: &mut MallocSizeOfOps) -> usize {
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.capacity() * size_of::<Arc<Entry>>()
            + slots
                .iter()
                .map(|s| size_of::<Entry>() + s.encoded.capacity())
                .sum::<usize>()
    }
}

// Count cache registrations, not temporary Arc clones held by consumers or GL.
// The weak identity prevents allocator address reuse until the last eviction.
#[derive(Default)]
pub struct Textures {
    live: HashMap<usize, Binding>,
    registrations: usize,
    shared: usize,
}
impl Drop for Textures {
    fn drop(&mut self) {
        if self.registrations > 0 && tracing() {
            eprintln!(
                "WISP_TEXTURE uploads={} aliases={} live_at_clear={}",
                self.registrations,
                self.shared,
                self.live.len()
            );
        }
    }
}
struct Binding {
    bytes: Weak<Vec<u8>>,
    key: ImageKey,
    owners: usize,
}
impl Textures {
    /// Returns an existing key only for the very same immutable allocation.
    pub fn alias(&mut self, image: &RasterImage, fresh: ImageKey) -> Option<ImageKey> {
        if !immutable(image) || image.id.is_some() {
            return None;
        }
        let ptr = Arc::as_ptr(&image.bytes) as usize;
        if let Some(b) = self.live.get_mut(&ptr) {
            b.owners += 1;
            self.shared += 1;
            return Some(b.key);
        }
        self.registrations += 1;
        self.live.insert(
            ptr,
            Binding {
                bytes: Arc::downgrade(&image.bytes),
                key: fresh,
                owners: 1,
            },
        );
        None
    }

    /// Return true when the original DeleteImage must be sent.
    pub fn release(&mut self, image: &RasterImage) -> bool {
        let ptr = Arc::as_ptr(&image.bytes) as usize;
        if let Some(b) = self.live.get_mut(&ptr)
            && Some(b.key) == image.id
        {
            debug_assert_eq!(b.bytes.as_ptr(), Arc::as_ptr(&image.bytes));
            b.owners -= 1;
            if b.owners != 0 {
                return false;
            }
            self.live.remove(&ptr);
        }
        true
    }
}
impl MallocSizeOf for Textures {
    fn size_of(&self, _: &mut MallocSizeOfOps) -> usize {
        self.live.capacity() * size_of::<(usize, Binding)>()
    }
}

#[cfg(test)]
mod tests;
