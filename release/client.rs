//! The engine has its own locked dependency graph. Only bytes and opaque,
//! owned handles cross the static archive boundary; no Rust layouts or allocators.
use crate::wisp_core::{
    self, Config, Document, DocumentRead, Error, ErrorKind, EventBatch, Nav, PageId, PageResult,
    Result,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    thread,
    time::Duration,
};
type Id = usize;
type Reply = Result<Value>;
type Write = extern "C" fn(Id, *const u8, usize);
type Signal = extern "C" fn(Id, bool);
unsafe extern "C" {
    fn wisp020_call(op: u8, rt: Id, lease: Id, p: *const u8, n: usize, out: Id, write: Write)
    -> Id;
    fn wisp020_poll(id: Id, wake: Id, signal: Signal, out: Id, write: Write) -> u8;
    fn wisp020_drop(kind: u8, id: Id);
    fn wisp020_worker() -> bool;
}

fn encode_span() -> Option<()> {
    None
}
include!("contract.rs");

extern "C" fn write(out: Id, data: *const u8, size: usize) {
    // The engine calls this synchronously before returning; copy into the
    // caller's allocation and never keep a borrowed slice past this call.
    unsafe {
        (&mut *(out as *mut Vec<u8>)).extend_from_slice(std::slice::from_raw_parts(data, size))
    }
}
extern "C" fn signal(wake: Id, release: bool) {
    // One boxed waker per poll. The engine owns it through Arc<Callback>
    // and calls release exactly once, after all wake calls have finished.
    let _ = std::panic::catch_unwind(|| unsafe {
        if release {
            drop(Box::from_raw(wake as *mut Waker))
        } else {
            (*(wake as *const Waker)).wake_by_ref()
        }
    });
}
fn internal() -> Error {
    Error::new(ErrorKind::Internal, "invalid engine response")
}
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    serde_json::from_slice(bytes).map_err(|_| internal())
}
struct Handle<const KIND: u8>(Id);
impl<const KIND: u8> Drop for Handle<KIND> {
    fn drop(&mut self) {
        // Each native allocation is owned by a single non-Clone handle.
        unsafe { wisp020_drop(KIND, self.0) }
    }
}
#[derive(Clone)]
pub struct Runtime(Arc<Handle<0>>, Duration);
pub struct Lease(Handle<1>);

fn call(
    op: u8,
    runtime: Option<&Runtime>,
    lease: Option<&Lease>,
    msg: impl Serialize,
) -> Result<Id> {
    let data = serde_json::to_vec(&msg).map_err(|_| internal())?;
    let mut out = Vec::new();
    // The borrows keep both handles live for the synchronous submission.
    let id = unsafe {
        wisp020_call(
            op,
            runtime.map_or(0, |r| r.0.0),
            lease.map_or(0, |l| l.0.0),
            data.as_ptr(),
            data.len(),
            (&raw mut out) as Id,
            write,
        )
    };
    if id == 0 { Err(decode(&out)?) } else { Ok(id) }
}
struct Ticket(Handle<2>);
impl Future for Ticket {
    type Output = Result<Vec<u8>>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut out = Vec::new();
        let waker = Box::into_raw(Box::new(cx.waker().clone())) as Id;
        // Exclusive access; the runtime takes ownership of the boxed waker.
        match unsafe { wisp020_poll(self.0.0, waker, signal, (&raw mut out) as Id, write) } {
            0 => Poll::Pending,
            1 => Poll::Ready(Ok(out)),
            _ => Poll::Ready(Err(internal())),
        }
    }
}
impl Runtime {
    pub fn start_with_profile(
        cfg: Config,
        profile: Option<Box<wisp_core::Fingerprint>>,
    ) -> Result<Self> {
        let id = call(0, None, None, (cfg, profile))?;
        Ok(Self(Arc::new(Handle(id)), cfg.timeout))
    }
    pub fn timeout(&self) -> Duration {
        self.1
    }
    pub fn lease(&self) -> Arc<Lease> {
        Arc::new(Lease(Handle(
            call(1, Some(self), None, ()).expect("live runtime"),
        )))
    }
    pub async fn context(&self, path: PathBuf) -> Result<Self> {
        let ticket = Ticket(Handle(call(3, Some(self), None, path)?));
        let id = decode::<Result<Id>>(&ticket.await?)??;
        Ok(Self(Arc::new(Handle(id)), self.1))
    }
    pub fn send_native(
        &self,
        page: PageId,
        cmd: Command,
        timeout: Duration,
    ) -> impl Future<Output = Result<Output>> + use<> {
        let (lease, cmd) = match cmd {
            Command::Create(l) => (l.upgrade(), None),
            cmd => (None, Some(cmd)),
        };
        // Submit immediately, not at the first poll: independent pages may
        // already run while the caller awaits another command.
        let ticket = call(2, Some(self), lease.as_deref(), (page, timeout, cmd))
            .map(|id| Ticket(Handle(id)));
        async move { decode::<Result<Output>>(&ticket?.await?)? }
    }
    pub fn send(
        &self,
        page: PageId,
        cmd: Command,
        timeout: Duration,
    ) -> impl Future<Output = Reply> + use<> {
        let pending = self.send_native(page, cmd, timeout);
        async move { pending.await?.json() }
    }
}
pub fn worker() -> std::io::Result<()> {
    // Uses the same stdio protocol as the workspace worker.
    if unsafe { wisp020_worker() } {
        Ok(())
    } else {
        Err(std::io::Error::other("worker failed"))
    }
}
