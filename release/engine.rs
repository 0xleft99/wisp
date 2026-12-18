//! Private C-ABI boundary inside the final Rust executable. Both halves are
//! compiled from the same package. Never pass Rust layouts across this boundary.
use super::*;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

type Id = usize;
type Write = extern "C" fn(Id, *const u8, usize);
type Signal = extern "C" fn(Id, bool);

fn boxed<T>(value: T) -> Id {
    Box::into_raw(Box::new(value)) as Id
}
fn reply<T: serde::Serialize>(out: Id, write: Write, value: &T) {
    let data = serde_json::to_vec(value).expect("serializable Wisp reply");
    write(out, data.as_ptr(), data.len());
}

struct Callback(Id, Signal);
impl Wake for Callback {
    fn wake(self: Arc<Self>) {
        (self.1)(self.0, false);
    }
}
impl Drop for Callback {
    fn drop(&mut self) {
        (self.1)(self.0, true);
    }
}
enum Ticket {
    Job(NativePending),
    Context(Pin<Box<dyn Future<Output = Result<Runtime>> + Send>>),
}

fn internal() -> Error {
    Error::new(ErrorKind::Internal, "engine operation failed")
}

// The frontend borrows input only during this call. Runtime and lease handles
// remain owned by the frontend; each returned handle has one matching release.
#[unsafe(no_mangle)]
unsafe extern "C" fn wisp020_call(
    op: u8,
    rt: Id,
    lease: Id,
    p: *const u8,
    n: usize,
    out: Id,
    write: Write,
) -> Id {
    let result = catch_unwind(AssertUnwindSafe(|| -> Result<Id> {
        let data = unsafe { std::slice::from_raw_parts(p, n) };
        if op == 0 {
            retain_resources();
            let (cfg, profile) = serde_json::from_slice(data).map_err(|_| internal())?;
            return Runtime::start_with_profile(cfg, profile).map(boxed);
        }
        let runtime = unsafe { &*(rt as *const Runtime) };
        match op {
            1 => Ok(boxed(runtime.lease())),
            2 => {
                let (id, timeout, cmd): (PageId, Duration, Option<Command>) =
                    serde_json::from_slice(data).map_err(|_| internal())?;
                let cmd = match cmd {
                    Some(c) => c,
                    None if lease != 0 => {
                        Command::Create(Arc::downgrade(unsafe { &*(lease as *const Arc<Lease>) }))
                    }
                    None => return Err(internal()),
                };
                Ok(boxed(Ticket::Job(runtime.send_native(id, cmd, timeout))))
            }
            3 => {
                let path: PathBuf = serde_json::from_slice(data).map_err(|_| internal())?;
                let runtime = runtime.clone();
                Ok(boxed(Ticket::Context(Box::pin(async move {
                    runtime.context(path).await
                }))))
            }
            _ => Err(internal()),
        }
    }))
    .unwrap_or_else(|_| Err(internal()));
    match result {
        Ok(id) => id,
        Err(e) => {
            reply(out, write, &e);
            0
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn wisp020_poll(id: Id, wake: Id, signal: Signal, out: Id, write: Write) -> u8 {
    let callback = Callback(wake, signal);
    catch_unwind(AssertUnwindSafe(|| {
        let waker = Waker::from(Arc::new(callback));
        let mut cx = Context::from_waker(&waker);
        // A ticket is polled exclusively and is not freed until poll returns.
        let ticket = unsafe { &mut *(id as *mut Ticket) };
        match ticket {
            Ticket::Job(job) => match Pin::new(job).poll(&mut cx) {
                Poll::Pending => return 0,
                Poll::Ready(r) => reply(out, write, &r),
            },
            Ticket::Context(job) => match job.as_mut().poll(&mut cx) {
                Poll::Pending => return 0,
                Poll::Ready(r) => reply(out, write, &r.map(boxed)),
            },
        }
        1
    }))
    .unwrap_or(2)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn wisp020_drop(kind: u8, id: Id) {
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        match kind {
            0 => drop(Box::from_raw(id as *mut Runtime)),
            1 => drop(Box::from_raw(id as *mut Arc<Lease>)),
            2 => drop(Box::from_raw(id as *mut Ticket)),
            _ => unreachable!(),
        }
    }));
}
#[unsafe(no_mangle)]
extern "C" fn wisp020_worker() -> bool {
    retain_resources();
    catch_unwind(worker).is_ok_and(|r| r.is_ok())
}

// Some linkers strip the inventory constructor when repacking a staticlib
// into an rlib. Restore exactly one reader before the first engine starts.
// This uses the same pinned inventory ABI as submit_resource_reader!.
fn retain_resources() {
    use embedder_traits::resources::{_inventory as inventory, ResourceReader};
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        if inventory::iter::<ResourceReader>
            .into_iter()
            .next()
            .is_none()
        {
            static READER: ResourceReader = &servo_default_resources::DefaultResourceReader;
            static ENTRY: inventory::Node = inventory::Node {
                value: &READER,
                next: std::cell::UnsafeCell::new(None),
            };
            // SAFETY: ENTRY contains a static ResourceReader and is registered
            // once, with no concurrent Servo initialization or readers.
            unsafe { inventory::ErasedNode::submit(ENTRY.value, &ENTRY) }
        }
    });
}
