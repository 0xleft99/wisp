//! First-class locators: CSS, text, attribute, XPath, role, relative.

use serde_json::json;

use crate::{Browser, Error, ErrorKind, Result};

/// Semantic form field. Completes in the IDE; JS matching stays inside the crate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Phone,
    Password,
    Sms,
    Email,
}

impl Field {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Phone => "phone",
            Self::Password => "password",
            Self::Sms => "sms",
            Self::Email => "email",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum By {
    Css(String),
    Text(String),
    Attr(String, String),
    Placeholder(String),
    Field(Field),
    XPath(String),
    Role {
        role: String,
        name: Option<String>,
    },
    Rel {
        from: String,
        kind: Rel,
        q: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rel {
    Parent,
    Child,
    Prev,
    Next,
    Before,
    After,
    Above,
    Below,
    Left,
    Right,
}

impl By {
    pub fn css(s: impl Into<String>) -> Self {
        Self::Css(s.into())
    }
    pub fn text(s: impl Into<String>) -> Self {
        Self::Text(s.into())
    }
    pub fn attr(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self::Attr(name.into(), value.into())
    }
    pub fn xpath(s: impl Into<String>) -> Self {
        Self::XPath(s.into())
    }
    pub fn placeholder(s: impl Into<String>) -> Self {
        Self::Placeholder(s.into())
    }
    pub fn field(field: Field) -> Self {
        Self::Field(field)
    }
    pub fn phone() -> Self {
        Self::Field(Field::Phone)
    }
    pub fn password() -> Self {
        Self::Field(Field::Password)
    }
    pub fn sms_code() -> Self {
        Self::Field(Field::Sms)
    }
    pub fn email() -> Self {
        Self::Field(Field::Email)
    }
    pub fn role(role: impl Into<String>, name: Option<impl Into<String>>) -> Self {
        Self::Role {
            role: role.into(),
            name: name.map(Into::into),
        }
    }

    /// `text=登录` `@name=user` `xpath://div` `role:button=提交` or CSS.
    /// Bare words without CSS syntax (`注册`, `获取验证码`) are text.
    pub fn parse(s: &str) -> Self {
        let s = s.trim();
        if let Some(rest) = s.strip_prefix("xpath:") {
            return Self::XPath(rest.to_string());
        }
        if let Some(rest) = s.strip_prefix("xpath=") {
            return Self::XPath(rest.to_string());
        }
        if let Some(rest) = s.strip_prefix("text=") {
            return Self::Text(rest.to_string());
        }
        if let Some(rest) = s.strip_prefix("@text=") {
            return Self::Text(rest.to_string());
        }
        if let Some(rest) = s.strip_prefix("role:") {
            return parse_role(rest);
        }
        if let Some(rest) = s.strip_prefix('@') {
            if let Some((k, v)) = rest.split_once('=') {
                return Self::Attr(k.to_string(), v.to_string());
            }
        }
        if looks_like_css(s) {
            Self::Css(s.to_string())
        } else {
            Self::Text(s.to_string())
        }
    }

    pub fn is_css(&self) -> bool {
        matches!(self, Self::Css(_))
    }
}

fn looks_like_css(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let first = s.chars().next().unwrap();
    if matches!(first, '#' | '.' | '[' | '*' | ':' | '/' | '>') {
        return true;
    }
    if s.contains(['#', '.', '[', ']', '>', '+', '~', ':', '=', '*']) {
        return true;
    }
    s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn parse_role(rest: &str) -> By {
    if let Some((role, name)) = rest.split_once('=') {
        By::Role {
            role: role.to_string(),
            name: Some(name.to_string()),
        }
    } else {
        By::Role {
            role: rest.to_string(),
            name: None,
        }
    }
}

impl From<Field> for By {
    fn from(field: Field) -> Self {
        By::Field(field)
    }
}

impl From<&str> for By {
    fn from(s: &str) -> Self {
        By::parse(s)
    }
}

impl From<String> for By {
    fn from(s: String) -> Self {
        By::parse(&s)
    }
}

impl From<&String> for By {
    fn from(s: &String) -> Self {
        By::parse(s)
    }
}

/// Resolved unique CSS selector (nth-of-type path or `#id`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elem {
    pub sel: String,
}

impl From<&Elem> for By {
    fn from(e: &Elem) -> Self {
        By::Css(e.sel.clone())
    }
}

impl Elem {
    pub fn selector(&self) -> &str {
        &self.sel
    }

    pub fn click(&self, page: &mut Browser) -> Result<()> {
        page.click(&self.sel)
    }

    pub fn fill(&self, page: &mut Browser, text: &str) -> Result<()> {
        page.fill(&self.sel, text)
    }

    pub fn hover(&self, page: &mut Browser) -> Result<()> {
        page.hover(&self.sel)
    }

    pub fn text(&self, page: &mut Browser) -> Result<String> {
        page.eval_text(&self.sel)
    }

    pub fn parent(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Parent, None)
    }
    pub fn child(&self, page: &mut Browser, q: impl Into<By>) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Child, Some(q.into()))
    }
    pub fn prev(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Prev, None)
    }
    pub fn next(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Next, None)
    }
    pub fn before(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Before, None)
    }
    pub fn after(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::After, None)
    }
    pub fn above(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Above, None)
    }
    pub fn below(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Below, None)
    }
    pub fn left(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Left, None)
    }
    pub fn right(&self, page: &mut Browser) -> Result<Elem> {
        page.ele_rel(&self.sel, Rel::Right, None)
    }
}

pub fn resolve(page: &mut Browser, by: &By) -> Result<String> {
    if let By::Css(sel) = by {
        return Ok(sel.clone());
    }
    let spec = match by {
        By::Css(sel) => json!({"k":"css","v":sel}),
        By::Text(t) => json!({"k":"text","v":t}),
        By::Attr(n, v) => json!({"k":"attr","n":n,"v":v}),
        By::Placeholder(t) => json!({"k":"ph","v":t}),
        By::Field(f) => json!({"k":"field","v":f.as_str()}),
        By::XPath(x) => json!({"k":"xpath","v":x}),
        By::Role { role, name } => json!({"k":"role","role":role,"name":name}),
        By::Rel { from, kind, q } => {
            let child = q
                .as_ref()
                .and_then(|s| serde_json::from_str::<serde_json::Value>(s).ok())
                .unwrap_or(serde_json::Value::Null);
            json!({
                "k":"rel",
                "from":from,
                "rel":rel_name(*kind),
                "q": child,
            })
        }
    };
    let script = format!("{FIND}({spec})");
    let v = page.eval_value(&script)?;
    match v {
        serde_json::Value::String(s) if !s.is_empty() => Ok(s),
        serde_json::Value::Null => Err(Error {
            kind: ErrorKind::NotFound,
            message: format!("locator not found: {by:?}"),
        }),
        other => Err(Error {
            kind: ErrorKind::Eval,
            message: format!("locator: {other}"),
        }),
    }
}

fn rel_name(r: Rel) -> &'static str {
    match r {
        Rel::Parent => "parent",
        Rel::Child => "child",
        Rel::Prev => "prev",
        Rel::Next => "next",
        Rel::Before => "before",
        Rel::After => "after",
        Rel::Above => "above",
        Rel::Below => "below",
        Rel::Left => "left",
        Rel::Right => "right",
    }
}

pub fn wait_script(kind: &str, sel: &str) -> String {
    let sel = serde_json::to_string(sel).unwrap_or_else(|_| "\"\"".into());
    match kind {
        "visible" => format!("{WAIT_VIS}({sel})"),
        "clickable" => format!("{WAIT_CLICK}({sel})"),
        "hidden" => format!("{WAIT_HIDDEN}({sel})"),
        "gone" => format!("{WAIT_GONE}({sel})"),
        "stable" => format!("{WAIT_STABLE}({sel})"),
        "files" => format!("{WAIT_FILES}({sel})"),
        _ => format!("!!document.querySelector({sel})"),
    }
}

const FIND: &str = r#"(function(spec){
function vis(el){
  if(!el||!el.getBoundingClientRect) return false;
  var r=el.getBoundingClientRect();
  if(r.width<=0||r.height<=0) return false;
  var s=getComputedStyle(el);
  return s.visibility!=='hidden'&&s.display!=='none'&&Number(s.opacity)!==0;
}
function textOf(el){return (el.innerText||el.textContent||'').replace(/\s+/g,' ').trim();}
function accName(el){return el.getAttribute('aria-label')||el.getAttribute('alt')||el.getAttribute('title')||textOf(el);}
function walk(root,fn){
  var stack=[root];
  while(stack.length){
    var n=stack.pop();
    if(!n) continue;
    if(n.nodeType===1){
      if(fn(n)) return n;
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[];
      for(var i=kids.length-1;i>=0;i--) stack.push(kids[i]);
    }else if(n.querySelectorAll){
      var all=n.querySelectorAll('*');
      for(var j=all.length-1;j>=0;j--) stack.push(all[j]);
    }
  }
  return null;
}
function path(el){
  if(!el||el.nodeType!==1) return null;
  if(el.id) return '#'+String(el.id).replace(/([^\w-])/g,'\\$1');
  var probe=el, inShadow=false;
  while(probe){
    if(probe.nodeType===11){inShadow=true;break;}
    probe=probe.parentNode;
  }
  if(inShadow){
    var mid=el.getAttribute('data-lp');
    if(!mid){mid='e'+Math.random().toString(36).slice(2,10);el.setAttribute('data-lp',mid);}
    return '[data-lp="'+mid+'"]';
  }
  var p=[],cur=el;
  while(cur&&cur.nodeType===1&&cur!==document.documentElement){
    var tag=cur.tagName.toLowerCase();
    var parent=cur.parentElement;
    if(!parent){p.unshift(tag);break;}
    var same=[];
    for(var i=0;i<parent.children.length;i++){
      if(parent.children[i].tagName===cur.tagName) same.push(parent.children[i]);
    }
    var ix=same.indexOf(cur)+1;
    p.unshift(same.length>1?tag+':nth-of-type('+ix+')':tag);
    cur=parent;
  }
  return p.join('>');
}
function cssFirst(sel,root){
  root=root||document;
  try{var el=root.querySelector(sel); if(el) return el;}catch(e){}
  return walk(root,function(n){
    try{return n.matches&&n.matches(sel);}catch(e){return false;}
  });
}
function byText(t){
  t=String(t).replace(/\s+/g,' ').trim();
  return walk(document,function(n){
    if(!vis(n)) return false;
    var tx=textOf(n);
    if(tx!==t&&tx.indexOf(t)<0) return false;
    for(var i=0;i<n.children.length;i++){
      var c=textOf(n.children[i]);
      if(c===t||c.indexOf(t)>=0) return false;
    }
    return true;
  });
}
function byAttr(name,val){
  return walk(document,function(n){return n.getAttribute(name)===val;});
}
function byRole(role,name){
  return walk(document,function(n){
    var r=n.getAttribute('role')||'';
    if(r!==role){
      var tag=n.tagName.toLowerCase();
      if(!(role==='button'&&(tag==='button'||n.type==='button'||n.type==='submit'))) return false;
    }
    if(name&&accName(n).indexOf(name)<0) return false;
    return true;
  });
}
function byPlaceholder(t){
  t=String(t);
  return walk(document,function(n){
    var p=n.getAttribute('placeholder')||'';
    return vis(n)&&p.indexOf(t)>=0;
  });
}
function byField(kind){
  var inputs=[].slice.call(document.querySelectorAll('input,textarea'));
  function pick(list){
    for(var i=0;i<list.length;i++){ if(vis(list[i])) return list[i]; }
    return list[0]||null;
  }
  function blob(el){
    return (el.type||'')+(el.name||'')+(el.id||'')+(el.placeholder||'')+(el.getAttribute('aria-label')||'')+(el.autocomplete||'');
  }
  if(kind==='password') return pick(inputs.filter(function(el){ return (el.type||'')==='password'; }));
  if(kind==='email') return pick(inputs.filter(function(el){ return (el.type||'')==='email'||/email|邮箱/i.test(blob(el)); }));
  if(kind==='sms') return pick(inputs.filter(function(el){
    return /sms|code|verify|otp|验证码/i.test(blob(el)) && (el.type||'')!=='password';
  }));
  return pick(inputs.filter(function(el){ return /tel|phone|mobile|手机/i.test(blob(el)); }));
}
function byXPath(xp){
  try{
    var r=document.evaluate(xp,document,null,XPathResult.FIRST_ORDERED_NODE_TYPE,null);
    return r.singleNodeValue;
  }catch(e){return null;}
}
function center(el){var r=el.getBoundingClientRect();return {x:r.left+r.width/2,y:r.top+r.height/2};}
function relFrom(from,kind,q){
  var el=cssFirst(from);
  if(!el) return null;
  if(kind==='parent') return el.parentElement;
  if(kind==='prev') return el.previousElementSibling;
  if(kind==='next') return el.nextElementSibling;
  if(kind==='before') return el.previousElementSibling;
  if(kind==='after') return el.nextElementSibling;
  if(kind==='child'){
    if(q){
      var by=q;
      if(by.k==='css'){
        var hit=cssFirst(by.v, el);
        if(hit) return hit;
      }
      return walk(el,function(n){
        if(n===el) return false;
        if(by.k==='text') return textOf(n).indexOf(by.v)>=0;
        if(by.k==='attr') return n.getAttribute(by.n)===by.v;
        if(by.k==='role'){
          var r=n.getAttribute('role')||'';
          if(by.role&&r!==by.role) return false;
          if(by.name&&accName(n).indexOf(by.name)<0) return false;
          return true;
        }
        if(by.k==='css'){ try{return n.matches&&n.matches(by.v);}catch(e){return false;} }
        return false;
      });
    }
    return el.firstElementChild;
  }
  var c=center(el), best=null, bestD=1e15;
  walk(document,function(n){
    if(n===el||!vis(n)) return false;
    var o=center(n), ok=false, d=0;
    if(kind==='above'&&o.y<c.y){ok=true;d=c.y-o.y+Math.abs(o.x-c.x)*0.25;}
    if(kind==='below'&&o.y>c.y){ok=true;d=o.y-c.y+Math.abs(o.x-c.x)*0.25;}
    if(kind==='left'&&o.x<c.x){ok=true;d=c.x-o.x+Math.abs(o.y-c.y)*0.25;}
    if(kind==='right'&&o.x>c.x){ok=true;d=o.x-c.x+Math.abs(o.y-c.y)*0.25;}
    if(ok&&d<bestD){bestD=d;best=n;}
    return false;
  });
  return best;
}
var el=null;
if(spec.k==='css') el=cssFirst(spec.v);
else if(spec.k==='text') el=byText(spec.v);
else if(spec.k==='attr') el=byAttr(spec.n,spec.v);
else if(spec.k==='ph') el=byPlaceholder(spec.v);
else if(spec.k==='field') el=byField(spec.v);
else if(spec.k==='xpath') el=byXPath(spec.v);
else if(spec.k==='role') el=byRole(spec.role,spec.name);
else if(spec.k==='rel') el=relFrom(spec.from,spec.rel,spec.q);
return path(el);
})"#;

const WAIT_VIS: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  if(!el) return false;
  var r=el.getBoundingClientRect();
  if(r.width<=0||r.height<=0) return false;
  var s=getComputedStyle(el);
  return s.visibility!=='hidden'&&s.display!=='none'&&Number(s.opacity)!==0;
})"#;

const WAIT_CLICK: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  if(!el) return false;
  var r=el.getBoundingClientRect();
  if(r.width<=0||r.height<=0) return false;
  var s=getComputedStyle(el);
  if(s.visibility==='hidden'||s.display==='none'||Number(s.opacity)===0||el.disabled) return false;
  var x=r.left+r.width/2,y=r.top+r.height/2;
  var top=document.elementFromPoint(x,y);
  return !top||el===top||el.contains(top);
})"#;

const WAIT_HIDDEN: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  if(!el) return true;
  var r=el.getBoundingClientRect();
  if(r.width<=0||r.height<=0) return true;
  var s=getComputedStyle(el);
  return s.visibility==='hidden'||s.display==='none'||Number(s.opacity)===0;
})"#;

const WAIT_GONE: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  return !el;
})"#;

const WAIT_STABLE: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  if(!el) return false;
  var r=el.getBoundingClientRect();
  var k=sel+'@lp-box';
  var prev=window[k];
  var now=[r.x,r.y,r.width,r.height].join(',');
  if(prev===now){ var n=(window[k+'-n']||0)+1; window[k+'-n']=n; return n>=3; }
  window[k]=now; window[k+'-n']=0; return false;
})"#;

const WAIT_FILES: &str = r#"(function(sel){
  var el=(function(s){try{var e=document.querySelector(s); if(e) return e;}catch(x){}
    var stack=[document.documentElement];
    while(stack.length){var n=stack.pop(); if(!n||n.nodeType!==1) continue;
      try{if(n.matches&&n.matches(s)) return n;}catch(e){}
      try{if(n.shadowRoot) stack.push(n.shadowRoot);}catch(e){}
      var kids=n.children||[]; for(var i=0;i<kids.length;i++) stack.push(kids[i]);}
    return null;})(sel);
  if(!el||!el.files) return false;
  return el.files.length>0;
})"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_dsl() {
        assert_eq!(By::parse("#a"), By::Css("#a".into()));
        assert_eq!(By::parse("text=登录"), By::Text("登录".into()));
        assert_eq!(
            By::parse("@name=user"),
            By::Attr("name".into(), "user".into())
        );
        assert_eq!(By::parse("xpath://div"), By::XPath("//div".into()));
        assert_eq!(
            By::parse("role:button=提交"),
            By::Role {
                role: "button".into(),
                name: Some("提交".into())
            }
        );
        assert_eq!(By::phone(), By::Field(Field::Phone));
        assert_eq!(By::placeholder("手机"), By::Placeholder("手机".into()));
        assert_eq!(By::parse("注册"), By::Text("注册".into()));
        assert_eq!(By::parse("获取验证码"), By::Text("获取验证码".into()));
        assert_eq!(By::parse("登录/注册"), By::Text("登录/注册".into()));
        assert_eq!(By::parse(".suffix"), By::Css(".suffix".into()));
        assert_eq!(By::parse("button"), By::Css("button".into()));
        assert_eq!(
            By::parse("input[type=tel]"),
            By::Css("input[type=tel]".into())
        );
        assert_eq!(By::from(Field::Sms), By::sms_code());
    }
}
