//! Fixed public-API workload for labs/servo-headless/tools/perf.py.
use std::{env, time::Instant};
use wisp::{Browser, Document, Result, json};

fn check(doc: Document, expected: &str) -> usize {
    assert_eq!(doc.title, expected);
    assert!(doc.text.contains("Verified content") && doc.markdown.contains("# Verified content"));
    assert!(doc.actions().any(|(_, n)| n.name == "Save"));
    if expected == "large" || expected == "spa" {
        assert_eq!(doc.nodes.len(), 5003);
        assert!(doc.text.contains("item-4999"));
    }
    doc.text.len() + doc.markdown.len() + doc.nodes.len()
}
fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let origin = args.next().expect("loopback origin");
    let port = origin
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    assert_eq!(origin, format!("http://127.0.0.1:{port}"));
    let case = args.next().expect("case");
    let start = Instant::now();
    let browser = Browser::builder().timeout_secs(40).launch()?;
    let init = start.elapsed();
    let job = Instant::now();
    let mut work = 1usize;
    let mut latencies = Vec::new();
    let url = format!("{origin}/{case}");
    let mut digest = 0usize;
    match case.as_str() {
        "batch10" | "batch32" | "batch64" => {
            work = case[5..].parse().unwrap();
            let urls = (0..work).map(|i| format!("{url}/{i}"));
            let result = browser.batch(urls).concurrency(work).run(|p, u| {
                let doc = p.read_when(u, ["dynamic-ready"])?;
                assert!(doc.url.ends_with(u));
                let bytes = check(doc, u.rsplit('/').next().unwrap());
                Ok((bytes, job.elapsed().as_secs_f64() * 1000.))
            })?;
            for r in result {
                let (bytes, ms) = r?;
                digest += bytes;
                latencies.push(ms);
            }
        }
        "promise" | "animation" | "wait" | "actions" | "promise10" => {
            browser.open(&url)?;
            if case == "promise" {
                let n: u32 = browser.evaluate("new Promise(r=>setTimeout(()=>r(42),2000))")?;
                assert_eq!(n, 42);
                digest = n as usize;
            } else if case == "promise10" {
                work = 10;
                let pages = (0..work)
                    .map(|_| browser.new_page())
                    .collect::<Result<Vec<_>>>()?;
                let pending = pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        p.as_async().evaluate::<usize>(&format!(
                            "new Promise(r=>setTimeout(()=>r({i}),150))"
                        ))
                    })
                    .collect::<Vec<_>>();
                for (i, t) in pending.into_iter().enumerate() {
                    let n = t.block()?;
                    assert_eq!(n, i);
                    digest += n;
                }
            } else if case == "actions" {
                work = 10;
                for _ in 0..work {
                    let a = browser.actions()?;
                    assert_eq!(a.len(), 1);
                    assert_eq!(a[0].name, "Save");
                    digest += a.len();
                }
            } else if case == "wait" {
                browser.wait().visible("#done")?;
                assert_eq!(browser.text("#done")?, "done");
                digest = 1;
            } else {
                browser.wait().title("finished")?;
                assert!(browser.evaluate::<u64>("window.framesDone")? >= 10);
                browser.button("Save").click()?;
                browser.wait().title("clicked")?;
                digest = 1;
            }
        }
        "resident" | "churn" | "warm100" | "cache" => {
            if case == "resident" {
                digest += check(browser.read(&url)?, &case);
            }
            work = if case == "cache" { 10 } else { 100 };
            for i in 0..work {
                let t = Instant::now();
                let u = format!("{url}?i={i}");
                if matches!(case.as_str(), "churn" | "resident") {
                    let p = browser.new_page()?;
                    digest += check(p.read(&u)?, &case);
                    p.close()?;
                } else {
                    digest += check(browser.read(&u)?, &case);
                }
                latencies.push(t.elapsed().as_secs_f64() * 1000.);
            }
            assert_eq!(browser.page_count()?, 1);
            if case == "cache" {
                assert_eq!(
                    browser.evaluate::<String>("getComputedStyle(document.body).color")?,
                    "rgb(1, 2, 3)"
                );
            }
        }
        "cold" | "large" | "spa" => {
            let doc = if case == "spa" {
                browser.read_when(&url, ["dynamic-ready"])?
            } else {
                browser.read(&url)?
            };
            digest = check(doc, &case);
        }
        _ => panic!("unknown workload"),
    }
    let elapsed = job.elapsed();
    latencies.sort_unstable_by(f64::total_cmp);
    println!(
        "{}",
        json!({"case":case,"init_ms":init.as_secs_f64()*1000.,"job_ms":elapsed.as_secs_f64()*1000.,
        "n":work,"digest":digest,"p95_completion_ms":latencies.get((latencies.len()*95).div_ceil(100).saturating_sub(1))})
    );
    Ok(())
}
