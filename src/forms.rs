//! Reads HTML forms on a page and encodes what the user filled in, so the
//! reader can submit them like a browser's simple forms.

use crate::url::resolve_url;
use dom_smoothie::dom_query::{Document, NodeRef};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Text,
    Password,
    Textarea,
    Checkbox,
    Choice,
    Hidden,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub kind: Kind,
    pub value: String,
    /// `(value, label)` for Choice.
    pub options: Vec<(String, String)>,
    pub checked: bool,
    pub required: bool,
}

impl Field {
    pub fn shown(&self) -> bool {
        self.kind != Kind::Hidden
    }

    pub fn missing_required(&self) -> bool {
        if !self.required || !self.shown() {
            return false;
        }
        match self.kind {
            Kind::Checkbox => !self.checked,
            Kind::Choice | Kind::Text | Kind::Password | Kind::Textarea => {
                self.value.trim().is_empty()
            }
            Kind::Hidden => false,
        }
    }

    pub fn display(&self) -> String {
        match self.kind {
            Kind::Password => {
                if self.value.is_empty() {
                    "Not set".into()
                } else {
                    "••••••".into()
                }
            }
            Kind::Checkbox => {
                if self.checked {
                    "On".into()
                } else {
                    "Off".into()
                }
            }
            Kind::Choice => self
                .options
                .iter()
                .find(|(v, _)| *v == self.value)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| "Not chosen".into()),
            _ => {
                if self.value.is_empty() {
                    "Not set".into()
                } else {
                    self.value.clone()
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub title: String,
    pub action: String,
    pub method: Method,
    pub fields: Vec<Field>,
    pub submit_name: Option<String>,
    pub submit_value: Option<String>,
    pub submit_label: String,
}

impl Form {
    /// The form's visible fields, in document order.
    pub fn shown_fields(&self) -> impl Iterator<Item = (usize, &Field)> {
        self.fields.iter().enumerate().filter(|(_, f)| f.shown())
    }

    pub fn shown_count(&self) -> usize {
        self.fields.iter().filter(|f| f.shown()).count()
    }

    pub fn missing_required(&self) -> Option<&Field> {
        self.fields.iter().find(|f| f.missing_required())
    }

    /// `application/x-www-form-urlencoded` body from the current values.
    pub fn body(&self) -> String {
        let mut pairs = Vec::new();
        for f in &self.fields {
            if f.name.is_empty() {
                continue;
            }
            match f.kind {
                Kind::Checkbox => {
                    if f.checked {
                        pairs.push((f.name.as_str(), f.value.as_str()));
                    }
                }
                Kind::Hidden | Kind::Text | Kind::Password | Kind::Textarea | Kind::Choice => {
                    if !(f.kind == Kind::Choice && f.value.is_empty()) {
                        pairs.push((f.name.as_str(), f.value.as_str()));
                    }
                }
            }
        }
        if let Some(name) = &self.submit_name
            && let Some(value) = &self.submit_value
            && !name.is_empty()
        {
            pairs.push((name.as_str(), value.as_str()));
        }
        pairs
            .iter()
            .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    /// The URL to request: GET forms carry the fields in the query string.
    pub fn request(&self) -> Option<(Method, String, String)> {
        if !(self.action.starts_with("http://") || self.action.starts_with("https://")) {
            return None;
        }
        let body = self.body();
        let url = if self.method == Method::Get && !body.is_empty() {
            let sep = if self.action.contains('?') { '&' } else { '?' };
            format!("{}{sep}{body}", self.action)
        } else {
            self.action.clone()
        };
        Some((self.method, url, body))
    }
}

/// Percent-encodes a form name or value.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Reads every form in `html`. `base` resolves relative actions; without a
/// web base, only absolute http(s) actions are kept.
pub fn extract_forms(html: &str, base: Option<&str>) -> Vec<Form> {
    let doc = Document::from(html.to_string());
    let mut labels: HashMap<String, String> = HashMap::new();
    for lab in doc.select("label").nodes() {
        if let Some(id) = lab.attr("for") {
            let t = clean(lab.text().as_ref());
            if !t.is_empty() {
                labels.insert(id.to_string(), t);
            }
        }
    }
    let mut forms = Vec::new();
    for fnode in doc.select("form").nodes() {
        let mut form = Form {
            title: String::new(),
            action: String::new(),
            method: Method::Get,
            fields: Vec::new(),
            submit_name: None,
            submit_value: None,
            submit_label: "Submit".into(),
        };
        let raw_action = fnode
            .attr("action")
            .map(|a| a.trim().to_string())
            .unwrap_or_default();
        form.action = if raw_action.is_empty() {
            base.unwrap_or("").to_string()
        } else if let Some(b) = base {
            resolve_url(b, &raw_action).unwrap_or_default()
        } else if raw_action.starts_with("http://") || raw_action.starts_with("https://") {
            raw_action.clone()
        } else {
            String::new()
        };
        if fnode
            .attr("method")
            .is_some_and(|m| m.trim().eq_ignore_ascii_case("post"))
        {
            form.method = Method::Post;
        }
        let title = fnode
            .attr("aria-label")
            .or_else(|| fnode.attr("name"))
            .or_else(|| fnode.attr("id"))
            .map(|t| clean(t.as_ref()))
            .filter(|t| !t.is_empty());
        form.title = title.unwrap_or_default();

        for node in fnode.descendants() {
            let Some(tag) = node.node_name().map(|n| n.to_ascii_lowercase()) else {
                continue;
            };
            match tag.as_str() {
                "input" => {
                    let ty = node
                        .attr("type")
                        .map(|t| t.to_ascii_lowercase())
                        .unwrap_or_else(|| "text".into());
                    let name = node.attr("name").map(|n| n.to_string()).unwrap_or_default();
                    let value = node
                        .attr("value")
                        .map(|v| v.to_string())
                        .unwrap_or_default();
                    let label = label_for(&node, &labels, &form.fields);
                    match ty.as_str() {
                        "hidden" => {
                            if !name.is_empty() {
                                form.fields.push(Field {
                                    name,
                                    label: String::new(),
                                    kind: Kind::Hidden,
                                    value,
                                    options: Vec::new(),
                                    required: node.attr("required").is_some(),
                                    checked: false,
                                });
                            }
                        }
                        "password" if !name.is_empty() => {
                            form.fields.push(Field {
                                name,
                                label,
                                kind: Kind::Password,
                                value,
                                options: Vec::new(),
                                required: node.attr("required").is_some(),
                                checked: false,
                            });
                        }
                        "checkbox" if !name.is_empty() => {
                            form.fields.push(Field {
                                name,
                                label,
                                kind: Kind::Checkbox,
                                value: if value.is_empty() { "on".into() } else { value },
                                options: Vec::new(),
                                required: node.attr("required").is_some(),
                                checked: node.attr("checked").is_some(),
                            });
                        }
                        "radio" if !name.is_empty() => {
                            let checked = node.attr("checked").is_some();
                            let text = if label.is_empty() {
                                if value.is_empty() {
                                    "Option".to_string()
                                } else {
                                    value.clone()
                                }
                            } else {
                                label
                            };
                            if let Some(f) = form
                                .fields
                                .iter_mut()
                                .find(|f| f.kind == Kind::Choice && f.name == name)
                            {
                                f.options.push((value.clone(), text));
                                if node.attr("required").is_some() {
                                    f.required = true;
                                }
                                if checked {
                                    f.value = value;
                                }
                            } else {
                                form.fields.push(Field {
                                    name: name.clone(),
                                    label: name.clone(),
                                    kind: Kind::Choice,
                                    value: value.clone(),
                                    options: vec![(value.clone(), text)],
                                    checked: false,
                                    required: node.attr("required").is_some(),
                                });
                            }
                        }
                        "submit" => {
                            if form.submit_name.is_none() && form.submit_value.is_none() {
                                let name = node.attr("name").map(|n| n.to_string());
                                let val = if value.is_empty() {
                                    "Submit".to_string()
                                } else {
                                    value.clone()
                                };
                                form.submit_name = name.filter(|n| !n.is_empty());
                                form.submit_value = Some(val.clone());
                                form.submit_label = if value.is_empty() {
                                    "Submit".into()
                                } else {
                                    value
                                };
                            }
                        }
                        "button" | "reset" | "file" | "image" => {}
                        _ if !name.is_empty() => {
                            form.fields.push(Field {
                                name,
                                label,
                                kind: Kind::Text,
                                value,
                                options: Vec::new(),
                                required: node.attr("required").is_some(),
                                checked: false,
                            });
                        }
                        _ => {}
                    }
                }
                "textarea" => {
                    let name = node.attr("name").map(|n| n.to_string()).unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    let label = label_for(&node, &labels, &form.fields);
                    form.fields.push(Field {
                        name,
                        label,
                        kind: Kind::Textarea,
                        value: node.text().to_string(),
                        options: Vec::new(),
                        required: node.attr("required").is_some(),
                        checked: false,
                    });
                }
                "select" => {
                    let name = node.attr("name").map(|n| n.to_string()).unwrap_or_default();
                    if name.is_empty() {
                        continue;
                    }
                    let label = label_for(&node, &labels, &form.fields);
                    let mut options = Vec::new();
                    let mut selected = String::new();
                    for opt in node.descendants() {
                        if opt
                            .node_name()
                            .is_some_and(|n| n.eq_ignore_ascii_case("option"))
                        {
                            let text = clean(opt.text().as_ref());
                            let val = opt
                                .attr("value")
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| text.clone());
                            if selected.is_empty() && opt.attr("selected").is_some() {
                                selected = val.clone();
                            }
                            options.push((val, if text.is_empty() { "".into() } else { text }));
                        }
                    }
                    if selected.is_empty()
                        && let Some((v, _)) = options.first()
                    {
                        selected = v.clone();
                    }
                    form.fields.push(Field {
                        name,
                        label,
                        kind: Kind::Choice,
                        value: selected,
                        options,
                        checked: false,
                        required: node.attr("required").is_some(),
                    });
                }
                "button" => {
                    let ty = node
                        .attr("type")
                        .map(|t| t.to_ascii_lowercase())
                        .unwrap_or_else(|| "submit".into());
                    if ty == "submit" && form.submit_name.is_none() && form.submit_value.is_none() {
                        let text = clean(node.text().as_ref());
                        let val = node
                            .attr("value")
                            .map(|v| v.to_string())
                            .filter(|v| !v.is_empty())
                            .unwrap_or_else(|| {
                                if text.is_empty() {
                                    "Submit".into()
                                } else {
                                    text.clone()
                                }
                            });
                        form.submit_name = node
                            .attr("name")
                            .map(|n| n.to_string())
                            .filter(|n| !n.is_empty());
                        form.submit_value = Some(val.clone());
                        form.submit_label = if text.is_empty() { val } else { text };
                    }
                }
                _ => {}
            }
        }
        // A radio group with none checked starts on its first option.
        for f in &mut form.fields {
            if f.kind == Kind::Choice && f.value.is_empty() && f.options.len() == 1 {
                f.value = f.options[0].0.clone();
            }
        }
        let has_visible = form.fields.iter().any(|f| f.shown());
        if form.title.is_empty() {
            form.title = if form.action.is_empty() {
                format!("Form {}", forms.len() + 1)
            } else {
                form.action.clone()
            };
        }
        if has_visible || form.submit_value.is_some() || !form.action.is_empty() {
            forms.push(form);
        }
    }
    forms
}

fn label_for(node: &NodeRef, labels: &HashMap<String, String>, existing: &[Field]) -> String {
    if let Some(id) = node.attr("id")
        && let Some(t) = labels.get(&id.to_string())
        && !t.is_empty()
    {
        return t.clone();
    }
    for a in node.ancestors(Some(6)) {
        if a.node_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("label"))
        {
            let t = clean(a.text().as_ref());
            if !t.is_empty() {
                return t;
            }
        }
    }
    for attr in ["aria-label", "placeholder", "title", "name"] {
        if let Some(v) = node.attr(attr) {
            let t = clean(v.as_ref());
            if !t.is_empty() {
                return t;
            }
        }
    }
    let n = existing.iter().filter(|f| f.shown()).count() + 1;
    format!("Field {n}")
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_inputs_selects_textareas_and_submit() {
        let html = r#"<html><body><form action="/search" method="get" name="site-search">
            <label for="q">Search</label><input id="q" name="q" type="search" value="rust" required>
            <label>Password <input name="pw" type="password"></label>
            <input type="hidden" name="token" value="a b">
            <input type="checkbox" name="exact" value="1" checked>
            <select name="lang"><option value="en" selected>English</option><option value="uk">Українська</option></select>
            <textarea name="note">hello</textarea>
            <input type="radio" name="sort" value="new" checked><input type="radio" name="sort" value="old">
            <button type="submit">Go now</button>
            </form></body></html>"#;
        let forms = extract_forms(html, Some("https://example.com/page"));
        assert_eq!(forms.len(), 1);
        let f = &forms[0];
        assert_eq!(f.title, "site-search");
        assert_eq!(f.action, "https://example.com/search");
        assert_eq!(f.method, Method::Get);
        assert_eq!(f.submit_label, "Go now");
        assert_eq!(f.shown_count(), 6);
        let fields = &f.fields;
        assert_eq!(fields[0].label, "Search");
        assert_eq!(fields[0].value, "rust");
        assert!(fields[0].required);
        assert!(!fields[0].missing_required());
        assert_eq!(fields[1].kind, Kind::Password);
        assert_eq!(fields[2].kind, Kind::Hidden);
        assert!(fields[3].checked);
        assert_eq!(fields[4].options[1].1, "Українська");
        assert_eq!(fields[5].value, "hello");
        let (method, url, body) = f.request().unwrap();
        assert_eq!(method, Method::Get);
        assert_eq!(
            url,
            "https://example.com/search?q=rust&pw=&token=a+b&exact=1&lang=en&note=hello&sort=new"
        );
        assert_eq!(
            body,
            "q=rust&pw=&token=a+b&exact=1&lang=en&note=hello&sort=new"
        );
    }

    #[test]
    fn required_fields_report_missing_values() {
        let html = r#"<form action="https://site.test/post" method="post">
            <input name="name" required>
            <input type="checkbox" name="agree" required>
            <textarea name="note" required></textarea>
            </form>"#;
        let forms = extract_forms(html, Some("https://site.test/"));
        let f = &forms[0];
        assert_eq!(f.missing_required().unwrap().name, "name");
        let mut f = f.clone();
        f.fields[0].value = "Alex".into();
        assert_eq!(f.missing_required().unwrap().name, "agree");
        f.fields[1].checked = true;
        assert_eq!(f.missing_required().unwrap().name, "note");
        f.fields[2].value = "Hi".into();
        assert!(f.missing_required().is_none());
    }

    #[test]
    fn post_form_keeps_body_out_of_the_url() {
        let html = r#"<form action="https://site.test/login" method="POST">
            <input type="text" name="user" placeholder="Login">
            <input type="password" name="pass">
            <input type="submit" name="go" value="Sign in">
            </form>"#;
        let forms = extract_forms(html, Some("https://site.test/"));
        let (method, url, body) = forms[0].request().unwrap();
        assert_eq!(method, Method::Post);
        assert_eq!(url, "https://site.test/login");
        assert_eq!(body, "user=&pass=&go=Sign+in");
    }

    #[test]
    fn a_form_without_an_http_action_is_not_submittable() {
        let forms = extract_forms("<form action=\"/local\"><input name=\"x\"></form>", None);
        assert_eq!(forms.len(), 1);
        assert!(forms[0].request().is_none());
    }
}
