//! Two worker processes. Skips when the engine is not linked.

use wisp::{json, BusinessOpts, ErrorKind, Fingerprint, Fleet};

#[test]
fn two_businesses_do_not_share_a_process() {
    let fleet = Fleet::new();
    let shop = match fleet.business("shop", BusinessOpts::default()) {
        Ok(biz) => biz,
        Err(err) => {
            if engine_missing(&err) {
                return;
            }
            panic!("{err}");
        }
    };
    let pay = fleet
        .business(
            "pay",
            BusinessOpts::default().fingerprint(Fingerprint::chrome_win_rtx3060()),
        )
        .unwrap_or_else(|err| panic!("{err}"));

    assert_ne!(shop.pid(), pay.pid());
    let again = fleet.business("shop", BusinessOpts::default()).unwrap();
    assert_eq!(again.pid(), shop.pid());

    shop.add_cookies("shop.example", json!({ "sid": "shop-only" }))
        .unwrap();
    let foreign = pay.cookies().unwrap();
    assert!(!foreign.contains("shop-only"), "pay jar leaked: {foreign}");
    let own = shop.cookies().unwrap();
    assert!(own.contains("shop-only"), "{own}");

    shop.open("data:text/html,<!doctype html><p>shop</p>")
        .unwrap();
    pay.open("data:text/html,<!doctype html><p>pay</p>")
        .unwrap();

    let (shop_cores, pay_cores) = std::thread::scope(|scope| {
        let a = scope.spawn(|| shop.eval_json("navigator.hardwareConcurrency"));
        let b = scope.spawn(|| pay.eval_json("navigator.hardwareConcurrency"));
        (a.join().unwrap().unwrap(), b.join().unwrap().unwrap())
    });
    assert!(shop_cores.contains('8'), "{shop_cores}");
    assert!(pay_cores.contains("12"), "{pay_cores}");
    assert!(fleet.has("shop") && fleet.has("pay"));
    assert_eq!(fleet.names().len(), 2);
}

fn engine_missing(err: &wisp::Error) -> bool {
    if err.kind == ErrorKind::Invalid {
        return false;
    }
    let m = err.to_string();
    m.contains("not linked") || m.contains("no native") || m.contains("Windows")
}
