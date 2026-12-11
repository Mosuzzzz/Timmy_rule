//! Loading `rules/th.json`: parse the JSON, lay any overlay files over it,
//! then check every field (docs/SPEC.md, "รูปแบบไฟล์กฎ" and "ไฟล์เสริม"). A
//! file that fails any check is refused as a whole with a `ConfigError` that
//! names the field, as `overlay[n].…` for the n-th overlay.

use std::fmt;

use serde::Deserialize;
use serde::de::{Deserializer, MapAccess, Visitor};

use crate::guards::{ContextPattern, Scope, compile};
use crate::keywords::KeywordFilters;
use crate::resolver::Path;
use crate::response::{ResponseKey, Responses, Slot, parse_key};
use crate::rules::{Intent, MAX_INTENT_NAME, Rule};
use crate::text::{TextKind, code_points, normalize, strip, validate};

/// The only `format` this core reads.
pub const RULES_FORMAT: i64 = 1;

/// What is wrong with a rules file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ConfigErrorKind {
    /// Not JSON, a wrong type, a missing or unknown field.
    Json,
    UnsupportedFormat,
    /// Empty, format-only, invalid, or not already in normalized form.
    InvalidLiteral,
    DuplicateLiteral,
    InvalidRuleId,
    DuplicateRuleId,
    InvalidIntent,
    InvalidSpecificity,
    InvalidLayer,
    NoPhrases,
    /// A rule has keywords but the file has no `keyword_filters`.
    MissingKeywordFilters,
    InvalidKeywordFilters,
    InvalidScope,
    InvalidPattern,
    PatternWithoutEvidenceGroup,
    InvalidResponseKey,
    DuplicateResponseKey,
    MissingResponse,
    NoResponses,
    /// Empty, blank, or containing a character the core refuses.
    InvalidResponse,
    NameOutsideNamed,
}

impl ConfigErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::UnsupportedFormat => "unsupported_format",
            Self::InvalidLiteral => "invalid_literal",
            Self::DuplicateLiteral => "duplicate_literal",
            Self::InvalidRuleId => "invalid_rule_id",
            Self::DuplicateRuleId => "duplicate_rule_id",
            Self::InvalidIntent => "invalid_intent",
            Self::InvalidSpecificity => "invalid_specificity",
            Self::InvalidLayer => "invalid_layer",
            Self::NoPhrases => "no_phrases",
            Self::MissingKeywordFilters => "missing_keyword_filters",
            Self::InvalidKeywordFilters => "invalid_keyword_filters",
            Self::InvalidScope => "invalid_scope",
            Self::InvalidPattern => "invalid_pattern",
            Self::PatternWithoutEvidenceGroup => "pattern_without_evidence_group",
            Self::InvalidResponseKey => "invalid_response_key",
            Self::DuplicateResponseKey => "duplicate_response_key",
            Self::MissingResponse => "missing_response",
            Self::NoResponses => "no_responses",
            Self::InvalidResponse => "invalid_response",
            Self::NameOutsideNamed => "name_outside_named",
        }
    }
}

/// A refused rules file: what is wrong, where, and details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub kind: ConfigErrorKind,
    /// The field, e.g. `rules[2].phrases[5]` or `responses["GREETING/matched"][0]`.
    pub location: String,
    pub detail: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} ({})",
            self.location,
            self.kind.as_str(),
            self.detail
        )
    }
}

impl std::error::Error for ConfigError {}

fn err(
    kind: ConfigErrorKind,
    location: impl Into<String>,
    detail: impl Into<String>,
) -> ConfigError {
    ConfigError {
        kind,
        location: location.into(),
        detail: detail.into(),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    format: i64,
    /// Intents this file adds to the built-in ones.
    #[serde(default)]
    intents: Vec<String>,
    #[serde(default)]
    endings: Vec<String>,
    rules: Vec<RawRule>,
    context_patterns: Vec<RawPattern>,
    #[serde(default)]
    keyword_filters: Option<RawFilters>,
    /// Intents that are courtesies beside another topic, lightest first.
    #[serde(default)]
    courtesy_intents: Vec<String>,
    responses: RawResponses,
}

/// A file laid over the rules file: everything optional but `format`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOverlay {
    format: i64,
    #[serde(default)]
    intents: Vec<String>,
    #[serde(default)]
    endings: Vec<String>,
    #[serde(default)]
    rules: Vec<RawRule>,
    #[serde(default)]
    context_patterns: Vec<RawPattern>,
    /// Filters for this overlay's keyword rules that have none of their own.
    #[serde(default)]
    keyword_filters: Option<RawFilters>,
    #[serde(default)]
    courtesy_intents: Vec<String>,
    #[serde(default)]
    responses: RawResponses,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFilters {
    max_length: i64,
    #[serde(default)]
    block_before: Vec<String>,
    #[serde(default)]
    block_after: Vec<String>,
    #[serde(default)]
    allow_after: Vec<String>,
}

fn one() -> i64 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    id: String,
    intent: String,
    priority: i64,
    specificity: i64,
    #[serde(default = "one")]
    layer: i64,
    phrases: Vec<String>,
    #[serde(default)]
    signals: Vec<String>,
    #[serde(default)]
    keywords: Vec<String>,
    /// Filters for this rule's keywords, in place of the file's.
    #[serde(default)]
    keyword_filters: Option<RawFilters>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPattern {
    scope: String,
    pattern: String,
}

/// `responses` in file order, duplicates kept so they can be refused
/// (a plain map would silently keep the last one).
#[derive(Default)]
struct RawResponses(Vec<(String, Vec<String>)>);

impl<'de> Deserialize<'de> for RawResponses {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries;
        impl<'de> Visitor<'de> for Entries {
            type Value = RawResponses;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of reply lists")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<RawResponses, A::Error> {
                let mut out = Vec::new();
                while let Some(entry) = map.next_entry::<String, Vec<String>>()? {
                    out.push(entry);
                }
                Ok(RawResponses(out))
            }
        }
        deserializer.deserialize_map(Entries)
    }
}

/// Everything the engine needs from a rules file, checked.
#[derive(Debug, Clone)]
pub(crate) struct Config {
    pub(crate) endings: Vec<Vec<u32>>,
    pub(crate) rules: Vec<Rule>,
    pub(crate) patterns: Vec<ContextPattern>,
    /// The keyword filters of each rule: its own, else the file's.
    pub(crate) filters: Vec<KeywordFilters>,
    pub(crate) courtesy: Vec<Intent>,
    /// Intents the files declared, in order.
    pub(crate) declared: Vec<Intent>,
    pub(crate) responses: Responses,
}

/// A JSON object read as `T`, straight from the text so duplicate keys are
/// still seen (serde would also read a struct from an array).
fn parse_object<T: serde::de::DeserializeOwned>(text: &str, at: &str) -> Result<T, ConfigError> {
    // JSON's own whitespace, not Unicode's.
    let first = text
        .bytes()
        .find(|b| !matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
    if first.is_some_and(|b| b != b'{') {
        return Err(err(ConfigErrorKind::Json, at, "expected a JSON object"));
    }
    serde_json::from_str(text).map_err(|e| err(ConfigErrorKind::Json, at, e.to_string()))
}

fn check_format(format: i64, at: &str) -> Result<(), ConfigError> {
    if format == RULES_FORMAT {
        return Ok(());
    }
    Err(err(
        ConfigErrorKind::UnsupportedFormat,
        at,
        format!("expected {RULES_FORMAT}, got {format}"),
    ))
}

/// The rules file `base` with each of `overlays` laid over it in order:
/// declared intents, endings, context patterns and courtesy intents are
/// added; a rule replaces the rule with its id, else is added; a reply list
/// replaces the list with its key, else is added.
pub(crate) fn load(base: &str, overlays: &[&str]) -> Result<Config, ConfigError> {
    let mut raw: RawFile = parse_object(base, "file")?;
    check_format(raw.format, "format")?;
    let mut rule_at: Vec<String> = (0..raw.rules.len())
        .map(|n| format!("rules[{n}]"))
        .collect();
    let mut intent_at: Vec<String> = (0..raw.intents.len())
        .map(|n| format!("intents[{n}]"))
        .collect();
    for (o, text) in overlays.iter().enumerate() {
        let here = format!("overlay[{o}]");
        let over: RawOverlay = parse_object(text, &here)?;
        check_format(over.format, &format!("{here}.format"))?;
        for (n, name) in over.intents.into_iter().enumerate() {
            raw.intents.push(name);
            intent_at.push(format!("{here}.intents[{n}]"));
        }
        for ending in over.endings {
            if !raw.endings.contains(&ending) {
                raw.endings.push(ending);
            }
        }
        raw.context_patterns.extend(over.context_patterns);
        for name in over.courtesy_intents {
            if !raw.courtesy_intents.contains(&name) {
                raw.courtesy_intents.push(name);
            }
        }
        let mut added: Vec<String> = Vec::new();
        for (n, mut rule) in over.rules.into_iter().enumerate() {
            let at = format!("{here}.rules[{n}]");
            if added.contains(&rule.id) {
                return Err(err(
                    ConfigErrorKind::DuplicateRuleId,
                    format!("{at}.id"),
                    rule.id,
                ));
            }
            added.push(rule.id.clone());
            if !rule.keywords.is_empty() && rule.keyword_filters.is_none() {
                // Tim's filters were written for Tim's keywords.
                rule.keyword_filters = Some(over.keyword_filters.clone().ok_or_else(|| {
                    err(
                        ConfigErrorKind::MissingKeywordFilters,
                        format!("{at}.keywords"),
                        "keywords need keyword_filters, in the rule or the overlay",
                    )
                })?);
            }
            match raw.rules.iter().position(|r| r.id == rule.id) {
                Some(i) => {
                    raw.rules[i] = rule;
                    rule_at[i] = at;
                }
                None => {
                    raw.rules.push(rule);
                    rule_at.push(at);
                }
            }
        }
        let mut keys: Vec<String> = Vec::new();
        for (key, texts) in over.responses.0 {
            if keys.contains(&key) {
                return Err(err(
                    ConfigErrorKind::DuplicateResponseKey,
                    format!("{here}.responses[{key:?}]"),
                    key,
                ));
            }
            keys.push(key.clone());
            match raw.responses.0.iter_mut().find(|(k, _)| *k == key) {
                Some(entry) => entry.1 = texts,
                None => raw.responses.0.push((key, texts)),
            }
        }
    }
    check(raw, &rule_at, &intent_at)
}

/// The declared intents, each checked: a valid new name, declared once.
fn declare(names: &[String], at: &[String]) -> Result<Vec<Intent>, ConfigError> {
    let mut declared: Vec<Intent> = Vec::with_capacity(names.len());
    for (name, at) in names.iter().zip(at) {
        if !Intent::is_custom_name(name) {
            return Err(err(
                ConfigErrorKind::InvalidIntent,
                at,
                format!(
                    "{name:?}: use A-Z, 0-9 and _, start with a letter, at most \
                     {MAX_INTENT_NAME} long, and not a built-in name or SESSION"
                ),
            ));
        }
        if declared.iter().any(|i| i.as_str() == name) {
            return Err(err(
                ConfigErrorKind::InvalidIntent,
                at,
                format!("{name} is declared twice"),
            ));
        }
        declared.push(Intent::Custom(name.as_str().into()));
    }
    Ok(declared)
}

fn check(raw: RawFile, rule_at: &[String], intent_at: &[String]) -> Result<Config, ConfigError> {
    let declared = declare(&raw.intents, intent_at)?;
    let find = |name: &str| {
        Intent::from_name(name).or_else(|| declared.iter().find(|i| i.as_str() == name).cloned())
    };
    let endings = literal_list(&raw.endings, "endings")?;
    let mut rules: Vec<Rule> = Vec::with_capacity(raw.rules.len());
    for (r, at) in raw.rules.iter().zip(rule_at) {
        let rule = check_rule(r, at, &find)?;
        if rules.iter().any(|seen| seen.id == rule.id) {
            return Err(err(
                ConfigErrorKind::DuplicateRuleId,
                format!("{at}.id"),
                rule.id,
            ));
        }
        rules.push(rule);
    }
    let patterns = raw
        .context_patterns
        .iter()
        .enumerate()
        .map(|(n, p)| check_pattern(p, &format!("context_patterns[{n}]")))
        .collect::<Result<Vec<_>, _>>()?;
    let file_filters = raw
        .keyword_filters
        .as_ref()
        .map(|f| check_filters(f, "keyword_filters"))
        .transpose()?;
    let mut filters = Vec::with_capacity(rules.len());
    for ((r, rule), at) in raw.rules.iter().zip(&rules).zip(rule_at) {
        let own = r
            .keyword_filters
            .as_ref()
            .map(|f| check_filters(f, &format!("{at}.keyword_filters")))
            .transpose()?;
        let chosen = own.or_else(|| file_filters.clone());
        if chosen.is_none() && !rule.keywords.is_empty() {
            return Err(err(
                ConfigErrorKind::MissingKeywordFilters,
                format!("{at}.keywords"),
                "keywords need keyword_filters, in the rule or the file",
            ));
        }
        filters.push(chosen.unwrap_or_default());
    }
    let mut courtesy: Vec<Intent> = Vec::with_capacity(raw.courtesy_intents.len());
    for (n, name) in raw.courtesy_intents.iter().enumerate() {
        let at = format!("courtesy_intents[{n}]");
        let intent = find(name)
            .filter(|i| !i.is_reserved())
            .ok_or_else(|| err(ConfigErrorKind::InvalidIntent, &at, name.clone()))?;
        if courtesy.contains(&intent) {
            return Err(err(
                ConfigErrorKind::InvalidIntent,
                at,
                format!("{name} twice"),
            ));
        }
        courtesy.push(intent);
    }
    let responses = check_responses(raw.responses, &courtesy, &declared, &find)?;
    Ok(Config {
        endings,
        rules,
        patterns,
        filters,
        courtesy,
        declared,
        responses,
    })
}

fn check_filters(f: &RawFilters, at: &str) -> Result<KeywordFilters, ConfigError> {
    let max_length = usize::try_from(f.max_length)
        .ok()
        .filter(|&n| n >= 1)
        .ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidKeywordFilters,
                format!("{at}.max_length"),
                format!("{} is not a positive length", f.max_length),
            )
        })?;
    Ok(KeywordFilters {
        max_length,
        block_before: literal_list(&f.block_before, &format!("{at}.block_before"))?,
        block_after: literal_list(&f.block_after, &format!("{at}.block_after"))?,
        allow_after: literal_list(&f.allow_after, &format!("{at}.allow_after"))?,
    })
}

/// A literal must be content and already equal to its normalized form, so the
/// file says exactly what is matched.
fn literal(text: &str, location: &str) -> Result<Vec<u32>, ConfigError> {
    let cps = code_points(text);
    let n = normalize(&cps)
        .map_err(|e| err(ConfigErrorKind::InvalidLiteral, location, e.to_string()))?;
    if n.kind != TextKind::Content {
        return Err(err(
            ConfigErrorKind::InvalidLiteral,
            location,
            format!("{} text", n.kind.as_str()),
        ));
    }
    if n.text != cps {
        return Err(err(
            ConfigErrorKind::InvalidLiteral,
            location,
            "not normalized: remove surrounding whitespace and use NFC",
        ));
    }
    Ok(cps)
}

fn literal_list(items: &[String], location: &str) -> Result<Vec<Vec<u32>>, ConfigError> {
    let mut out: Vec<Vec<u32>> = Vec::with_capacity(items.len());
    for (n, item) in items.iter().enumerate() {
        let here = format!("{location}[{n}]");
        let cps = literal(item, &here)?;
        if out.contains(&cps) {
            return Err(err(ConfigErrorKind::DuplicateLiteral, here, item.clone()));
        }
        out.push(cps);
    }
    Ok(out)
}

/// `[a-z0-9][a-z0-9.-]*`
fn is_rule_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}

fn check_rule(
    r: &RawRule,
    at: &str,
    find: &impl Fn(&str) -> Option<Intent>,
) -> Result<Rule, ConfigError> {
    if !is_rule_id(&r.id) {
        return Err(err(
            ConfigErrorKind::InvalidRuleId,
            format!("{at}.id"),
            format!("{:?} does not match [a-z0-9][a-z0-9.-]*", r.id),
        ));
    }
    let intent = find(&r.intent)
        .filter(|i| *i != Intent::EmptyInput)
        .ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidIntent,
                format!("{at}.intent"),
                format!("{}: not a built-in intent or one in intents", r.intent),
            )
        })?;
    let specificity = u8::try_from(r.specificity)
        .ok()
        .filter(|&s| s <= 2)
        .ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidSpecificity,
                format!("{at}.specificity"),
                format!("{} is not 0, 1 or 2", r.specificity),
            )
        })?;
    let layer = u8::try_from(r.layer)
        .ok()
        .filter(|l| matches!(l, 1 | 2))
        .ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidLayer,
                format!("{at}.layer"),
                format!("{} is not 1 or 2", r.layer),
            )
        })?;
    if r.phrases.is_empty() {
        return Err(err(
            ConfigErrorKind::NoPhrases,
            format!("{at}.phrases"),
            "a rule needs at least one phrase",
        ));
    }
    Ok(Rule {
        id: r.id.clone(),
        intent,
        priority: r.priority,
        specificity,
        layer,
        phrases: literal_list(&r.phrases, &format!("{at}.phrases"))?,
        signals: literal_list(&r.signals, &format!("{at}.signals"))?,
        keywords: literal_list(&r.keywords, &format!("{at}.keywords"))?,
    })
}

fn check_pattern(p: &RawPattern, at: &str) -> Result<ContextPattern, ConfigError> {
    // `direct` is what a clause without a matching pattern gets; a pattern
    // that sets it would let evidence through, so only blocking scopes count.
    let scope = Scope::from_name(&p.scope)
        .filter(|&s| s != Scope::Direct)
        .ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidScope,
                format!("{at}.scope"),
                p.scope.clone(),
            )
        })?;
    let pattern = compile(scope, &p.pattern).map_err(|e| {
        err(
            ConfigErrorKind::InvalidPattern,
            format!("{at}.pattern"),
            e.to_string(),
        )
    })?;
    if !pattern.has_evidence_group() {
        return Err(err(
            ConfigErrorKind::PatternWithoutEvidenceGroup,
            format!("{at}.pattern"),
            "capture group 1 marks the evidence",
        ));
    }
    Ok(pattern)
}

fn check_responses(
    raw: RawResponses,
    courtesy: &[Intent],
    declared: &[Intent],
    find: &impl Fn(&str) -> Option<Intent>,
) -> Result<Responses, ConfigError> {
    let mut lists: Vec<(ResponseKey, Vec<String>)> = Vec::with_capacity(raw.0.len());
    for (name, texts) in raw.0 {
        let at = format!("responses[{name:?}]");
        let key = parse_key(&name, find).ok_or_else(|| {
            err(
                ConfigErrorKind::InvalidResponseKey,
                at.clone(),
                "expected INTENT/path or INTENT/path/named for a path the intent can take, or SESSION/<status>",
            )
        })?;
        if let Slot::Courtesy(intent) = &key.slot
            && !courtesy.contains(intent)
        {
            return Err(err(
                ConfigErrorKind::InvalidResponseKey,
                at,
                "a courtesy reply is only for an intent in courtesy_intents",
            ));
        }
        if lists.iter().any(|(k, _)| *k == key) {
            return Err(err(ConfigErrorKind::DuplicateResponseKey, at, name));
        }
        if texts.is_empty() {
            return Err(err(
                ConfigErrorKind::NoResponses,
                at,
                "a reply list needs at least one reply",
            ));
        }
        for (n, text) in texts.iter().enumerate() {
            let here = format!("{at}[{n}]");
            let cps = code_points(text);
            validate(&cps)
                .map_err(|e| err(ConfigErrorKind::InvalidResponse, &here, e.to_string()))?;
            if strip(&cps).is_empty() {
                return Err(err(ConfigErrorKind::InvalidResponse, here, "blank reply"));
            }
            if texts[..n].contains(text) {
                // Replies cycle: a repeat would be said twice in a row.
                return Err(err(
                    ConfigErrorKind::InvalidResponse,
                    here,
                    "the same reply twice in one list",
                ));
            }
            if !key.named && !key.slot.always_named() && text.contains("{name}") {
                return Err(err(
                    ConfigErrorKind::NameOutsideNamed,
                    here,
                    "{name} is only filled in /named replies and session replies that carry a name",
                ));
            }
        }
        lists.push((key, texts));
    }
    let wanted = Slot::required()
        .chain(
            declared
                .iter()
                .map(|i| Slot::Engine(i.clone(), Path::Matched)),
        )
        .chain(courtesy.iter().map(|i| Slot::Courtesy(i.clone())));
    for slot in wanted {
        let key = ResponseKey {
            slot: slot.clone(),
            named: false,
        };
        if !lists.iter().any(|(k, _)| *k == key) {
            return Err(err(
                ConfigErrorKind::MissingResponse,
                "responses",
                slot.key(),
            ));
        }
    }
    Ok(Responses::new(lists))
}
