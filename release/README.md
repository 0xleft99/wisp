# wisp-browser

A headless Servo browser embedded in Rust applications. Install with
`cargo add wisp-browser`. The Rust library name is `wisp`.

```rust,no_run
use wisp::Browser;

fn main() -> wisp::Result<()> {
    let browser = Browser::new()?;
    let page = browser.read("http://127.0.0.1:8080/")?;
    println!("{}", page.title);
    Ok(())
}
```

The first build compiles a separate locked Servo workspace from the included
sources. It needs stable Rust, native Servo build prerequisites and access to
uncached dependencies. It does not edit your manifest or the registry.
No browser service, manual patching or separate preparation command is required.
The default runtime runs in process, not in a security sandbox.
See the [repository](https://github.com/0xleft99/wisp) for the local catalog
example, supported workflows and third-party notices.
