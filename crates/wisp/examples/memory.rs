//! Local-only memory probe. Run through labs/servo-headless/tools/memory.py.
use std::{
    env,
    io::{self, Write},
    time::{Duration, Instant},
};
use wisp::{Browser, Result, json};

fn checkpoint(row: wisp::Value) {
    println!("{row}");
    io::stdout().flush().unwrap();
    let mut ack = String::new();
    assert!(io::stdin().read_line(&mut ack).unwrap() > 0);
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let port = args.next().unwrap().parse::<u16>().unwrap();
    let case = args.next().unwrap();
    assert!(matches!(
        case.as_str(),
        "small"
            | "images"
            | "heavy"
            | "dom"
            | "burst"
            | "motion"
            | "unique"
            | "mixed"
            | "pixels"
            | "dense"
            | "inspect"
    ));
    let n = args.next().unwrap().parse::<usize>().unwrap();
    let batches = args.next().unwrap().parse::<usize>().unwrap();
    assert!((1..=8).contains(&n) && (1..=20).contains(&batches));
    let browser = Browser::builder().timeout_secs(30).launch()?;
    checkpoint(json!({"phase":"idle","pages":browser.page_count()?}));
    for batch in 0..batches {
        let start = Instant::now();
        let mut pages = Vec::with_capacity(n);
        for _ in 0..n {
            pages.push(browser.new_page()?);
        }
        let reads = pages
            .iter()
            .enumerate()
            .map(|(i, page)| {
                let url = format!("http://127.0.0.1:{port}/doc/{case}/{}", batch * n + i);
                page.as_async().read(&url)
            })
            .collect::<Vec<_>>();
        let docs = reads
            .into_iter()
            .map(|t| t.block())
            .collect::<Result<Vec<_>>>()?;
        if case == "motion" {
            for page in &pages {
                assert_eq!(page.evaluate::<u32>("window.motion")?, 60);
            }
        }
        let read_ms = start.elapsed().as_secs_f64() * 1000.;
        let complex = matches!(
            case.as_str(),
            "heavy"
                | "dom"
                | "burst"
                | "motion"
                | "unique"
                | "mixed"
                | "pixels"
                | "dense"
                | "inspect"
        );
        let side = if case == "dom" { 64 } else { 1024 };
        let images = if case == "small" { 0 } else { 24 };
        let mut digest = 0;
        for (i, d) in docs.iter().enumerate() {
            assert_eq!(d.title, format!("test-{}", batch * n + i));
            assert!(d.text.contains("ready-7"));
            assert_eq!(d.actions().count(), if complex { 2000 } else { 0 });
            assert!(pages[i].evaluate::<bool>(&format!(
                "document.images.length==={images} && Array.from(document.images).every(x=>x.complete&&x.naturalWidth==={side}&&x.naturalHeight==={side}) && getComputedStyle(document.querySelector('main')).color==='rgb(5, 15, 25)'"
            ))?);
            if case == "inspect" {
                assert!(pages[i].evaluate::<bool>(
                    r#"(() => {
                    const c=document.createElement('canvas');
                    c.width=c.height=1024;
                    const ctx=c.getContext('2d');
                    return Array.from(document.images).every((img,i)=>{
                        ctx.drawImage(img,0,0);
                        return [[0,0],[1023,0],[0,1023],[1023,1023],[513,319]].every(([x,y])=>{
                            const [r,g,b,a]=ctx.getImageData(x,y,1,1).data;
                            return r===((x+i)&255) && g===(y&255) && b===(y>>8) && a===255;
                        });
                    });
                })()"#
                )?);
            }
            if case == "pixels" {
                // Separate correctness run: canvas allocations do not enter timed jobs.
                assert!(pages[i].evaluate::<bool>(
                    r#"(() => {
                    const c=document.createElement('canvas');
                    c.width=c.height=1;
                    const ctx=c.getContext('2d');
                    return Array.from(document.images).every((img,i)=>{
                        ctx.drawImage(img,0,0);
                        const [r,g,b,a]=ctx.getImageData(0,0,1,1).data;
                        return r===10+i && g===70 && b===190 && a===255;
                    });
                })()"#
                )?);
            }
            if complex {
                assert!(d.markdown.contains("Open 1999"));
            }
            digest += d.text.len() + d.markdown.len() + d.nodes.len();
        }
        checkpoint(
            json!({"phase":"loaded","batch":batch,"read_ms":read_ms,"digest":digest,"pages":browser.page_count()?}),
        );
        drop(docs);
        let closing = Instant::now();
        for page in pages {
            page.close()?;
        }
        assert_eq!(browser.page_count()?, 1);
        let closed = Instant::now();
        checkpoint(
            json!({"phase":"closed","batch":batch,"close_ms":closing.elapsed().as_secs_f64()*1000.}),
        );
        if batch + 1 == batches {
            for t in [250, 2000] {
                std::thread::sleep(Duration::from_millis(t).saturating_sub(closed.elapsed()));
                checkpoint(
                    json!({"phase":format!("idle{t}"),"batch":batch,"pages":browser.page_count()?,"since_close_ms":closed.elapsed().as_millis()}),
                );
            }
        }
    }
    Ok(())
}
