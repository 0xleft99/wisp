//! Compare local Rust example binaries. Never send requests to external hosts.
mod site;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use site::Site;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, BufRead, BufReader, Read, Seek, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rss(pid: u32, tree: bool) -> Result<(usize, f64)> {
    let mut cmd = Command::new("ps");
    if tree {
        cmd.args(["-axo", "pid=,ppid=,rss="]);
    } else {
        cmd.args(["-p", &pid.to_string(), "-o", "pid=,ppid=,rss="]);
    }
    let out = cmd.output()?;
    let mut memory = 0u64;
    let mut children = 0;
    for line in std::str::from_utf8(&out.stdout)?.lines() {
        let mut parts = line.split_whitespace();
        let Some((p, parent)) = parts.next().zip(parts.next()) else {
            continue;
        };
        if p.parse::<u32>()? == pid || parent.parse::<u32>()? == pid {
            children += usize::from(parent.parse::<u32>()? == pid);
            memory += parts.next().ok_or("missing rss")?.parse::<u64>()?;
        }
    }
    if !tree && memory == 0 {
        return Err("worker not resident".into());
    }
    Ok((children, memory as f64 / 1024.))
}

struct Running(Option<Child>);
impl Drop for Running {
    fn drop(&mut self) {
        if let Some(child) = &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
fn run(cmd: &mut Command, mode: &str) -> Result<Value> {
    let mut err = tempfile::tempfile()?;
    let start = Instant::now();
    let mut guard = Running(Some(
        cmd.stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .stderr(err.try_clone()?)
            .spawn()?,
    ));
    let child = guard.0.as_mut().unwrap();
    let pid = child.id();
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut samples = vec![];
    let mut row = json!({});
    let mut peak = 0_f64;
    let mut children = 0;
    let mut status = 0;
    let mut usage = std::mem::MaybeUninit::uninit();
    loop {
        if start.elapsed() > Duration::from_secs(180) {
            return Err("probe deadline exceeded".into());
        }
        if mode == "pool" {
            let (n, r) = rss(pid, true)?;
            peak = peak.max(r);
            children = children.max(n);
        }
        // Only the parent reaps this specific child. Read rusage only on a successful wait.
        let done = unsafe {
            libc::wait4(
                pid as libc::pid_t,
                &mut status,
                libc::WNOHANG,
                usage.as_mut_ptr(),
            )
        };
        if done < 0 {
            let error = io::Error::last_os_error();
            if error.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error.into());
        }
        if done > 0 {
            break;
        }
        let tick = Duration::from_millis(if mode == "pool" { 25 } else { 1 });
        match rx.recv_timeout(tick) {
            Ok(line) => {
                let mut item: Value = serde_json::from_str(&line?)?;
                if mode == "memory" {
                    item["rss"] = json!(rss(pid, false)?.1);
                    samples.push(item);
                    child.stdin.as_mut().unwrap().write_all(b"ok\n")?;
                } else {
                    row = item
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => thread::sleep(tick),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    guard.0.take();
    let wall = start.elapsed().as_secs_f64() * 1000.;
    // SAFETY: wait4 returned the child's PID and initialized usage.
    let usage = unsafe { usage.assume_init() };
    err.rewind()?;
    let mut errors = String::new();
    err.read_to_string(&mut errors)?;
    if status != 0 {
        return Err(format!("probe wait status={status}: {errors}").into());
    }
    for line in rx {
        row = serde_json::from_str(&line?)?
    }
    let ms = |t: libc::timeval| t.tv_sec as f64 * 1000. + t.tv_usec as f64 / 1000.;
    let user = ms(usage.ru_utime);
    let sys = ms(usage.ru_stime);
    let unit = if cfg!(target_os = "macos") {
        1048576.
    } else {
        1024.
    };
    row["rss_mib"] = json!(usage.ru_maxrss as f64 / unit);
    row["wall_ms"] = json!(wall);
    row["user_ms"] = json!(user);
    row["sys_ms"] = json!(sys);
    row["cpu_ms"] = json!(user + sys);
    if mode == "memory" {
        row["samples"] = json!(samples);
    }
    if mode == "pool" {
        row["tree_mib"] = json!(peak);
        row["children"] = json!(children);
    }
    for line in errors.lines().filter_map(|s| s.strip_prefix("WISP_PERF ")) {
        row["trace"] = serde_json::from_str(line)?;
    }
    Ok(row)
}

fn validate_memory(row: &mut Value, case: &str, n: usize, batches: usize) -> Result<()> {
    let total = n * batches;
    for key in ["doc", "css", "script"] {
        if row["counts"][key] != total {
            return Err("missing resource".into());
        }
    }
    if row["counts"]["pixel"].as_u64().unwrap_or(0) as usize
        != if case == "small" { 0 } else { 24 * total }
        || row["variants"] != site::variants(case)
    {
        return Err("unexpected image count".into());
    }
    let samples = row["samples"].as_array().ok_or("missing samples")?;
    let len = samples.len();
    if len != 2 * batches + 3
        || samples[0]["phase"] != "idle"
        || samples[0]["pages"] != 1
        || samples[len - 2]["phase"] != "idle250"
        || samples[len - 1]["phase"] != "idle2000"
        || samples[len - 1]["pages"] != 1
    {
        return Err("invalid checkpoints".into());
    }
    let mut read = 0.;
    let mut close = 0.;
    let mut digest = 0;
    for chunk in samples[1..len - 2].as_chunks::<2>().0 {
        if chunk[0]["phase"] != "loaded"
            || chunk[0]["pages"] != n + 1
            || chunk[1]["phase"] != "closed"
        {
            return Err("missing close".into());
        }
        read += number(&chunk[0], "read_ms")?;
        close += number(&chunk[1], "close_ms")?;
        digest += chunk[0]["digest"].as_u64().ok_or("no digest")?;
    }
    let metrics = json!({"n":total,"batches":batches,"digest":digest,"job_ms":read,"close_ms":close,"pages_s":total as f64*1000./read,
 "loaded":samples[len-4]["rss"],"closed":samples[len-3]["rss"],"after250":samples[len-2]["rss"],"after2000":samples[len-1]["rss"]});
    row.as_object_mut()
        .unwrap()
        .extend(metrics.as_object().unwrap().clone());
    Ok(())
}

fn number(row: &Value, key: &str) -> Result<f64> {
    row[key]
        .as_f64()
        .ok_or_else(|| format!("missing {key}").into())
}
fn median(rows: &[Value], key: &str) -> Result<f64> {
    let mut x = rows
        .iter()
        .map(|r| number(r, key))
        .collect::<Result<Vec<_>>>()?;
    x.sort_by(f64::total_cmp);
    Ok((x[x.len() / 2] + x[(x.len() - 1) / 2]) / 2.)
}
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn report(input: &str, left: &str, right: &str) -> Result<()> {
    let raw = fs::read(input)?;
    let mut groups = BTreeMap::<String, BTreeMap<String, Vec<Value>>>::new();
    let mut ids = BTreeMap::new();
    for line in std::str::from_utf8(&raw)?.lines() {
        let row: Value = serde_json::from_str(line)?;
        let bin = row["binary"].as_str().ok_or("no binary")?.to_owned();
        let id = (
            row["bytes"].as_u64().ok_or("missing size")?,
            row["sha256"].as_str().ok_or("no hash")?.to_owned(),
        );
        if ids
            .insert(bin.clone(), id.clone())
            .is_some_and(|prior| prior != id)
            || row.get("trace").is_some()
        {
            return Err("mixed builds or traced run".into());
        }
        groups
            .entry(row["case"].as_str().ok_or("missing case")?.into())
            .or_default()
            .entry(bin)
            .or_default()
            .push(row);
    }
    if groups.is_empty() || left == right {
        return Err("expected paired data".into());
    }
    println!("# {left} → {right}\n\nInput SHA-256: {}\n", sha(&raw));
    for (name, (size, hash)) in ids {
        println!("- {name}: {size} bytes, {hash}")
    }
    println!(
        "\n| Case | Pairs | Wall ms | CPU ms | Peak MiB | Job ms | P95 completion ms | Jobs/s |\n|---|---:|---:|---:|---:|---:|---:|---:|"
    );
    for (case, g) in groups {
        let a = g.get(left).ok_or("missing baseline")?;
        let b = g.get(right).ok_or("missing candidate")?;
        if a.len() != b.len()
            || a.iter().zip(b).enumerate().any(|(i, (x, y))| {
                x["run"] != i
                    || y["run"] != i
                    || [x, y]
                        .iter()
                        .any(|r| r["n"] != a[0]["n"] || r["digest"] != a[0]["digest"])
            })
        {
            return Err("different work or missing pair".into());
        }
        print!("| {case} | {} |", a.len());
        for k in [
            "wall_ms",
            "cpu_ms",
            "rss_mib",
            "job_ms",
            "p95_completion_ms",
            "pages_s",
        ] {
            if k == "p95_completion_ms" && !case.starts_with("batch") {
                print!(" — |");
                continue;
            }
            let x = median(a, k)?;
            let y = median(b, k)?;
            print!(" {x:.2} → {y:.2} |");
        }
        println!();
    }
    Ok(())
}

fn main() -> Result<()> {
    let a: Vec<_> = env::args().skip(1).collect();
    if a.len() == 4 && a[0] == "report" {
        return report(&a[1], &a[2], &a[3]);
    }
    if a.len() < 5 || !matches!(a[0].as_str(), "perf" | "memory" | "pool") {
        return Err("lab MODE OUTPUT RUNS CASES EXE... | lab report INPUT BEFORE AFTER".into());
    }
    let mode = a[0].as_str();
    let runs = a[2].parse::<usize>()?;
    let mut bins = Vec::new();
    let mut names = BTreeSet::new();
    if runs == 0 || mode == "pool" && a.len() != 6 {
        return Err("expected positive runs and valid executables".into());
    }
    for path in &a[4..if mode == "pool" { 5 } else { a.len() }] {
        let p = fs::canonicalize(path)?;
        let name = Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        if !names.insert(name.clone()) {
            return Err("use different binary names".into());
        }
        bins.push((p.clone(), name, fs::metadata(&p)?.len(), sha(&fs::read(p)?)));
    }
    let mut output = fs::File::create_new(&a[1])?;
    let mut cases = a[3].split(',').collect::<Vec<_>>();
    for job in &cases {
        if job.is_empty() {
            return Err("empty case".into());
        }
    }
    let mut groups = BTreeMap::<(String, String), Vec<Value>>::new();
    for i in 0..runs {
        for &job in &cases {
            let mut spec = job.split(':');
            let case = spec.next().unwrap();
            let mut n = 1;
            let mut batches = 1;
            if mode == "memory" {
                n = spec.next().ok_or("expected case:n:batches")?.parse()?;
                batches = spec.next().ok_or("missing batches")?.parse()?;
                if !(1..=8).contains(&n) || !(1..=20).contains(&batches) || spec.next().is_some() {
                    return Err("invalid dimensions".into());
                }
            }
            let server = Site::start(case)?;
            for (path, name, size, hash) in &bins {
                *server.stats.lock().unwrap() = site::Stats::default();
                let mut cmd = Command::new(path);
                let port = server.port.to_string();
                match mode {
                    "pool" => {
                        cmd.args([&port, case, &a[5]]);
                    }
                    "memory" => {
                        cmd.args([&port, case, &n.to_string(), &batches.to_string()]);
                    }
                    _ => {
                        cmd.arg(format!("http://127.0.0.1:{port}")).arg(case);
                    }
                }
                let mut row = run(&mut cmd, mode)?;
                let mut stats = server.stats.lock().unwrap();
                stats.update(&mut row);
                match mode {
                    "memory" => validate_memory(&mut row, case, n, batches)?,
                    "pool" => {
                        stats.visits.sort_unstable();
                        if row["children"] != case.parse::<usize>()?
                            || stats
                                .visits
                                .iter()
                                .copied()
                                .ne(0..row["n"].as_u64().ok_or("no count")? as usize)
                        {
                            return Err("worker or visit mismatch".into());
                        }
                        row["job_ms"] = row["batch_ms"].clone();
                    }
                    _ => {
                        if row["case"] != case || number(&row, "digest")? <= 0. {
                            return Err("invalid probe output".into());
                        }
                        row["pages_s"] =
                            json!(number(&row, "n")? * 1000. / number(&row, "job_ms")?);
                    }
                }
                row["case"] = json!(job);
                row["run"] = json!(i);
                row["binary"] = json!(name);
                row["bytes"] = json!(size);
                row["sha256"] = json!(hash);
                writeln!(output, "{row}")?;
                groups
                    .entry((job.into(), name.clone()))
                    .or_default()
                    .push(row);
            }
        }
        bins.reverse();
        cases.reverse();
    }
    let mut work = BTreeMap::new();
    for ((job, name), rows) in groups {
        for row in &rows {
            let key = (row["n"].clone(), row["digest"].clone());
            if work
                .insert(job.clone(), key.clone())
                .is_some_and(|previous| previous != key)
            {
                return Err("workload digest mismatch".into());
            }
        }
        print!("{job} {name}");
        for k in [
            "wall_ms",
            "cpu_ms",
            "rss_mib",
            "job_ms",
            "pages_s",
            "loaded",
            "closed",
            "after250",
            "after2000",
            "tree_mib",
        ] {
            if rows[0].get(k).is_some() {
                print!(" {k}={:.2}", median(&rows, k)?)
            }
        }
        println!();
    }
    Ok(())
}
