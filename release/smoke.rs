use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};
use wisp::Browser;

#[derive(wisp::Extract)]
#[wisp(selector = ".item")]
struct Item {
    #[wisp(text = "b")]
    name: String,
}

fn main() -> wisp::Result<()> {
    let server = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    thread::spawn(move || {
        for mut socket in server.incoming().flatten() {
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            let mut request = String::new();
            if reader.read_line(&mut request).unwrap_or_default() == 0 {
                continue;
            }
            if !reader
                .lines()
                .map_while(std::result::Result::ok)
                .any(|line| line.is_empty())
            {
                continue;
            }
            let status = if request.starts_with("GET /missing ") {
                "404 Not Found"
            } else {
                "200 OK"
            };
            let body = "<!doctype html><title>Wisp</title><main class=item><b>ready</b></main>";
            let _ = write!(
                socket,
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
        }
    });
    let browser = Browser::new()?;
    let page = browser.open_page(&base)?;
    assert_eq!(page.last_nav()?.status, Some(200));
    assert_eq!(page.select_all::<Item>()?[0].name, "ready");
    assert_eq!(browser.read(&base)?.title, "Wisp");
    assert_eq!(
        browser
            .read(&format!("{base}/missing"))
            .unwrap_err()
            .status(),
        Some(404)
    );
    assert_eq!(page.evaluate::<i32>("20 + 22")?, 42);
    println!("wisp-browser: 200 / 404, read, Extract, JavaScript OK");
    Ok(())
}
