use super::Plane;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
};
use webrender_api::{
    Checkpoint, ExternalImageId, ImageKey, NotificationHandler, NotificationRequest,
};

struct Sources {
    planes: Mutex<HashMap<ExternalImageId, Arc<Plane>>>,
    release: Box<dyn Fn(ExternalImageId) + Send + Sync>,
}

impl Drop for Sources {
    fn drop(&mut self) {
        for (id, _) in self
            .planes
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
        {
            (self.release)(id);
        }
    }
}

struct Retire(Weak<Sources>, ExternalImageId);
impl NotificationHandler for Retire {
    fn notify(&self, when: Checkpoint) {
        // A dropped transaction is not proof that the renderer consumed the
        // delete. Its source stays valid until the handler itself is dropped.
        if when != Checkpoint::FrameTexturesUpdated {
            return;
        }
        if let Some(sources) = self.0.upgrade() {
            let removed = sources
                .planes
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&self.1);
            if removed.is_some() {
                (sources.release)(self.1);
            }
        }
    }
}

/// The painter owns keys. The handler owns a shared reference to immutable
/// sources, including any the render backend has not finished uploading.
pub struct Registry {
    ids: HashMap<ImageKey, ExternalImageId>,
    sources: Arc<Sources>,
}

impl Registry {
    pub fn new(release: impl Fn(ExternalImageId) + Send + Sync + 'static) -> Self {
        Self {
            ids: HashMap::new(),
            sources: Arc::new(Sources {
                planes: Mutex::default(),
                release: Box::new(release),
            }),
        }
    }
    pub fn scratch(&self) -> Scratch {
        Scratch {
            sources: self.sources.clone(),
            bytes: Vec::new(),
            uploads: 0,
        }
    }
    pub fn insert(&mut self, key: ImageKey, id: ExternalImageId, plane: Arc<Plane>) {
        self.ids.insert(key, id);
        self.sources
            .planes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(id, plane);
    }
    pub fn retire(&mut self, key: ImageKey) -> Option<NotificationRequest> {
        let id = self.ids.remove(&key)?;
        Some(NotificationRequest::new(
            Checkpoint::FrameTexturesUpdated,
            Box::new(Retire(Arc::downgrade(&self.sources), id)),
        ))
    }
}

pub struct Scratch {
    sources: Arc<Sources>,
    bytes: Vec<u8>,
    uploads: usize,
}
impl Scratch {
    pub fn acquire(&mut self, id: ExternalImageId) -> Option<(&[u8], (i32, i32))> {
        let data = self
            .sources
            .planes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&id)?
            .clone();
        data.unpack(&mut self.bytes);
        self.uploads += 1;
        Some((&self.bytes, data.size()))
    }
    pub fn release(&mut self) {
        // Keep one bounded buffer per painter, never one per image.
        if self.bytes.capacity() > 4 * 1024 * 1024 {
            self.bytes = Vec::new();
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        if self.uploads > 0
            && std::env::var_os("WISP_PERF_TRACE").as_deref() == Some(std::ffi::OsStr::new("1"))
        {
            eprintln!(
                "WISP_UPLOAD locks={} retained_bytes={}",
                self.uploads,
                self.bytes.capacity()
            );
        }
    }
}
