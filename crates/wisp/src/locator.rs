use crate::{Error, ErrorKind, Page, Result, Task, json};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum By {
    Css(String),
    Text(String),
    Placeholder(String),
    Role(String, Option<String>),
}
impl From<&str> for By {
    fn from(s: &str) -> Self {
        Self::Css(s.into())
    }
}
impl From<String> for By {
    fn from(s: String) -> Self {
        Self::Css(s)
    }
}
impl By {
    pub fn css(s: impl Into<String>) -> Self {
        Self::Css(s.into())
    }
    pub fn text(s: impl Into<String>) -> Self {
        Self::Text(s.into())
    }
    pub fn role(role: impl Into<String>, name: Option<&str>) -> Self {
        Self::Role(role.into(), name.map(str::to_owned))
    }
    pub fn placeholder(s: impl Into<String>) -> Self {
        Self::Placeholder(s.into())
    }
    pub fn email() -> Self {
        Self::css("input[type=email]")
    }
    pub fn password() -> Self {
        Self::css("input[type=password]")
    }
    pub fn phone() -> Self {
        Self::css("input[type=tel]")
    }
    fn query(&self) -> String {
        match self {
            Self::Css(s) => format!("root.querySelector({})", json!(s)),
            Self::Text(t) => format!(
                "Array.from(root.querySelectorAll('*')).reverse().find(e=>e.innerText?.trim()==={} && e.getClientRects().length)",
                json!(t)
            ),
            Self::Placeholder(s) => format!(
                "Array.from(root.querySelectorAll('[placeholder]')).find(e=>e.placeholder==={})",
                json!(s)
            ),
            Self::Role(role, name) => format!(
                "Array.from(root.querySelectorAll('*')).find(e=>(e.getAttribute('role')||({{BUTTON:'button',A:'link',INPUT:'textbox'}})[e.tagName])==={} && ({}===null||(e.getAttribute('aria-label')||e.innerText||'').trim()==={}))",
                json!(role),
                json!(name),
                json!(name)
            ),
        }
    }
}

/// Read-only snapshot; live operations belong to Locator.
#[derive(Deserialize, Debug)]
pub struct Element(String, BTreeMap<String, String>);
impl Element {
    pub fn text(&self) -> &str {
        &self.0
    }
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.1.get(key).map(String::as_str)
    }
}
#[derive(Clone)]
pub struct Locator {
    page: Page,
    path: Vec<By>,
}
impl Locator {
    pub(crate) fn new(page: Page, by: By) -> Self {
        Self {
            page,
            path: vec![by],
        }
    }
    pub fn find(&self, by: impl Into<By>) -> Self {
        let mut child = self.clone();
        child.path.push(by.into());
        child
    }
    fn script(&self, result: &str) -> String {
        let mut js = String::from("(()=>{let root=document;");
        for by in &self.path {
            js.push_str(&format!("root={};if(!root)return null;", by.query()));
        }
        js.push_str(result);
        js.push_str("})()");
        js
    }
    pub fn wait(&self, ms: u32) -> Result<()> {
        self.page.wait_script(&self.script("return root.getClientRects().length>0 && getComputedStyle(root).visibility==='visible'"),ms)
    }
    pub fn text(&self) -> Result<String> {
        self.wait(0)?;
        self.page.evaluate(&self.script("return root.innerText"))
    }
    pub fn attr(&self, key: &str) -> Result<Option<String>> {
        self.wait(0)?;
        self.page
            .evaluate(&self.script(&format!("return root.getAttribute({})", json!(key))))
    }
    pub fn click(&self) -> Result<()> {
        AsyncLocator(self.clone()).click().block()
    }
    pub fn fill(&self, value: &str) -> Result<()> {
        AsyncLocator(self.clone()).fill(value).block()
    }
}
pub struct AsyncLocator(pub(crate) Locator);
impl AsyncLocator {
    fn action(&self, value: Option<String>) -> Task<()> {
        let loc = self.0.clone();
        Task::new(async move {
            let p = loc.page.as_async();
            p.wait_script(&loc.script("return root.getClientRects().length>0"), 0)
                .await?;
            let selector=p.evaluate::<Option<String>>(&loc.script("const path=[];while(root){let n=1,s=root;while((s=s.previousElementSibling))n++;path.unshift(':nth-child('+n+')');root=root.parentElement;}return path.join('>')")).await?
                .ok_or_else(||Error::new(ErrorKind::Input,"element detached"))?;
            if let Some(text) = value {
                p.fill(&selector, &text).await
            } else {
                p.click(&selector).await
            }
        })
    }
    pub fn click(&self) -> Task<()> {
        self.action(None)
    }
    pub fn fill(&self, value: &str) -> Task<()> {
        self.action(Some(value.into()))
    }
}
