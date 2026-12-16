//! Replacing a disabled target must never redirect the queued click to its replacement.
use wisp::{Browser, By, ErrorKind, Result};

#[test]
fn re_resolve_during_wait_and_press_named_key() -> Result<()> {
    let page = Browser::builder().timeout_ms(3000).launch()?;
    page.evaluate::<()>(r#"(()=>{
        document.body.innerHTML='<section><button disabled>Confirm</button></section><input id="text">';
        const first=document.querySelector('button');
        window.clicks=[];
        document.addEventListener('click',event=>{
            if(event.isTrusted && event.target.localName==='button') clicks.push(event.target.textContent);
        });
        document.addEventListener('keydown',e=>{if(e.isTrusted)window.lastKey=e.key;});
        // Mutation starts during the first resolution, not before the SDK issues the action.
        const get=Element.prototype.getClientRects;
        first.getClientRects=function(){
            setTimeout(()=>{
                const wrong=document.createElement("button");
                wrong.textContent="Delete";
                first.replaceWith(wrong);
                const right=document.createElement("button");
                right.textContent="Confirm";
                wrong.after(right);
            },20);
            return get.call(this);
        };
    })()"#)?;
    page.find("section").find(By::text("Confirm")).click()?;
    page.wait_script("clicks.length>0", 1000)?;
    assert_eq!(page.evaluate::<Vec<String>>("clicks")?, ["Confirm"]);
    page.fill("#text", "rust")?;
    page.press("Enter")?;
    page.wait_script("window.lastKey==='Enter'", 1000)?;
    assert_eq!(page.press("NotAKey").unwrap_err().kind, ErrorKind::Input);
    assert_eq!(
        page.evaluate::<String>("document.querySelector('#text').value")?,
        "rust"
    );
    Ok(())
}
