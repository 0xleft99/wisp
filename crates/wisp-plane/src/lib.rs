//! Lossless storage for immutable opaque images, shared by Servo and its painter.
#![forbid(unsafe_code)]

mod upload;
pub use upload::{Registry, Scratch};

use malloc_size_of::{MallocConditionalSizeOf, MallocSizeOf, MallocSizeOfOps};
use std::{
    ops::Deref,
    sync::{Arc, OnceLock, Weak},
};

/// Every logical row has an offset into RGB24. Only exact adjacent repeats
/// share a row. There is no resampling, quantization or change to dimensions.
#[derive(Debug)]
pub struct Plane {
    width: usize,
    offsets: Vec<u32>,
    rgb: Vec<u8>,
}

pub struct Rows {
    plane: Plane,
    height: usize,
}

impl Rows {
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let (width, height) = (width as usize, height as usize);
        let len = width.checked_mul(height)?.checked_mul(4)?;
        if !(64 * 1024..=64 * 1024 * 1024).contains(&len)
            || !(64..=4096).contains(&width)
            || height > 4096
        {
            return None;
        }
        let mut offsets = Vec::new();
        offsets.try_reserve_exact(height).ok()?;
        Some(Self {
            plane: Plane {
                width,
                offsets,
                rgb: Vec::new(),
            },
            height,
        })
    }
    pub fn from_rgb(width: u32, height: u32, pixels: &[u8]) -> Option<Arc<Plane>> {
        let mut rows = Self::new(width, height)?;
        let stride = width as usize * 3;
        if pixels.len() != stride * height as usize {
            return None;
        }
        for row in pixels.chunks_exact(stride) {
            rows.push(row)?;
        }
        rows.finish()
    }
    pub fn push(&mut self, row: &[u8]) -> Option<()> {
        let p = &mut self.plane;
        if row.len() != p.width * 3 || p.offsets.len() >= self.height {
            return None;
        }
        if let Some(&offset) = p.offsets.last()
            && &p.rgb[offset as usize..] == row
        {
            p.offsets.push(offset);
            return Some(());
        }
        // Do not pre-touch a whole RGBA plane. Allocate one row first, then
        // reserve once for textured inputs instead of repeatedly growing it.
        if p.rgb.is_empty() {
            p.rgb.try_reserve_exact(row.len()).ok()?;
        } else if p.rgb.len() == row.len() {
            p.rgb
                .try_reserve_exact((self.height - p.offsets.len()) * row.len())
                .ok()?;
        }
        p.offsets.push(p.rgb.len() as u32);
        p.rgb.extend_from_slice(row);
        Some(())
    }
    pub fn finish(mut self) -> Option<Arc<Plane>> {
        if self.plane.offsets.len() != self.height {
            return None;
        }
        if self.plane.rgb.capacity() / 2 > self.plane.rgb.len() {
            self.plane.rgb.shrink_to_fit();
        }
        Some(Arc::new(self.plane))
    }
}

impl Plane {
    pub fn size(&self) -> (i32, i32) {
        (self.width as i32, self.offsets.len() as i32)
    }
    pub fn len_rgba(&self) -> usize {
        self.width * self.offsets.len() * 4
    }
    pub fn storage_bytes(&self) -> usize {
        self.rgb.capacity() + self.offsets.capacity() * size_of::<u32>()
    }
    pub fn unpack(&self, out: &mut Vec<u8>) {
        let stride = self.width * 4;
        out.resize(self.len_rgba(), 0);
        for (y, &offset) in self.offsets.iter().enumerate() {
            let start = y * stride;
            if y != 0 && self.offsets[y - 1] == offset {
                out.copy_within(start - stride..start, start);
                continue;
            }
            let i = offset as usize;
            let row = &self.rgb[i..i + self.width * 3];
            for (dst, &[r, g, b]) in out[start..start + stride]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(row.as_chunks::<3>().0)
            {
                *dst = [r, g, b, 255];
            }
        }
    }
    pub fn expanded(&self) -> Arc<Vec<u8>> {
        let mut bytes = Vec::new();
        self.unpack(&mut bytes);
        Arc::new(bytes)
    }
}
impl MallocSizeOf for Plane {
    fn size_of(&self, _: &mut MallocSizeOfOps) -> usize {
        self.storage_bytes()
    }
}

pub enum Backing {
    Raw(Arc<Vec<u8>>),
    Packed(Arc<Plane>, OnceLock<Arc<Vec<u8>>>),
}
impl MallocSizeOf for Backing {
    fn size_of(&self, ops: &mut MallocSizeOfOps) -> usize {
        match self {
            Self::Raw(v) => v.conditional_size_of(ops),
            Self::Packed(p, v) => p.conditional_size_of(ops) + v.conditional_size_of(ops),
        }
    }
}

/// No Clone impl by design: legacy bytes.clone() dereferences to an RGBA Arc.
/// RasterImage::clone uses share() so layout never expands an image.
pub struct Bytes(Arc<Backing>);
impl Bytes {
    pub fn from_plane(plane: Arc<Plane>) -> Self {
        Self(Arc::new(Backing::Packed(plane, OnceLock::new())))
    }
    pub fn plane(&self) -> Option<Arc<Plane>> {
        match &*self.0 {
            Backing::Raw(_) => None,
            Backing::Packed(p, _) => Some(p.clone()),
        }
    }
    pub fn logical_len(&self) -> usize {
        match &*self.0 {
            Backing::Raw(v) => v.len(),
            Backing::Packed(p, _) => p.len_rgba(),
        }
    }
    pub fn materialized(&self) -> bool {
        match &*self.0 {
            Backing::Raw(_) => true,
            Backing::Packed(_, lock) => lock.get().is_some(),
        }
    }
    /// A snapshot has its own lifetime. Never pin a full copy simply because
    /// a caller drew the pixels onto a canvas once.
    pub fn snapshot(&self) -> Arc<Vec<u8>> {
        match &*self.0 {
            Backing::Raw(v) => v.clone(),
            Backing::Packed(p, lock) => lock.get().cloned().unwrap_or_else(|| p.expanded()),
        }
    }
    pub fn share(&self) -> Self {
        Self(self.0.clone())
    }
    pub fn weak(&self) -> Weak<Backing> {
        Arc::downgrade(&self.0)
    }
    pub fn from_shared(storage: Arc<Backing>) -> Self {
        Self(storage)
    }
    pub fn identity(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }
}
impl From<Arc<Vec<u8>>> for Bytes {
    fn from(v: Arc<Vec<u8>>) -> Self {
        Self(Arc::new(Backing::Raw(v)))
    }
}
impl MallocSizeOf for Bytes {
    fn size_of(&self, ops: &mut MallocSizeOfOps) -> usize {
        self.0.conditional_size_of(ops)
    }
}
impl Deref for Bytes {
    type Target = Arc<Vec<u8>>;
    fn deref(&self) -> &Self::Target {
        match &*self.0 {
            Backing::Raw(v) => v,
            Backing::Packed(p, lock) => lock.get_or_init(|| p.expanded()),
        }
    }
}

#[cfg(test)]
mod tests;
