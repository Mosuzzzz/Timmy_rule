//! Tim's replies, loaded from `rules/th.json` (`responses`).
//!
//! Keys are `INTENT/path` for engine decisions, with an optional
//! `INTENT/path/named` list used once the session knows the user's name, and
//! `SESSION/<status>` for the session's own replies about names, and
//! `INTENT/courtesy` for the short acknowledgement of a courtesy said along
//! with another topic ("สวัสดีครับ" before the reply to "สบายดีไหม"). The n-th time
//! a key is answered in a conversation uses its n-th reply in file order; past
//! the end the list starts again, and a list has no repeats, so the same reply
//! never comes twice in a row (Mosu, 11 Dec 2569).

use crate::actions::fill;
use crate::resolver::Path;
use crate::rules::Intent;

/// Every built-in intent/path pair a decision can produce (the prototype's
/// `_REQUIRED_TEMPLATES`); each needs a reply list. A declared intent needs
/// `INTENT/matched`.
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

/// Whether a decision can give `intent` the path `path`; an intent with an
/// action also has `missing`, `done` and `failed`.
fn reachable(intent: &Intent, path: Path, has_action: bool) -> bool {
    match intent {
        Intent::Custom(_) => {
            path == Path::Matched
                || (has_action && matches!(path, Path::Missing | Path::Done | Path::Failed))
        }
        _ => REQUIRED.iter().any(|(i, p)| i == intent && *p == path),
    }
}

/// The session's reply slots (`SESSION/<slot>`), all required, and whether
/// the slot always has a name to fill `{name}` with.
pub(crate) const SESSION_SLOTS: [(&str, bool); 15] = [
    ("SET", true),
    ("REPEATED", false),
    ("CONFLICT", false),
    ("CORRECTED", true),
    ("UNKNOWN_NAME", false),
    ("RECALLED", true),
    ("CONFIRMED_MATCH", true),
    ("CONFIRMED_MISMATCH", true),
    ("CLARIFY", false),
    ("WITHDRAWAL_UNSUPPORTED", false),
    ("AFFIRMATION_CLARIFICATION", false),
    ("THIRD_PARTY_ACKNOWLEDGED", true),
    ("INVALID_NAME/EMPTY_NAME", false),
    ("INVALID_NAME/NAME_TOO_LONG", false),
    ("INVALID_NAME/INVALID_NAME_VALUE", false),
];

/// The agent's default replies (`AGENT/<slot>`): copied into a tool that has
/// none of its own, and the reply to a "no" before a tool runs.
pub(crate) const AGENT_SLOTS: [&str; 5] = ["MATCHED", "MISSING", "DONE", "FAILED", "CANCELLED"];

pub(crate) const AGENT_PREFIX: &str = "AGENT/";
pub(crate) const SESSION_PREFIX: &str = "SESSION/";
pub(crate) const COURTESY_PATH: &str = "courtesy";

/// What a reply list answers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum Slot {
    Engine(Intent, Path),
    /// An entry of `SESSION_SLOTS`.
    Session(&'static str),
    /// The acknowledgement of a courtesy intent beside another topic.
    Courtesy(Intent),
    /// An entry of `AGENT_SLOTS`.
    Agent(&'static str),
}

impl Slot {
    /// The key without `/named`; the session counts replies under it.
    pub(crate) fn key(&self) -> String {
        match self {
            Slot::Engine(intent, path) => format!("{}/{}", intent.as_str(), path.as_str()),
            Slot::Session(name) => format!("{SESSION_PREFIX}{name}"),
            Slot::Courtesy(intent) => format!("{}/{COURTESY_PATH}", intent.as_str()),
            Slot::Agent(name) => format!("{AGENT_PREFIX}{name}"),
        }
    }

    /// Whether `{name}` may appear in the plain list.
    pub(crate) fn always_named(&self) -> bool {
        match self {
            Slot::Engine(..) | Slot::Courtesy(_) | Slot::Agent(_) => false,
            Slot::Session(name) => SESSION_SLOTS.iter().any(|&(n, named)| n == *name && named),
        }
    }

    /// Every slot that needs a reply list, besides those of declared and
    /// courtesy intents.
    pub(crate) fn required() -> impl Iterator<Item = Slot> {
        REQUIRED
            .iter()
            .map(|(i, p)| Slot::Engine(i.clone(), *p))
            .chain(SESSION_SLOTS.iter().map(|&(n, _)| Slot::Session(n)))
    }
}

/// Where a reply list is used.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ResponseKey {
    pub(crate) slot: Slot,
    /// A `/named` list: replies that contain `{name}`, used once the name is
    /// known.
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

    fn list(&self, slot: &Slot, named: bool) -> Option<&[String]> {
        self.lists
            .iter()
            .find(|(k, _)| k.slot == *slot && k.named == named)
            .map(|(_, list)| list.as_slice())
    }

    /// The plain reply list for `slot`.
    pub(crate) fn list_of(&self, slot: &Slot) -> Option<&[String]> {
        self.list(slot, false)
    }

    /// The first plain reply for an intent/path.
    pub(crate) fn first(&self, intent: Intent, path: Path) -> Option<&str> {
        self.list(&Slot::Engine(intent, path), false)?
            .first()
            .map(String::as_str)
    }

    /// The reply for the `count`-th earlier answer of `slot` (0 = first
    /// time), cycling through the list, with `{name}` filled. The `/named` list is used when `name` is
    /// given and the list exists.
    pub(crate) fn pick(&self, slot: &Slot, name: Option<&str>, count: u32) -> Option<String> {
        self.pick_with(slot, name, count, &[])
    }

    /// `pick` with an action's `{slot}` values (and `{result}`) filled too,
    /// all in one pass.
    pub(crate) fn pick_with(
        &self,
        slot: &Slot,
        name: Option<&str>,
        count: u32,
        values: &[(&str, &str)],
    ) -> Option<String> {
        let list = name
            .and_then(|_| self.list(slot, true))
            .or_else(|| self.list(slot, false))?;
        let index = usize::try_from(count)
            .unwrap_or(usize::MAX)
            .checked_rem(list.len())?;
        let reply = list.get(index)?;
        let mut all: Vec<(&str, &str)> = name.map(|n| ("name", n)).into_iter().collect();
        all.extend_from_slice(values);
        Some(fill(reply, &all))
    }
}

/// Parse a `responses` key: `INTENT/path` or `INTENT/path/named` for a pair a
/// decision can produce, `INTENT/courtesy`, or `SESSION/<slot>`. `intent`
/// finds an intent by name, declared ones included.
pub(crate) fn parse_key(
    key: &str,
    intent: impl Fn(&str) -> Option<Intent>,
    has_action: impl Fn(&Intent) -> bool,
) -> Option<ResponseKey> {
    if let Some(name) = key.strip_prefix(AGENT_PREFIX) {
        let &slot = AGENT_SLOTS.iter().find(|&&n| n == name)?;
        return Some(ResponseKey {
            slot: Slot::Agent(slot),
            named: false,
        });
    }
    if let Some(name) = key.strip_prefix(SESSION_PREFIX) {
        let &(slot, _) = SESSION_SLOTS.iter().find(|&&(n, _)| n == name)?;
        return Some(ResponseKey {
            slot: Slot::Session(slot),
            named: false,
        });
    }
    let mut parts = key.split('/');
    let intent = intent(parts.next()?)?;
    let path_name = parts.next()?;
    if path_name == COURTESY_PATH {
        // Whether the intent is a courtesy intent is the loader's check.
        if parts.next().is_some() || intent.is_reserved() {
            return None;
        }
        return Some(ResponseKey {
            slot: Slot::Courtesy(intent),
            named: false,
        });
    }
    let path = Path::ALL.into_iter().find(|p| p.as_str() == path_name)?;
    let named = match parts.next() {
        None => false,
        Some("named") => true,
        Some(_) => return None,
    };
    if parts.next().is_some() || !reachable(&intent, path, has_action(&intent)) {
        return None;
    }
    Some(ResponseKey {
        slot: Slot::Engine(intent, path),
        named,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_parse_only_for_reachable_pairs() {
        let custom = |n: &str| {
            Intent::from_name(n).or_else(|| (n == "SHOP").then(|| Intent::Custom("SHOP".into())))
        };
        let parse_key = |k: &str| parse_key(k, custom, |_| false);
        let shop = (Intent::Custom("SHOP".into()), Path::Matched);
        for (intent, path) in REQUIRED.into_iter().chain([shop]) {
            let key = format!("{}/{}", intent.as_str(), path.as_str());
            let parsed = parse_key(&key).expect("required key parses");
            assert_eq!(parsed.slot, Slot::Engine(intent, path));
            assert!(!parsed.named);
            assert_eq!(parsed.slot.key(), key);
            assert!(parse_key(&format!("{key}/named")).is_some_and(|k| k.named));
            assert!(parse_key(&format!("{key}/other")).is_none());
            assert!(parse_key(&format!("{key}/named/x")).is_none());
        }
        for name in AGENT_SLOTS {
            let key = format!("AGENT/{name}");
            assert_eq!(parse_key(&key).expect("agent key parses").slot.key(), key);
        }
        for (name, _) in SESSION_SLOTS {
            let key = format!("SESSION/{name}");
            let parsed = parse_key(&key).expect("session key parses");
            assert_eq!(parsed.slot.key(), key);
            assert!(parse_key(&format!("{key}/named")).is_none());
        }
        for bad in [
            "",
            "GREETING",
            "GREETING/",
            "GREETING/no_match",
            "greeting/matched",
            "EMPTY_INPUT/matched",
            "HELLO/matched",
            "SHOP/no_match",
            "SHOP/empty",
            "UNKNOWN/empty",
            "SESSION/",
            "SESSION/DELEGATED",
            "AGENT/",
            "AGENT/OTHER",
            "AGENT/matched",
            "AGENT/MATCHED/named",
            "SESSION/INVALID_NAME",
            "SESSION/set",
        ] {
            assert!(parse_key(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn replies_go_in_order_and_start_again() {
        let slot = Slot::Engine(Intent::Thanks, Path::Matched);
        let r = Responses::new(vec![
            (
                ResponseKey {
                    slot: slot.clone(),
                    named: false,
                },
                vec!["a".into(), "b".into()],
            ),
            (
                ResponseKey {
                    slot: slot.clone(),
                    named: true,
                },
                vec!["n{name}".into()],
            ),
        ]);
        let got: Vec<_> = (0..4).map(|n| r.pick(&slot, None, n)).collect();
        assert_eq!(got, ["a", "b", "a", "b"].map(|s| Some(s.to_owned())));
        assert_eq!(r.pick(&slot, None, u32::MAX).as_deref(), Some("b"));
        assert_eq!(r.pick(&slot, Some("เมฆ"), 0).as_deref(), Some("nเมฆ"));
        assert_eq!(
            r.pick(&slot, Some("เมฆ"), u32::MAX).as_deref(),
            Some("nเมฆ")
        );
        let other = Slot::Engine(Intent::Help, Path::Matched);
        assert_eq!(r.pick(&other, None, 0), None);
    }
}
