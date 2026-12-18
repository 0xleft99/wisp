//! Serial because the embedder owns process-wide state.
use std::time::Duration;
use wisp_core::{Config, ErrorKind, PageId};
use wisp_runtime::{Command, Runtime, block};

#[test]
fn queue_lifecycle() {
    let runtime = Runtime::start(Config::default()).unwrap();
    assert!(matches!(Runtime::start(Config::default()),Err(e) if e.kind==ErrorKind::Busy));
    let send = |id, command| runtime.send(PageId(id), command, Duration::from_secs(5));
    let lease = runtime.lease();
    let id = block(send(0, Command::Create(std::sync::Arc::downgrade(&lease))))
        .unwrap()
        .as_u64()
        .unwrap();
    let pending = send(id, Command::Evaluate("new Promise(()=>{})".into()));
    std::thread::sleep(Duration::from_millis(35));
    drop(pending);
    assert_eq!(
        block(send(id, Command::Evaluate("Promise.resolve(42)".into()))).unwrap(),
        42
    );
    let expired = runtime.send(
        PageId(id),
        Command::Evaluate("new Promise(()=>{})".into()),
        Duration::from_millis(50),
    );
    assert_eq!(block(expired).unwrap_err().kind, ErrorKind::Timeout);
    block(send(id, Command::Close)).unwrap();
    assert_eq!(
        block(send(id, Command::RequestCount)).unwrap_err().kind,
        ErrorKind::Closed
    );
    drop(runtime);
    assert!(
        matches!(Runtime::start(Config::default()), Err(e) if e.kind==ErrorKind::Closed && e.message.contains("reinitialized"))
    );
}
