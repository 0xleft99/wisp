use wisp::Browser;

fn main() -> Result<(), wisp::Error> {
    let mut page = Browser::launch()?;
    page.open("https://example.com")?;
    println!("url: {}", page.url()?);
    println!("title: {}", page.title()?);
    Ok(())
}
