use crate::{AsyncPage, Error, ErrorKind, Mode, Task, json};
use serde::{Serialize, de::DeserializeOwned};
use std::marker::PhantomData;

pub struct Storage<M>(
    pub(crate) AsyncPage,
    pub(crate) &'static str,
    pub(crate) PhantomData<M>,
);
impl<M: Mode> Storage<M> {
    pub fn set(&self, k: &str, v: &str) -> M::Output<()> {
        M::finish(
            self.0
                .evaluate(&format!("{}.setItem({},{})", self.1, json!(k), json!(v))),
        )
    }
    fn value(&self, k: &str) -> Task<Option<String>> {
        self.0
            .evaluate(&format!("{}.getItem({})", self.1, json!(k)))
    }
    pub fn get(&self, k: &str) -> M::Output<Option<String>> {
        M::finish(self.value(k))
    }
    pub fn has(&self, k: &str) -> M::Output<bool> {
        M::finish(self.value(k).map(|v| Ok(v.is_some())))
    }
    pub fn remove(&self, k: &str) -> M::Output<()> {
        M::finish(
            self.0
                .evaluate(&format!("{}.removeItem({})", self.1, json!(k))),
        )
    }
    pub fn keys(&self) -> M::Output<Vec<String>> {
        M::finish(self.0.evaluate(&format!(
            "Array.from({{length:{0}.length}},(_,i)=>{0}.key(i))",
            self.1
        )))
    }
    pub fn len(&self) -> M::Output<usize> {
        M::finish(self.0.evaluate(&format!("{}.length", self.1)))
    }
    pub fn is_empty(&self) -> M::Output<bool> {
        M::finish(self.0.evaluate(&format!("{}.length===0", self.1)))
    }
    pub fn set_json(&self, k: &str, v: &impl Serialize) -> M::Output<()> {
        match serde_json::to_string(v) {
            Ok(s) => self.set(k, &s),
            Err(e) => M::finish(Task::new(async move {
                Err(Error::new(ErrorKind::Invalid, e.to_string()))
            })),
        }
    }
    pub fn get_json<T: DeserializeOwned + 'static>(&self, k: &str) -> M::Output<T> {
        M::finish(self.value(k).map(|s| {
            serde_json::from_str(s.as_deref().unwrap_or("null"))
                .map_err(|e| Error::new(ErrorKind::Invalid, e.to_string()))
        }))
    }
}

pub struct Cookies<M>(pub(crate) AsyncPage, pub(crate) PhantomData<M>);
impl<M: Mode> Cookies<M> {
    pub fn set(&self, name: &str, value: &str) -> M::Output<()> {
        if name.is_empty()
            || name
                .bytes()
                .any(|c| !c.is_ascii_alphanumeric() && !b"_-.".contains(&c))
            || value.bytes().any(|c| c.is_ascii_control() || c == b';')
        {
            return M::finish(Task::new(async {
                Err(Error::new(ErrorKind::Invalid, "invalid cookie"))
            }));
        }
        let cookie = format!("{name}={value}; Path=/");
        M::finish(
            self.0
                .evaluate(&format!("void(document.cookie={})", json!(cookie))),
        )
    }
    pub fn get(&self, name: &str) -> M::Output<Option<String>> {
        M::finish(self.0.evaluate(&format!("document.cookie.split(';').map(s=>s.trim()).find(s=>s.startsWith({0}+'='))?.slice({0}.length+1)??null",json!(name))))
    }
}
