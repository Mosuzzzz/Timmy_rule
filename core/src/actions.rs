//! Function calls (docs/SPEC.md, "การเรียกฟังก์ชัน"): a rules file names a
//! function for an intent (`actions`) and the values it needs (`slots`);
//! rule `templates` such as `เช็กออเดอร์ {order_no}` find the values in what the
//! user wrote. The core only says which function to call with which values;
//! the program that uses Tim calls it and passes the result back for the
//! reply. Nothing here runs anything.

use std::sync::Arc;

use regex::Regex;

use crate::candidates::Span;
use crate::rules::Intent;
use crate::view::{cut_one, view};

/// What a slot accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlotKind {
    /// Digits, Thai or ASCII; the value is given in ASCII digits.
    Number,
    /// One to three words, at most `MAX_TEXT_SLOT` code points, as written.
    Text,
}

impl SlotKind {
    pub fn from_name(name: &str) -> Option<SlotKind> {
        match name {
            "number" => Some(Self::Number),
            "text" => Some(Self::Text),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Text => "text",
        }
    }

    fn pattern(self) -> &'static str {
        match self {
            Self::Number => "([0-9๐-๙]+)",
            Self::Text => r"(\S+(?: \S+){0,2})",
        }
    }
}

/// Longest text value, in code points.
pub const MAX_TEXT_SLOT: usize = 40;

/// Placeholder names a slot may not take: `{name}` is the user's name and
/// `{result}` the function's result.
pub(crate) const RESERVED_SLOTS: [&str; 2] = ["name", "result"];

/// A function a rules file declares for one of its intents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionDef {
    pub intent: Intent,
    pub name: String,
    pub slots: Vec<(String, SlotKind)>,
    /// The function cannot be undone: the program must ask the user first.
    pub confirm: bool,
}

/// What Tim asks the program to call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub name: String,
    /// Each slot and its value, in the order the action declares them.
    pub args: Vec<(String, String)>,
    /// Ask the user before calling.
    pub confirm: bool,
}

/// What the program's function gave back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActionOutcome {
    Done(String),
    Failed(String),
}

/// `[a-z][a-z0-9_]*`, at most 48 long: function and slot names.
pub(crate) fn is_action_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 48
        && chars.next().is_some_and(|c| c.is_ascii_lowercase())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// What is cut from the end of a text value that ends its sentence
/// (`value_endings`), in view form. Not `endings`: those hold words such as
/// "ผม" and "คะ" that also end real values ("ตัดผม", "โยคะ").
#[derive(Debug, Default)]
pub(crate) struct ValueEndings {
    pub(crate) cut: Vec<Vec<u32>>,
    /// Words a cut may not split: "ชนะครับ" loses "ครับ", not "นะครับ".
    pub(crate) keep: Vec<Vec<u32>>,
}

impl ValueEndings {
    /// Length of `value` without its endings; `None` if only an ending is
    /// left, one of these or of `endings`: that is no value.
    fn trim(&self, value: &[u32], endings: &[Vec<u32>]) -> Option<usize> {
        let mut len = value.len();
        loop {
            let rest = &value[..len];
            if self.cut.iter().chain(endings).any(|e| e == rest) {
                return None;
            }
            let Some(n) = self
                .cut
                .iter()
                .filter(|e| !e.is_empty() && e.len() < len && rest.ends_with(e))
                .map(Vec::len)
                .filter(|n| !self.splits(rest, len - n))
                .max()
            else {
                return Some(len);
            };
            len -= n;
            while len > 1 && value[len - 1] == 0x20 {
                len -= 1;
            }
        }
    }

    /// Whether a cut at `at` falls inside a word to keep.
    fn splits(&self, text: &[u32], at: usize) -> bool {
        self.keep.iter().any(|k| {
            text.windows(k.len().max(1))
                .enumerate()
                .any(|(i, w)| w == k && i < at && at < i + k.len())
        })
    }
}

/// A rule template compiled for the matching view.
#[derive(Debug, Clone)]
pub(crate) struct Template {
    regex: Regex,
    /// The slots in the order they appear.
    slots: Vec<(String, SlotKind)>,
    /// Code points written outside the slots, spaces aside: the template
    /// with more of them says more about the sentence.
    literal_len: usize,
    value_endings: Arc<ValueEndings>,
}

/// Why a template was refused.
pub(crate) type TemplateError = String;

impl Template {
    /// `text` with `{slot}` placeholders for slots of `action`. Literal parts
    /// match in view form; a space may be left out.
    pub(crate) fn compile(text: &str, action: &ActionDef) -> Result<Template, TemplateError> {
        let mut pattern = String::from("^");
        let mut slots: Vec<(String, SlotKind)> = Vec::new();
        let mut rest = text;
        let mut literal_before = true;
        while let Some(open) = rest.find('{') {
            let (head, tail) = rest.split_at(open);
            let close = tail.find('}').ok_or_else(|| "a { without }".to_owned())?;
            let name = &tail[1..close];
            if head.is_empty() && !literal_before {
                return Err(format!("{{{name}}} right after another slot"));
            }
            push_literal(&mut pattern, head);
            let kind = action
                .slots
                .iter()
                .find(|(n, _)| n == name)
                .map(|&(_, k)| k)
                .ok_or_else(|| format!("{{{name}}} is not a slot of {}", action.name))?;
            if slots.iter().any(|(n, _)| n == name) {
                return Err(format!("{{{name}}} twice"));
            }
            pattern.push_str(kind.pattern());
            slots.push((name.to_owned(), kind));
            literal_before = false;
            rest = &tail[close + 1..];
            if !rest.is_empty() {
                literal_before = !rest.starts_with('{');
            }
        }
        if rest.contains('}') {
            return Err("a } without {".to_owned());
        }
        push_literal(&mut pattern, rest);
        pattern.push('$');
        if slots.is_empty() {
            return Err("a template needs a {slot}; use phrases otherwise".to_owned());
        }
        let regex = Regex::new(&pattern).map_err(|e| e.to_string())?;
        let outside = slots.iter().fold(text.to_owned(), |t, (n, _)| {
            t.replace(&format!("{{{n}}}"), " ")
        });
        Ok(Template {
            regex,
            slots,
            literal_len: outside.chars().filter(|&c| c != ' ').count(),
            value_endings: Arc::default(),
        })
    }

    pub(crate) fn with_value_endings(mut self, endings: &Arc<ValueEndings>) -> Template {
        self.value_endings = Arc::clone(endings);
        self
    }

    pub(crate) fn literal_len(&self) -> usize {
        self.literal_len
    }

    /// The slot spans in `clause` (view form) if the template matches it
    /// whole, trying again with each trailing ending cut ("ครับ", "ค่ะ").
    pub(crate) fn find(&self, clause: &[u32], endings: &[Vec<u32>]) -> Option<Vec<Span>> {
        let mut len = clause.len();
        loop {
            if let Some(spans) = self.find_whole(&clause[..len], endings) {
                return Some(spans);
            }
            len = cut_one(clause, len, endings)?;
        }
    }

    fn find_whole(&self, text: &[u32], endings: &[Vec<u32>]) -> Option<Vec<Span>> {
        let s: String = text.iter().filter_map(|&cp| char::from_u32(cp)).collect();
        if s.chars().count() != text.len() {
            return None;
        }
        let caps = self.regex.captures(&s)?;
        let to_cp = |byte: usize| s[..byte].chars().count();
        let mut spans = Vec::with_capacity(self.slots.len());
        for (n, (_, kind)) in self.slots.iter().enumerate() {
            let m = caps.get(n + 1)?;
            let mut span = (to_cp(m.start()), to_cp(m.end()));
            if *kind == SlotKind::Text && span.1 == text.len() {
                span.1 = span.0 + self.value_endings.trim(&text[span.0..span.1], endings)?;
            }
            if *kind == SlotKind::Text && span.1 - span.0 > MAX_TEXT_SLOT {
                return None;
            }
            spans.push(span);
        }
        Some(spans)
    }

    /// The values in `source` (normalized text) if the template matches it.
    pub(crate) fn values(
        &self,
        source: &[u32],
        endings: &[Vec<u32>],
    ) -> Option<Vec<(String, String)>> {
        let v = view(source);
        let spans = self.find(&v.text, endings)?;
        Some(
            self.slots
                .iter()
                .zip(spans)
                .map(|((name, kind), span)| {
                    let (start, end) = v.source_span(span);
                    let raw = source.get(start..end).unwrap_or_default();
                    (name.clone(), value(raw, *kind))
                })
                .collect(),
        )
    }
}

fn push_literal(pattern: &mut String, literal: &str) {
    let cps: Vec<u32> = literal.chars().map(u32::from).collect();
    for cp in view(&cps).text {
        match char::from_u32(cp) {
            Some(' ') => pattern.push_str(" ?"),
            Some(c) => pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
            None => {}
        }
    }
}

fn value(raw: &[u32], kind: SlotKind) -> String {
    raw.iter()
        .map(|&cp| match (kind, cp) {
            // ๐–๙ → 0–9
            (SlotKind::Number, 0x0E50..=0x0E59) => cp - 0x0E50 + u32::from(b'0'),
            _ => cp,
        })
        .filter_map(char::from_u32)
        .collect()
}

/// `reply` with each `{key}` of `values` filled in one pass, so a value that
/// looks like a placeholder stays as written.
pub(crate) fn fill(reply: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(reply.len());
    let mut rest = reply;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let found = tail.find('}').and_then(|close| {
            let key = &tail[1..close];
            values
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (close, *v))
        });
        match found {
            Some((close, v)) => {
                out.push_str(v);
                rest = &tail[close + 1..];
            }
            None => {
                out.push('{');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `{…}` names in a reply.
pub(crate) fn placeholders(reply: &str) -> impl Iterator<Item = &str> {
    reply
        .split('{')
        .skip(1)
        .filter_map(|s| s.split_once('}').map(|(k, _)| k))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def() -> ActionDef {
        ActionDef {
            intent: Intent::Custom("X".into()),
            name: "x".into(),
            slots: vec![("n".into(), SlotKind::Number), ("t".into(), SlotKind::Text)],
            confirm: false,
        }
    }

    #[test]
    fn fill_is_one_pass() {
        assert_eq!(
            fill("a {n} {t} {z} {{n}", &[("n", "{t}"), ("t", "b")]),
            "a {t} b {z} {{t}"
        );
        assert_eq!(
            placeholders("x {a} y {b}} {").collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn templates_are_checked() {
        assert!(Template::compile("เอา {n} ชิ้น", &def()).is_ok());
        for bad in [
            "เอา {m}",
            "เอา {n}{t}",
            "เอา {n} {n}",
            "เอา",
            "เอา {n",
            "เอา n}",
        ] {
            assert!(Template::compile(bad, &def()).is_err(), "{bad}");
        }
    }
}
