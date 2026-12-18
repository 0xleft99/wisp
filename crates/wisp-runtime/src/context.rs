//! Separate process for a separate Servo store. Only an explicitly chosen, trusted
//! local worker is launched; no listening socket, profile directory or shell.
use super::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    io::{self, BufRead, BufReader, BufWriter, Write},
    path::PathBuf,
    process::{Child, Stdio},
};

#[derive(Serialize, Deserialize)]
struct Message {
    id: PageId,
    timeout: Duration,
    // Creation uses a local weak lease at either end, never a serialized pointer.
    command: Option<Command>,
}
fn send(writer: &mut impl Write, data: &impl Serialize) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, data)?;
    writer.write_all(b"\n")?;
    writer.flush()
}
fn receive<T: DeserializeOwned>(reader: &mut impl BufRead) -> io::Result<T> {
    let mut line = String::new();
    if reader.read_line(&mut line)? == 0 {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_str(&line)?)
}
pub fn worker() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut output = BufWriter::new(io::stdout().lock());
    let (cfg, profile): (Config, Option<Box<wisp_core::Fingerprint>>) = receive(&mut input)?;
    let runtime = match Runtime::start_with_profile(cfg, profile) {
        Ok(r) => r,
        Err(e) => return send(&mut output, &Reply::Err(e)),
    };
    send(&mut output, &Reply::Ok(Value::Null))?;
    let mut leases = HashMap::new();
    loop {
        let msg: Message = match receive(&mut input) {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(e) => return Err(e),
        };
        let reply = if let Some(command) = msg.command {
            if matches!(command, Command::Close) {
                leases.remove(&msg.id);
            }
            block(runtime.send(msg.id, command, msg.timeout))
        } else {
            let lease = runtime.lease();
            let result = block(runtime.send(
                PageId(0),
                Command::Create(Arc::downgrade(&lease)),
                msg.timeout,
            ));
            if let Ok(value) = &result
                && let Some(id) = value.as_u64()
            {
                leases.insert(PageId(id), lease);
            }
            result
        };
        send(&mut output, &reply)?;
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn io_error(e: io::Error) -> Error {
    Error::new(ErrorKind::Closed, e.to_string())
}

impl Runtime {
    pub async fn context(&self, path: PathBuf) -> Result<Runtime> {
        let config = self.0.config;
        let profile = self.0.profile.clone();
        let boot = profile.clone();
        let (tx, rx) = mpsc::sync_channel::<Job>(256);
        let (wake, wakes) = mpsc::sync_channel(1);
        let (start, ready) = oneshot::channel();
        let join = thread::Builder::new()
            .name("wisp-context".into())
            .spawn(move || {
                let child = std::process::Command::new(path)
                    .env_clear()
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn();
                let mut process = match child {
                    Ok(c) => Process(c),
                    Err(e) => {
                        let _ = start.send(Err(io_error(e)));
                        return;
                    }
                };
                let mut writer = BufWriter::new(process.0.stdin.take().unwrap());
                let mut reader = BufReader::new(process.0.stdout.take().unwrap());
                let (replies, read) = mpsc::sync_channel::<Reply>(1);
                let Ok(_reader) = thread::Builder::new()
                    .name("wisp-context-reader".into())
                    .spawn(move || {
                        while let Ok(value) = receive(&mut reader) {
                            if replies.send(value).is_err() {
                                break;
                            }
                        }
                    })
                else {
                    return;
                };
                let call = |writer: &mut _, msg: &Message| -> Result<Reply> {
                    send(writer, msg).map_err(io_error)?;
                    read.recv_timeout(msg.timeout + Duration::from_millis(500))
                        .map_err(|_| closed())
                };
                let handshake = send(&mut writer, &(config, boot))
                    .map_err(io_error)
                    .and_then(|_| read.recv_timeout(config.timeout).map_err(|_| closed())?)
                    .map(|_| ());
                let failed = handshake.is_err();
                if start.send(handshake).is_err() || failed {
                    return;
                }
                let mut leases = HashMap::<PageId, std::sync::Weak<Lease>>::new();
                loop {
                    let stale: Vec<_> = leases
                        .iter()
                        .filter(|(_, l)| l.strong_count() == 0)
                        .map(|(id, _)| *id)
                        .collect();
                    for id in stale {
                        leases.remove(&id);
                        if call(
                            &mut writer,
                            &Message {
                                id,
                                timeout: config.timeout,
                                command: Some(Command::Close),
                            },
                        )
                        .is_err()
                        {
                            return;
                        }
                    }
                    let job = match rx.try_recv() {
                        Ok(job) => job,
                        Err(mpsc::TryRecvError::Disconnected) => break,
                        Err(mpsc::TryRecvError::Empty) => {
                            let _ = wakes.recv();
                            continue;
                        }
                    };
                    if job.reply.is_closed() {
                        continue;
                    }
                    let timeout = job.deadline.saturating_duration_since(Instant::now());
                    if timeout.is_zero() {
                        let _ = job.reply.send(Err(Error::new(
                            ErrorKind::Timeout,
                            "expired in context queue",
                        )));
                        continue;
                    }
                    let (command, lease) = match job.cmd {
                        Command::Create(lease) => (None, Some(lease)),
                        Command::Close => {
                            leases.remove(&job.page);
                            (Some(Command::Close), None)
                        }
                        cmd => (Some(cmd), None),
                    };
                    let Ok(result) = call(
                        &mut writer,
                        &Message {
                            id: job.page,
                            timeout,
                            command,
                        },
                    ) else {
                        let _ = job.reply.send(Err(closed()));
                        break;
                    };
                    if let Some(lease) = lease
                        && let Ok(value) = &result
                        && let Some(id) = value.as_u64()
                    {
                        leases.insert(PageId(id), lease);
                    }
                    let _ = job.reply.send(result.map(Output::Json));
                    if process.0.try_wait().ok().flatten().is_some() {
                        break;
                    }
                }
            })
            .map_err(io_error)?;
        ready.await.map_err(|_| closed())??;
        Ok(Runtime(Arc::new(Inner {
            trace: false,
            tx: Some(tx),
            wake,
            join: Some(join),
            config,
            profile,
        })))
    }
}
