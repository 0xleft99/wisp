//! Small HTML query for `Session` responses. Not a full browser DOM.

#[derive(Clone, Debug)]
pub struct Html {
    raw: String,
}

#[derive(Clone, Debug)]
pub struct HtmlNode {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub inner: String,
}

impl Html {
    pub fn parse(raw: impl Into<String>) -> Self {
        Self { raw: raw.into() }
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn title(&self) -> String {
        self.ele("title").map(|n| n.text()).unwrap_or_default()
    }

    pub fn links(&self) -> Vec<String> {
        self.eles("a")
            .into_iter()
            .filter_map(|n| n.attr("href").map(str::to_string))
            .collect()
    }

    pub fn ele(&self, sel: &str) -> Option<HtmlNode> {
        self.eles(sel).into_iter().next()
    }

    pub fn eles(&self, sel: &str) -> Vec<HtmlNode> {
        let want = parse_sel(sel);
        let mut out = Vec::new();
        let bytes = self.raw.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] != b'<' {
                i += 1;
                continue;
            }
            i += 1;
            if i < bytes.len() && (bytes[i] == b'/' || bytes[i] == b'!' || bytes[i] == b'?') {
                i += 1;
                continue;
            }
            let tag_start = i;
            while i < bytes.len() && is_name(bytes[i]) {
                i += 1;
            }
            if tag_start == i {
                continue;
            }
            let tag = self.raw[tag_start..i].to_ascii_lowercase();
            let attr_start = i;
            while i < bytes.len() && bytes[i] != b'>' {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let attrs = parse_attrs(&self.raw[attr_start..i]);
            let self_close = i > 0 && bytes[i - 1] == b'/';
            i += 1;
            let inner = if self_close || void_tag(&tag) {
                String::new()
            } else {
                let close = format!("</{tag}");
                if let Some(rel) = self.raw[i..].to_ascii_lowercase().find(&close) {
                    self.raw[i..i + rel].to_string()
                } else {
                    String::new()
                }
            };
            let node = HtmlNode { tag, attrs, inner };
            if want.matches(&node) {
                out.push(node);
            }
        }
        out
    }
}

impl HtmlNode {
    pub fn text(&self) -> String {
        strip_tags(&self.inner)
    }

    pub fn html(&self) -> &str {
        &self.inner
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Default)]
struct Sel {
    tag: Option<String>,
    id: Option<String>,
    class: Option<String>,
    attr: Option<(String, Option<String>)>,
}

impl Sel {
    fn matches(&self, n: &HtmlNode) -> bool {
        if let Some(tag) = &self.tag {
            if !n.tag.eq_ignore_ascii_case(tag) {
                return false;
            }
        }
        if let Some(id) = &self.id {
            if n.attr("id") != Some(id.as_str()) {
                return false;
            }
        }
        if let Some(class) = &self.class {
            let have = n.attr("class").unwrap_or("");
            if !have.split_whitespace().any(|c| c == class) {
                return false;
            }
        }
        if let Some((name, value)) = &self.attr {
            match (n.attr(name), value) {
                (None, _) => return false,
                (_, None) => {}
                (Some(v), Some(want)) => {
                    if v != want {
                        return false;
                    }
                }
            }
        }
        true
    }
}

fn parse_sel(sel: &str) -> Sel {
    let sel = sel.trim();
    let mut out = Sel::default();
    let mut rest = sel;
    if let Some(i) = rest.find('[') {
        if let Some(end) = rest[i + 1..].find(']') {
            let inside = &rest[i + 1..i + 1 + end];
            if let Some((k, v)) = inside.split_once('=') {
                out.attr = Some((
                    k.trim().to_string(),
                    Some(v.trim().trim_matches(|c| c == '"' || c == '\'').to_string()),
                ));
            } else {
                out.attr = Some((inside.trim().to_string(), None));
            }
        }
        rest = rest[..i].trim();
    }
    if let Some(i) = rest.find('#') {
        let (left, id) = rest.split_at(i);
        out.id = Some(id[1..].to_string());
        rest = left;
    }
    if let Some(i) = rest.find('.') {
        let (left, class) = rest.split_at(i);
        out.class = Some(class[1..].to_string());
        rest = left;
    }
    let tag = rest.trim();
    if !tag.is_empty() {
        out.tag = Some(tag.to_ascii_lowercase());
    }
    out
}

fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut i = 0;
    let b = raw.as_bytes();
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] == b'/' || b[i] == b'>' {
            break;
        }
        let start = i;
        while i < b.len() && is_name(b[i]) {
            i += 1;
        }
        if start == i {
            i += 1;
            continue;
        }
        let name = raw[start..i].to_ascii_lowercase();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = raw[vs..i].to_string();
                if i < b.len() {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' {
                    i += 1;
                }
                value = raw[vs..i].to_string();
            }
        }
        out.push((name, value));
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_name(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':'
}

fn void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "br" | "hr"
            | "img"
            | "input"
            | "meta"
            | "link"
            | "area"
            | "base"
            | "col"
            | "embed"
            | "source"
            | "wbr"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_id_class_attr() {
        let html = Html::parse(
            r#"<html><head><title>Hi</title></head><body>
            <a id="go" class="btn" href="/x">Click</a>
            <input name="user" value="1">
            </body></html>"#,
        );
        assert_eq!(html.title(), "Hi");
        assert_eq!(html.ele("#go").unwrap().text(), "Click");
        assert_eq!(html.ele("a.btn").unwrap().attr("href"), Some("/x"));
        assert_eq!(html.ele("[name=user]").unwrap().attr("value"), Some("1"));
        assert_eq!(html.links(), vec!["/x"]);
    }
}
