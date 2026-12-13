use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use wisp::{Browser, Fingerprint, GotoOptions, MediaKind, WaitUntil};

const PX: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";

fn wav_bytes() -> Vec<u8> {
    let mut o = vec![0u8; 46];
    o[0..4].copy_from_slice(b"RIFF");
    o[4..8].copy_from_slice(&38u32.to_le_bytes());
    o[8..12].copy_from_slice(b"WAVE");
    o[12..16].copy_from_slice(b"fmt ");
    o[16..20].copy_from_slice(&16u32.to_le_bytes());
    o[20..22].copy_from_slice(&1u16.to_le_bytes());
    o[22..24].copy_from_slice(&1u16.to_le_bytes());
    o[24..28].copy_from_slice(&8000u32.to_le_bytes());
    o[28..32].copy_from_slice(&16000u32.to_le_bytes());
    o[32..34].copy_from_slice(&2u16.to_le_bytes());
    o[34..36].copy_from_slice(&16u16.to_le_bytes());
    o[36..40].copy_from_slice(b"data");
    o[40..44].copy_from_slice(&2u32.to_le_bytes());
    o
}

fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut i = 0;
    while i < bytes.len() {
        let b0 = bytes[i];
        let b1 = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
        let b2 = if i + 2 < bytes.len() { bytes[i + 2] } else { 0 };
        out.push(T[(b0 >> 2) as usize] as char);
        out.push(T[(((b0 & 3) << 4) | (b1 >> 4)) as usize] as char);
        if i + 1 < bytes.len() {
            out.push(T[(((b1 & 15) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < bytes.len() {
            out.push(T[(b2 & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    out
}

fn serve() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().unwrap().port();
    let wav = wav_bytes();
    thread::spawn(move || {
        for incoming in listener.incoming() {
            let Ok(mut s) = incoming else { continue };
            let mut buf = [0u8; 2048];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]);
            let (ct, body): (&str, &[u8]) = if req.contains(" /login") {
                ("application/json", br#"{"code":0,"data":{"token":"abc"}}"#)
            } else if req.contains(" /clip.webm") {
                ("video/webm", b"\x1aE\xdf\xa3fake-webm")
            } else if req.contains(" /tone.wav") {
                ("audio/wav", wav.as_slice())
            } else {
                ("text/plain", b"ok")
            };
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(body);
        }
    });
    port
}

fn main() -> Result<(), wisp::Error> {
    let mut page = Browser::builder()
        .fingerprint(Fingerprint::chrome_win())
        .launch()?;
    page.trace().enable()?;

    let wav = wav_bytes();
    let audio_url = format!("data:audio/wav;base64,{}", b64(&wav));
    let html = format!(
        "data:text/html,<!doctype html><html><body>\
<img id=px src='{PX}'>\
<canvas id=c width=8 height=8></canvas>\
<audio id=a src='{audio_url}'></audio>\
<script>window.__ua=navigator.userAgent;window.__lang=navigator.language;</script>\
<p id=x>ok</p></body></html>"
    );
    page.open_with(
        &html,
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    page.eval(
        "(() => { const c=document.getElementById('c'); const x=c.getContext('2d'); x.fillRect(0,0,8,8); return c.toDataURL(); })()",
    )?;
    page.eval(
        "(() => { const C=window.OfflineAudioContext||window.webkitOfflineAudioContext; const ctx=new C(1,128,44100); return ctx.startRendering(); })()",
    )?;

    let t = page.trace();
    for m in t.media() {
        eprintln!("media {} {:?} {} bytes={}", m.id, m.kind, m.source, m.bytes);
    }
    assert!(
        t.env().was_read("navigator.userAgent"),
        "env reads: {:?}",
        t.env()
            .reads()
            .iter()
            .map(|a| a.api.as_str())
            .collect::<Vec<_>>()
    );
    let media = t.media();
    assert!(
        media.iter().any(|m| m.kind == MediaKind::Image
            && m.decoded().is_some_and(|b| b.starts_with(b"\x89PNG"))),
        "expected PNG in media: {:?}",
        media
            .iter()
            .map(|m| (&m.kind, &m.source, &m.mime))
            .collect::<Vec<_>>()
    );
    assert!(
        media
            .iter()
            .any(|m| m.kind == MediaKind::Audio
                && m.decoded().is_some_and(|b| b.starts_with(b"RIFF"))),
        "expected WAV in media: {:?}",
        media
            .iter()
            .map(|m| (&m.kind, &m.source, &m.mime))
            .collect::<Vec<_>>()
    );
    drop(t);

    let port = serve();
    page.open_with(
        &format!("http://127.0.0.1:{port}/login?q=1"),
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    {
        let t = page.trace();
        let req = t.request("**/login")?;
        assert_eq!(req.query("q")?, "1");
        let res = t.response("**/login")?;
        assert_eq!(res.status, 200);
        assert_eq!(res.json("data.token")?, "abc");
        assert_eq!(res.json("code")?, "0");
    }

    page.open_with(
        &format!(
            "data:text/html,<!doctype html><video id=v src='http://127.0.0.1:{port}/clip.webm'></video><audio id=a src='http://127.0.0.1:{port}/tone.wav'></audio>"
        ),
        GotoOptions {
            timeout_ms: 8_000,
            wait_until: WaitUntil::Load,
        },
    )?;
    page.pump(400)?;
    let listed = page.medias()?;
    assert!(
        listed.contains("clip.webm") || listed.contains("video"),
        "expected video in medias(): {listed}"
    );
    let file = page.media_file("video")?;
    assert!(
        file.starts_with(b"\x1aE\xdf\xa3") || file.windows(4).any(|w| w == b"ftyp"),
        "expected video file bytes, len={}",
        file.len()
    );
    let t = page.trace();
    let media = t.media();
    assert!(
        media.iter().any(|m| m.kind == MediaKind::Video
            || m.mime.contains("video")
            || m.url.contains("clip.webm")),
        "expected video in media: {:?}",
        media
            .iter()
            .map(|m| (&m.kind, &m.source, &m.mime, &m.url))
            .collect::<Vec<_>>()
    );
    println!("TRACE PASS");
    Ok(())
}
