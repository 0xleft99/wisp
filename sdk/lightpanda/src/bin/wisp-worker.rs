fn main() {
    if let Err(err) = wisp::worker_main() {
        eprintln!("wisp-worker: {err}");
        std::process::exit(1);
    }
}
