//! Projected reads keep document order and avoid scanning a non-interactive tail.
use wisp::{Browser, Result};

#[test]
fn projected_labels_and_indices_match_the_full_document() -> Result<()> {
    let page = Browser::new()?;
    page.evaluate::<()>(
        r#"(() => {
            document.body.innerHTML = `
              <main><h1>Catalog</h1><ul><li>First</li></ul>
                <article><input type="checkbox" aria-label="Check">
                <p style="visibility:hidden">concealed<span style="visibility:visible">restored</span></p>
                <button disabled>Disabled</button>
                <div role="button"><span>Open</span> <b>item</b></div></article>
                <section id="tail"><ul><li>After</li></ul></section>
              </main>`;
            const style = window.getComputedStyle;
            window.tailReads = 0;
            window.getComputedStyle = function(el, ...args) {
                if (el.id === "tail") window.tailReads++;
                return style.call(window, el, ...args);
            };
        })()"#,
    )?;
    let actions = page.actions()?;
    assert_eq!(page.evaluate::<u32>("window.tailReads")?, 0);
    let full = page.document()?;
    assert!(page.evaluate::<u32>("window.tailReads")? > 0);
    assert_eq!(
        actions,
        full.actions().map(|(_, n)| n.clone()).collect::<Vec<_>>()
    );
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[0].role, "checkbox");
    assert_eq!(actions[1].name, "Open item");
    assert!(full.text.contains("restored") && full.text.contains("After"));
    assert!(!full.text.contains("concealed"));
    let text = page.capture().text().markdown().send()?;
    assert_eq!(text.text, full.text);
    assert_eq!(text.markdown, full.markdown);
    assert!(text.nodes.is_empty());
    page.evaluate::<()>(
        "void (document.body.innerHTML='<main><article><div role=button>Outer <span role=link>Inner</span> suffix</div><p>tail</p></article></main>')",
    )?;
    let nested = page.actions()?;
    assert_eq!(nested[0].name, "Outer Inner suffix");
    assert_eq!(nested[1].name, "Inner");
    let doc = page.document()?;
    assert_eq!(
        nested,
        doc.actions().map(|(_, n)| n.clone()).collect::<Vec<_>>()
    );
    let object = wisp::json!(doc);
    assert!(object["nodes"][0]["rect"]["width"].is_number());
    assert_eq!(object["nodes"][0]["role"], "main");
    page.evaluate::<()>("void (document.body.innerHTML='<main><h1>No controls</h1></main>')")?;
    assert!(page.actions()?.is_empty());
    page.evaluate::<()>(
        r#"void (document.body.innerHTML=`<main>
          <fieldset disabled><button>Hidden control</button></fieldset>
          <div aria-disabled="true"><button>Blocked</button></div>
          <section inert><button>Inert</button></section>
          <button aria-label="Open"><span>  A   B </span></button>
          <p>one  <span>two</span>  * _</p><p>three</p>
        </main>`)"#,
    )?;
    let full = page.document()?;
    assert_eq!(
        full.actions()
            .map(|(_, v)| v.name.as_str())
            .collect::<Vec<_>>(),
        ["Open"]
    );
    assert!(full.text.contains("one two * _\nthree"), "{:?}", full.text);
    assert!(full.markdown.contains(r"one two \* \_"));
    assert_eq!(
        page.actions()?,
        full.actions().map(|(_, n)| n.clone()).collect::<Vec<_>>()
    );
    page.evaluate::<()>("void (document.querySelector('fieldset').disabled=false)")?;
    assert!(page.actions()?.iter().any(|n| n.name == "Hidden control"));
    page.evaluate::<()>(
        r#"void document.body.insertAdjacentHTML('afterbegin', '<button>Other</button>'.repeat(12))"#,
    )?;
    let many = page.actions()?;
    assert_eq!(many.len(), 14);
    assert!(
        !many
            .iter()
            .any(|n| n.name == "Blocked" || n.name == "Inert")
    );
    Ok(())
}
