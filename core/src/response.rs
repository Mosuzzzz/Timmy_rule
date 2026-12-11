//! Tim's replies, loaded from `rules/th.json` (`responses`).
//!
//! Each intent/path has one or more replies; `/named` lists hold the replies
//! that use `{name}` (M6). Until M6 the engine uses the first plain reply.

use crate::resolver::Path;
use crate::rules::Intent;

/// Every intent/path pair a decision can produce (the prototype's
/// `_REQUIRED_TEMPLATES`); each needs a reply list.
pub(crate) const REQUIRED: [(Intent, Path); 11] = [
    (Intent::Greeting, Path::Matched),
    (Intent::BotIdentity, Path::Matched),
    (Intent::BotCapabilities, Path::Matched),
    (Intent::Thanks, Path::Matched),
    (Intent::Farewell, Path::Matched),
    (Intent::Help, Path::Matched),
    (Intent::Unknown, Path::Matched),
    (Intent::Unknown, Path::NoMatch),
    (Intent::Unknown, Path::Ambiguity),
    (Intent::Unknown, Path::FormatOnly),
    (Intent::EmptyInput, Path::Empty),
];

/// Where a reply list is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ResponseKey {
    pub(crate) intent: Intent,
    pub(crate) path: Path,
    /// A `/named` list: replies that contain `{name}`.
    pub(crate) named: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Responses {
    lists: Vec<(ResponseKey, Vec<String>)>,
}

impl Responses {
    pub(crate) fn new(lists: Vec<(ResponseKey, Vec<String>)>) -> Responses {
        Responses { lists }
    }

    pub(crate) fn list(&self, key: ResponseKey) -> Option<&[String]> {
        self.lists
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, list)| list.as_slice())
    }

    /// The first plain reply for an intent/path.
    pub(crate) fn first(&self, intent: Intent, path: Path) -> Option<&str> {
        let key = ResponseKey {
            intent,
            path,
            named: false,
        };
        self.list(key)?.first().map(String::as_str)
    }
}

/// Parse a `responses` key: `INTENT/path` or `INTENT/path/named`, where the
/// intent/path pair is one a decision can produce.
pub(crate) fn parse_key(key: &str) -> Option<ResponseKey> {
    let mut parts = key.split('/');
    let intent = Intent::from_name(parts.next()?)?;
    let path_name = parts.next()?;
    let path = REQUIRED
        .iter()
        .map(|&(_, p)| p)
        .find(|p| p.as_str() == path_name)?;
    let named = match parts.next() {
        None => false,
        Some("named") => true,
        Some(_) => return None,
    };
    if parts.next().is_some() || !REQUIRED.contains(&(intent, path)) {
        return None;
    }
    Some(ResponseKey {
        intent,
        path,
        named,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_only_for_reachable_pairs() {
        for (intent, path) in REQUIRED {
            let key = format!("{}/{}", intent.as_str(), path.as_str());
            let parsed = parse_key(&key).expect("required key parses");
            assert_eq!(
                (parsed.intent, parsed.path, parsed.named),
                (intent, path, false)
            );
            assert!(parse_key(&format!("{key}/named")).is_some_and(|k| k.named));
            assert!(parse_key(&format!("{key}/other")).is_none());
            assert!(parse_key(&format!("{key}/named/x")).is_none());
        }
        for bad in [
            "",
            "GREETING",
            "GREETING/",
            "GREETING/no_match",
            "greeting/matched",
            "EMPTY_INPUT/matched",
            "HELLO/matched",
            "UNKNOWN/empty",
        ] {
            assert!(parse_key(bad).is_none(), "{bad}");
        }
    }
}
