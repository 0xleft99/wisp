use crate::{AsyncPage, Blocking, Command, Deferred, Mode, Page, Task, decode, json};
use serde::{Deserialize, de::DeserializeOwned};
use std::{collections::BTreeMap, marker::PhantomData};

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
    fn all(&self) -> String {
        match self {
            Self::Css(s) => format!("Array.from(root.querySelectorAll({}))", json!(s)),
            Self::Text(t) => format!(
                "Array.from(root.querySelectorAll('*')).reverse().filter(e=>e.innerText?.trim()==={} && e.getClientRects().length)",
                json!(t)
            ),
            Self::Placeholder(s) => format!(
                "Array.from(root.querySelectorAll('[placeholder]')).filter(e=>e.placeholder==={})",
                json!(s)
            ),
            Self::Role(role, name) => format!(
                "Array.from(root.querySelectorAll('*')).filter(e=>(e.getAttribute('role')||({{BUTTON:'button',A:'link',INPUT:'textbox'}})[e.tagName])==={} && ({}===null||(e.getAttribute('aria-label')||e.innerText||'').trim()==={}))",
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
enum Step {
    Query(By),
    Index(Option<usize>),
    Frame,
    Shadow,
    Snapshot(String, usize),
}

/// Each terminal operation re-evaluates the path against the current document.
#[derive(Clone)]
pub struct Locator<M = Blocking> {
    page: AsyncPage,
    path: Vec<Step>,
    mode: PhantomData<M>,
}
pub type AsyncLocator = Locator<Deferred>;
pub(crate) const ENABLED: &str =
    "!root.matches(':disabled') && !root.closest('[aria-disabled=true],[inert]')";
pub(crate) const VISIBLE: &str = "root.getClientRects().length>0 && root.ownerDocument.defaultView.getComputedStyle(root).visibility==='visible' && !function(){for(let e=root;e;e=e.parentElement)if(e.ownerDocument.defaultView.getComputedStyle(e).opacity==='0')return true;return false}()";

macro_rules! shortcuts {
    ($ty:ty) => {
        pub fn by_text(&self, s: &str) -> $ty {
            self.find(crate::By::text(s))
        }
        pub fn by_placeholder(&self, s: &str) -> $ty {
            self.find(crate::By::placeholder(s))
        }
        pub fn by_role(&self, s: &str) -> $ty {
            self.find(crate::By::role(s, None))
        }
        pub fn button(&self, s: &str) -> $ty {
            self.find(crate::By::role("button", Some(s)))
        }
        pub fn link(&self, s: &str) -> $ty {
            self.find(crate::By::role("link", Some(s)))
        }
        pub fn email(&self) -> $ty {
            self.find(crate::By::email())
        }
        pub fn password(&self) -> $ty {
            self.find(crate::By::password())
        }
        pub fn phone(&self) -> $ty {
            self.find(crate::By::phone())
        }
        pub fn frame(&self, s: &str) -> $ty {
            self.find(s).step(Step::Frame)
        }
        pub fn shadow(&self, s: &str) -> $ty {
            self.find(s).step(Step::Shadow)
        }
    };
}
impl Page {
    shortcuts!(Locator);
}
impl AsyncPage {
    pub fn find(&self, by: impl Into<By>) -> AsyncLocator {
        Locator::new(self.clone(), by.into())
    }
    shortcuts!(AsyncLocator);
}
impl<M: Mode> Locator<M> {
    pub(crate) fn new(page: AsyncPage, by: By) -> Self {
        Self {
            page,
            path: vec![Step::Query(by)],
            mode: PhantomData,
        }
    }
    pub(crate) fn bound(page: AsyncPage, key: String, index: usize) -> Self {
        Self {
            page,
            path: vec![Step::Snapshot(key, index)],
            mode: PhantomData,
        }
    }
    fn step(&self, step: Step) -> Self {
        let mut path = self.clone();
        path.path.push(step);
        path
    }
    pub fn find(&self, by: impl Into<By>) -> Self {
        self.step(Step::Query(by.into()))
    }
    shortcuts!(Self);
    pub fn nth(&self, index: usize) -> Self {
        self.step(Step::Index(Some(index)))
    }
    pub fn first(&self) -> Self {
        self.nth(0)
    }
    pub fn last(&self) -> Self {
        self.step(Step::Index(None))
    }
    fn script(&self, tail: &str, missing: &str) -> String {
        self.compile(tail, missing, false)
    }
    fn collection(&self, tail: &str, missing: &str) -> String {
        self.compile(tail, missing, true)
    }
    fn compile(&self, tail: &str, missing: &str, collection: bool) -> String {
        let mut js = String::from("(()=>{let root=document,rows=[];");
        for (index, step) in self.path.iter().enumerate() {
            let all = match self.path.get(index + 1) {
                None => collection,
                Some(Step::Index(_)) => true,
                _ => false,
            };
            match step {
                Step::Query(By::Css(selector)) if !all=>js.push_str(&format!("root=root.querySelector({});",json!(selector))),
                Step::Query(by)=>js.push_str(&format!("rows={};root=rows[0];",by.all())),
                Step::Index(i)=>{
                    let pos=i.map_or_else(||"rows.length-1".into(),|v|v.to_string());
                    js.push_str(&format!("root=rows[{pos}];rows=root?[root]:[];"));
                }
                Step::Frame=>js.push_str("root=root.contentDocument;rows=[root];"),
                Step::Shadow=>js.push_str("root=root.shadowRoot;rows=[root];"),
                Step::Snapshot(key,index)=>js.push_str(&format!("root=window.__wispSnapshot?.get({},{index});if(!root)throw Error('stale snapshot');rows=[root];",json!(key))),
            }
            js.push_str(&format!("if(!root)return {missing};"));
        }
        js.push_str(tail);
        js.push_str("})()");
        js
    }
    pub(crate) fn state_script(&self, check: &str) -> String {
        self.script(&format!("return !!({check})"), "false")
    }
    fn state(&self, check: &str) -> M::Output<bool> {
        M::finish(self.page.evaluate(&self.state_script(check)))
    }
    pub fn exists(&self) -> M::Output<bool> {
        self.state("true")
    }
    pub fn visible(&self) -> M::Output<bool> {
        self.state(VISIBLE)
    }
    pub fn enabled(&self) -> M::Output<bool> {
        self.state(ENABLED)
    }
    pub fn editable(&self) -> M::Output<bool> {
        self.state(&format!("{ENABLED} && (root.isContentEditable || (root.matches('input:not([type=checkbox]):not([type=radio]):not([type=button]):not([type=submit]),textarea') && !root.readOnly))"))
    }
    pub fn checked(&self) -> M::Output<bool> {
        self.state("root.checked || root.getAttribute('aria-checked')==='true'")
    }
    pub fn wait(&self, ms: u32) -> M::Output<()> {
        M::finish(self.page.wait_script(&self.state_script(VISIBLE), ms))
    }
    pub fn count(&self) -> M::Output<usize> {
        M::finish(
            self.page
                .evaluate(&self.collection("return rows.length", "0")),
        )
    }
    pub fn texts(&self) -> M::Output<Vec<String>> {
        M::finish(
            self.page
                .evaluate(&self.collection("return rows.map(e=>e.innerText||'')", "[]")),
        )
    }
    pub fn attrs(&self, key: &str) -> M::Output<Vec<String>> {
        M::finish(self.page.evaluate(&self.collection(
            &format!(
                "return rows.map(e=>e.getAttribute({})).filter(x=>x!==null)",
                json!(key)
            ),
            "[]",
        )))
    }
    fn read<T: DeserializeOwned + 'static>(&self, expr: &str) -> M::Output<T> {
        let js = self.script(&format!("return ({VISIBLE})?[{expr}]:null"), "null");
        let result: Task<T> = self.page.request(Command::ReadElement(js), 0).map(|v| {
            let (field,): (T,) = decode(v)?;
            Ok(field)
        });
        M::finish(result)
    }
    pub fn text(&self) -> M::Output<String> {
        self.read("root.innerText")
    }
    pub fn attr(&self, key: &str) -> M::Output<Option<String>> {
        self.read(&format!("root.getAttribute({})", json!(key)))
    }
    pub fn src(&self) -> M::Output<Option<String>> {
        self.read("root.src??null")
    }
    pub fn href(&self) -> M::Output<Option<String>> {
        self.read("root.href??null")
    }
    pub fn value(&self) -> M::Output<String> {
        self.read("root.value??''")
    }
    pub fn html(&self) -> M::Output<String> {
        self.read("root.innerHTML")
    }
    pub fn click(&self) -> M::Output<()> {
        M::finish(
            self.page
                .request(Command::Click(self.script("return root;", "null")), 0)
                .map(decode),
        )
    }
    pub fn fill(&self, value: &str) -> M::Output<()> {
        M::finish(
            self.page
                .request(
                    Command::Fill(self.script("return root;", "null"), value.into()),
                    0,
                )
                .map(decode),
        )
    }
}
