//! Two businesses, two processes. Cookie jars do not cross.
//!
//! ```text
//! cargo run --example fleet
//! ```

use wisp::{json, BusinessOpts, Fingerprint, Fleet};

fn main() {
    if wisp::enter_worker() {
        return;
    }
    match run() {
        Ok(()) => println!("FLEET=pass"),
        Err(err) => {
            eprintln!("FLEET=error {err}");
            std::process::exit(1);
        }
    }
}

fn run() -> Result<(), wisp::Error> {
    let fleet = Fleet::new();
    let shop = fleet.business("shop", BusinessOpts::default())?;
    let pay = fleet.business(
        "pay",
        BusinessOpts::default().fingerprint(Fingerprint::chrome_win_rtx3060()),
    )?;
    shop.add_cookies("shop.example", json!({ "sid": "shop-only" }))?;
    let jar = pay.cookies()?;
    if jar.contains("shop-only") {
        return Err(wisp::Error {
            kind: wisp::ErrorKind::Internal,
            message: "pay saw shop cookies".into(),
        });
    }
    shop.open("data:text/html,<!doctype html><p>shop</p>")?;
    pay.open("data:text/html,<!doctype html><p>pay</p>")?;
    let shop_cores = shop.eval_json("navigator.hardwareConcurrency")?;
    let pay_cores = pay.eval_json("navigator.hardwareConcurrency")?;
    println!(
        "shop pid={} cores={shop_cores} pay pid={} cores={pay_cores}",
        shop.pid(),
        pay.pid()
    );
    if shop.pid() == pay.pid() || shop_cores == pay_cores {
        return Err(wisp::Error {
            kind: wisp::ErrorKind::Internal,
            message: format!("expected two processes, shop={shop_cores} pay={pay_cores}"),
        });
    }
    Ok(())
}
