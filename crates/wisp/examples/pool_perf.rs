//! Loopback-only CPU probe. Worker path must name a trusted local build.
use std::{env, time::Instant};
use wisp::{Browser, Result, json};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let port = args.next().expect("loopback port").parse::<u16>().unwrap();
    let count = args.next().expect("workers").parse::<usize>().unwrap();
    let path = args.next().expect("trusted worker");
    let n = 24;
    let urls: Vec<_> = (0..n)
        .map(|i| format!("http://127.0.0.1:{port}/cpu/{i}"))
        .collect();
    let expected = (0..8_000_000)
        .fold(17u32, |x, _| {
            x.wrapping_mul(1664525).wrapping_add(1013904223)
        })
        .to_string();
    let init = Instant::now();
    let browser = Browser::builder().timeout_secs(30).launch()?;
    let pool = if count == 0 {
        None
    } else {
        Some(browser.worker_pool(path, count)?)
    };
    let startup = init.elapsed().as_secs_f64() * 1000.;
    let start = Instant::now();
    let results = if let Some(pool) = pool.as_ref() {
        pool.read_many(&urls)?
    } else {
        browser
            .batch(&urls)
            .concurrency(4)
            .run(|page, url| page.read(url))?
    };
    assert_eq!(results.len(), n);
    for (i, result) in results.into_iter().enumerate() {
        let doc = result?;
        assert_eq!(doc.url, urls[i]);
        assert_eq!(doc.title, expected);
        assert_eq!(doc.text, format!("row-{i}"));
    }
    let elapsed = start.elapsed().as_secs_f64();
    println!(
        "{}",
        json!({"workers":count,"n":n,"startup_ms":startup,"batch_ms":elapsed*1000.,"pages_s":n as f64/elapsed})
    );
    Ok(())
}
