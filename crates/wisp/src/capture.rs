use crate::{AsyncPage, Document, Error, ErrorKind, Locator, Mode, Result, json};
use std::{
    marker::PhantomData,
    sync::atomic::{AtomicU64, Ordering},
};

pub struct Capture<M> {
    page: AsyncPage,
    text: bool,
    markdown: bool,
    semantic: bool,
    mode: PhantomData<M>,
}

impl<M: Mode> Capture<M> {
    pub(crate) fn new(page: AsyncPage) -> Self {
        Self {
            page,
            text: false,
            markdown: false,
            semantic: false,
            mode: PhantomData,
        }
    }
    pub fn text(mut self) -> Self {
        self.text = true;
        self
    }
    pub fn markdown(mut self) -> Self {
        self.markdown = true;
        self
    }
    pub fn semantic(mut self) -> Self {
        self.semantic = true;
        self
    }
    fn expression(&self, key: Option<&str>) -> String {
        let options = json!({"wantText":self.text,"wantMarkdown":self.markdown,"wantNodes":self.semantic,"key":key});
        let f = include_str!("document.js")
            .trim_end()
            .strip_suffix("()")
            .expect("snapshot IIFE");
        format!("{f}({options})")
    }
    pub fn send(self) -> M::Output<Document> {
        M::finish(self.page.evaluate(&self.expression(None)))
    }
    pub(crate) fn snapshot(self) -> M::Output<Snapshot<M>> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let key = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let expr = self.expression(Some(&key));
        M::finish(self.page.evaluate(&expr).map(move |document| {
            Ok(Snapshot {
                document,
                key,
                page: self.page,
                mode: PhantomData,
            })
        }))
    }
}
/// Only the newest interactive snapshot is valid in a document.
pub struct Snapshot<M> {
    pub document: Document,
    page: AsyncPage,
    key: String,
    mode: PhantomData<M>,
}
impl<M: Mode> Snapshot<M> {
    pub fn compact(&self) -> String {
        use std::fmt::Write;
        let mut output = format!("{}\n", self.document.title);
        for (i, n) in self.document.actions() {
            let _ = writeln!(&mut output, "[{i}] {} {:?}", n.role, n.name);
        }
        output
    }
    pub fn json(&self) -> Result<String> {
        let doc = &self.document;
        let actions: Vec<_> = doc
            .actions()
            .map(|(id, n)| json!({"id":id,"name":n.name,"rect":n.rect,"role":n.role}))
            .collect();
        Ok(
            json!({"title":doc.title,"url":doc.url,"markdown":doc.markdown,"actions":actions})
                .to_string(),
        )
    }
    pub fn element(&self, index: usize) -> Result<Locator<M>> {
        if !self.document.nodes.get(index).is_some_and(|n| n.actionable) {
            return Err(Error::new(
                ErrorKind::Input,
                "not an actionable snapshot index",
            ));
        }
        Ok(Locator::bound(self.page.clone(), self.key.clone(), index))
    }
}
