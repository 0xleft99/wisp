//! Seed stability is tested across independent Servo processes, not mocked contexts.
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::Command,
};
use wisp::{Browser, Fingerprint, Value, json};

const PAGE: &str = r#"<!doctype html><head><script>
function observe(){
  const c=document.createElement('canvas');
  c.width=32;c.height=4;
  const ctx=c.getContext('2d');
  ctx.fillStyle='rgb(100,100,100)';
  ctx.fillRect(0,0,32,4);
  const pixels=()=>Array.from(ctx.getImageData(0,0,32,4).data).filter((_,i)=>i%4===0);
  const value={pixels:pixels(),repeat:pixels(),unsupported:window.__wispFixture.unsupported};
  if (typeof AudioBuffer==="function") {
    const b=new AudioBuffer({numberOfChannels:1,length:32,sampleRate:44100});
    value.audio=Array.from(b.getChannelData(0));
    value.again=Array.from(b.getChannelData(0));
  }
  const gl=document.createElement('canvas').getContext('webgl');
  if(gl) {
    value.gl=[gl.getParameter(gl.VENDOR),gl.getParameter(gl.RENDERER)];
    const ext=gl.getExtension('WEBGL_debug_renderer_info');
    if(ext)value.debug=[gl.getParameter(ext.UNMASKED_VENDOR_WEBGL),gl.getParameter(ext.UNMASKED_RENDERER_WEBGL)];
  }
  return value;
}
try {window.observation=observe()} catch(e) {window.observation={error:String(e)}}
</script></head><body>fixture</body>"#;

#[test]
fn child() -> wisp::Result<()> {
    let Ok(seed) = std::env::var("WISP_MEDIA_FIXTURE") else {
        return Ok(());
    };
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            for line in BufReader::new(&stream).lines().map_while(|v| v.ok()) {
                if line.is_empty() {
                    break;
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                PAGE.len(),
                PAGE
            );
        }
    });
    let fp = Fingerprint::new()
        .canvas_seed(seed.parse().unwrap())
        .webgl_vendor("Fixture")
        .webgl_renderer("A")
        .webgl_unmasked_vendor("Fixture2")
        .webgl_unmasked_renderer("B");
    let b = Browser::builder().fingerprint(fp).spawn()?;
    b.open(&url).block()?;
    let v: Value = b.evaluate("window.observation").block()?;
    assert!(v.get("error").is_none(), "{v}");
    assert_eq!(v["pixels"].as_array().unwrap().len(), 128);
    assert_eq!(v["pixels"], v["repeat"]);
    if v.get("audio").is_some() {
        assert_eq!(v["audio"], v["again"]);
    }
    if v.get("gl").is_some() {
        assert_eq!(v["gl"], json!(["Fixture", "A"]));
    }
    if v.get("debug").is_some() {
        assert_eq!(v["debug"], json!(["Fixture2", "B"]));
    }
    println!("READBACK={v}");
    Ok(())
}

fn run(seed: u64) -> Value {
    let p = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture"])
        .env("WISP_MEDIA_FIXTURE", seed.to_string())
        .output()
        .unwrap();
    let s = String::from_utf8_lossy(&p.stdout);
    assert!(
        p.status.success(),
        "{s} {}",
        String::from_utf8_lossy(&p.stderr)
    );
    serde_json::from_str(s.split_once("READBACK=").unwrap().1.lines().next().unwrap()).unwrap()
}

#[test]
fn stable_seed() {
    let a = run(u64::MAX);
    assert_eq!(a, run(u64::MAX));
    let b = run(u64::MAX - 1);
    assert_ne!(a["pixels"], b["pixels"]);
    if a.get("audio").is_some() {
        assert_ne!(a["audio"], b["audio"]);
    } else {
        assert!(
            a["unsupported"]
                .as_array()
                .unwrap()
                .contains(&json!("getChannelData"))
        );
    }
    println!(
        "audio={} gl={} debug={} missing={}",
        a.get("audio").is_some(),
        a.get("gl").is_some(),
        a.get("debug").is_some(),
        a["unsupported"]
    );
}
