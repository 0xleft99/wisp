use crate::{AsyncPage, Error, ErrorKind, Mode, Result, Task, Value, decode, json};
use serde::{Serialize, de::DeserializeOwned};
use std::marker::PhantomData;

/// The derive emits a schema and a local row decoder; the engine receives one query.
pub trait Extract: Sized + 'static {
    const ROOT: &'static str;
    fn fields() -> Vec<Field>;
    fn from_row(row: Value) -> Result<Self>;
}

#[derive(Serialize)]
pub struct Field {
    name: String,
    selector: String,
    attr: Option<String>,
}

impl Field {
    pub fn new(name: &str, selector: &str, attr: Option<&str>) -> Self {
        Self {
            name: name.into(),
            selector: selector.into(),
            attr: attr.map(str::to_owned),
        }
    }
}

#[doc(hidden)]
pub fn field_value<T: DeserializeOwned>(row: &Value, field: &str) -> Result<T> {
    let v = &row[field];
    // Text extraction preserves strings. Only attempt typed JSON for non-string fields.
    serde_json::from_value(v.clone()).or_else(|e| {
        v.as_str()
            .and_then(|s| serde_json::from_str(s.trim()).ok())
            .ok_or_else(|| Error::new(ErrorKind::Invalid, format!("field {field}: {e}")))
    })
}

pub struct Extraction<M> {
    page: AsyncPage,
    root: String,
    fields: Vec<Field>,
    mode: PhantomData<M>,
}
impl<M: Mode> Extraction<M> {
    pub(crate) fn new(page: AsyncPage, root: &str) -> Self {
        Self {
            page,
            root: root.into(),
            fields: Vec::new(),
            mode: PhantomData,
        }
    }
    pub fn text(mut self, name: &str, selector: &str) -> Self {
        self.fields.push(Field::new(name, selector, None));
        self
    }
    pub fn attr(mut self, name: &str, selector: &str, key: &str) -> Self {
        self.fields.push(Field::new(name, selector, Some(key)));
        self
    }
    fn rows(self, one: bool) -> Task<Value> {
        let args = json!([self.root, self.fields, one]);
        self.page
            .evaluate(&format!("({})({args})", include_str!("extract.js")))
    }
    pub fn one<T: DeserializeOwned + 'static>(self) -> M::Output<T> {
        M::finish(self.rows(true).map(|v| decode(first(v)?)))
    }
    pub fn all<T: DeserializeOwned + 'static>(self) -> M::Output<Vec<T>> {
        M::finish(self.rows(false).map(decode))
    }
    pub fn json(self) -> M::Output<Value> {
        M::finish(self.rows(false))
    }
    pub(crate) fn typed<T: Extract>(page: AsyncPage) -> Self {
        Self {
            fields: T::fields(),
            ..Self::new(page, T::ROOT)
        }
    }
    pub(crate) fn select<T: Extract>(self) -> M::Output<T> {
        M::finish(self.rows(true).map(|v| T::from_row(first(v)?)))
    }
    pub(crate) fn select_all<T: Extract>(self) -> M::Output<Vec<T>> {
        M::finish(self.rows(false).map(|v| {
            decode::<Vec<Value>>(v)?
                .into_iter()
                .map(T::from_row)
                .collect()
        }))
    }
}
fn first(v: Value) -> Result<Value> {
    decode::<Vec<Value>>(v)?
        .into_iter()
        .next()
        .ok_or_else(|| Error::new(ErrorKind::Invalid, "no matching row"))
}
