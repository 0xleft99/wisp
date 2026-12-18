//! Short-lived, owner-local rendering surfaces. Never keep a WebView alive.
use super::{Duration, Instant, Rc, RefCell, RenderingContext, SoftwareRenderingContext, perf};
use std::cell::Cell;

const TTL: Duration = Duration::from_millis(120);
const MAX_PIXELS: u64 = 2_097_152;
const MAX_RETIRED: usize = 2;

struct Retired {
    expires: Instant,
    context: Rc<SoftwareRenderingContext>,
}

#[derive(Default)]
pub(super) struct SurfaceCache {
    retired: RefCell<Vec<Retired>>,
    live: Cell<usize>,
    drain: Cell<bool>,
}

pub(super) struct SurfaceLease {
    cache: std::rc::Weak<SurfaceCache>,
    context: Rc<SoftwareRenderingContext>,
}

impl SurfaceCache {
    pub(super) fn take(&self, width: u32, height: u32) -> Option<Rc<SoftwareRenderingContext>> {
        let mut pool = self.retired.borrow_mut();
        let now = Instant::now();
        let index = pool.iter_mut().rposition(|item| {
            item.expires > now
                && Rc::get_mut(&mut item.context)
                    .is_some_and(|ctx| ctx.size() == (width, height).into())
        })?;
        let ctx = pool.remove(index).context;
        perf::gauge("retired_surfaces_now", pool.len() as u64);
        Some(ctx)
    }

    pub(super) fn lease(self: &Rc<Self>, context: Rc<SoftwareRenderingContext>) -> SurfaceLease {
        self.live.set(self.live.get() + 1);
        perf::peak("peak_live_views", self.live.get() as u64);
        SurfaceLease {
            context,
            cache: Rc::downgrade(self),
        }
    }

    /// Reuse the owner's deadline. A close posts asynchronous native teardown;
    /// drive one extra turn, then sleep until the earliest actual expiry.
    pub(super) fn deadline(&self) -> Option<Instant> {
        if self.drain.get() {
            return Some(Instant::now());
        }
        self.retired.borrow().first().map(|x| x.expires)
    }

    pub(super) fn collect(&self, now: Instant) {
        self.drain.set(false);
        let mut pool = self.retired.borrow_mut();
        let before = pool.len();
        if pool.first().is_none_or(|item| item.expires > now) {
            return;
        }
        pool.retain(|entry| entry.expires > now);
        perf::gauge("retired_surfaces_now", pool.len() as u64);
        perf::add("expired_surfaces", (before - pool.len()) as u64);
    }
}

impl Drop for SurfaceLease {
    fn drop(&mut self) {
        let Some(cache) = self.cache.upgrade() else {
            return;
        };
        cache.live.set(cache.live.get() - 1);
        cache.drain.set(true);
        perf::add("retired_views", 1);
        let expires = Instant::now() + TTL;
        let size = self.context.size();
        if u64::from(size.width) * u64::from(size.height) > MAX_PIXELS {
            return;
        }
        let mut pool = cache.retired.borrow_mut();
        if pool.len() == MAX_RETIRED {
            pool.remove(0);
        }
        pool.push(Retired {
            context: self.context.clone(),
            expires,
        });
        perf::gauge("retired_surfaces_now", pool.len() as u64);
        perf::peak("cached_surfaces", pool.len() as u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retired_context_expires_without_touching_a_live_view() {
        let cache = Rc::new(SurfaceCache::default());
        let make = || Rc::new(SoftwareRenderingContext::new((64, 64).into()).unwrap());
        let live = cache.lease(make());
        let retired = cache.lease(make());
        let weak = Rc::downgrade(&retired.context);
        drop(retired);
        assert!(cache.drain.get());
        let expiry = cache.retired.borrow()[0].expires;
        cache.collect(expiry - TTL);
        assert_eq!(cache.deadline(), Some(expiry));
        assert!(weak.upgrade().is_some());
        assert!(cache.take(32, 64).is_none());
        cache.collect(expiry);
        assert!(weak.upgrade().is_none());
        assert_eq!(cache.deadline(), None);
        assert_eq!(cache.live.get(), 1);
        assert_eq!(live.context.size(), (64, 64).into());
    }
}
