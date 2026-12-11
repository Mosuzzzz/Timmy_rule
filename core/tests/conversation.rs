//! M6 criterion: sample conversations match, state included, after every
//! message. Written before the code (AGENTS.md §4).
//!
//! - the n-th answer of an intent/path (or session status) uses its n-th
//!   reply in file order and the last one repeats (SPEC: การเลือกคำตอบ), so
//!   a repeated greeting gets a different reply;
//! - a known name goes into `/named` replies;
//! - metadata and snapshots are checked; reset forgets the name and the
//!   reply order; the same conversation twice gives the same text.

use timmy_rule::{
    Engine, Intent, SessionError, SessionState, Status, new_session, reset_session, transition,
};

const ID: &str = "chat-1";

struct Chat {
    engine: Engine,
    state: SessionState,
    turn: usize,
}

impl Chat {
    fn new() -> Chat {
        Chat {
            engine: Engine::builtin(),
            state: new_session(ID).expect("id"),
            turn: 0,
        }
    }

    /// Send one message and commit the next state; returns (status, reply).
    fn say(&mut self, text: &str) -> (Status, String) {
        self.turn += 1;
        let cps: Vec<u32> = text.chars().map(u32::from).collect();
        let t = transition(
            &self.engine,
            &cps,
            &self.state,
            ID,
            &format!("t{}", self.turn),
        )
        .expect("turn");
        assert_eq!(t.base, self.state.version, "base is the current version");
        self.state = t.next_state;
        (t.result.status, t.result.response)
    }

    fn reply(&mut self, text: &str) -> String {
        self.say(text).1
    }
}

#[test]
fn greetings_rotate_and_use_the_name_once_known() {
    let mut c = Chat::new();
    assert_eq!(c.reply("สวัสดีครับ"), "สวัสดีครับ ยินดีที่ได้คุยด้วยครับ");
    assert_eq!(c.reply("สวัสดีครับ"), "สวัสดีอีกครั้งครับ มีอะไรให้ผมช่วยไหมครับ");
    assert_eq!(
        c.say("ผมชื่อเมฆครับ"),
        (Status::Set, "ยินดีที่ได้รู้จักครับ คุณเมฆ".into())
    );
    // The greeting count continues; the named list is used from now on, and
    // past its end it starts again (Mosu, 11 Dec 2569; was: the last repeats).
    assert_eq!(c.reply("หวัดดี"), "ทักกันอีกแล้วนะครับคุณเมฆ");
    assert_eq!(c.reply("สวัสดีครับ"), "สวัสดีครับคุณเมฆ");
    assert_eq!(c.reply("บาย"), "แล้วพบกันใหม่ครับคุณเมฆ");
    assert_eq!(c.reply("บาย"), "ไว้คุยกันใหม่นะครับคุณเมฆ");
    assert_eq!(c.reply("ผมชื่ออะไรนะ"), "คุณบอกให้ผมเรียกคุณว่า เมฆ ครับ");
}

#[test]
fn state_after_every_message() {
    let mut c = Chat::new();
    c.say("สวัสดีครับ");
    assert_eq!(
        (c.state.version.generation, c.state.version.revision),
        (0, 0)
    );
    assert_eq!(c.state.reply_count("GREETING/matched"), 1);
    assert!(c.state.name_fact.is_none());

    c.say("ผมชื่อเมฆ");
    assert_eq!(c.state.version.revision, 1);
    let fact = c.state.name_fact.clone().expect("name");
    assert_eq!(
        (fact.value.as_str(), fact.provenance.turn_id.as_str()),
        ("เมฆ", "t2")
    );
    assert_eq!(fact.provenance.span, (6, 9));
    assert_eq!(c.state.reply_count("SESSION/SET"), 1);

    assert_eq!(c.say("ผมชื่อฟ้า").0, Status::Conflict);
    assert_eq!(c.state.version.revision, 1, "a conflict does not write");
    assert_eq!(c.say("เมื่อกี้บอกชื่อผิด จริง ๆ ผมชื่อฟ้า").0, Status::Corrected);
    assert_eq!(c.state.version.revision, 2);
    assert_eq!(
        c.state.name_fact.as_ref().map(|f| f.value.as_str()),
        Some("ฟ้า")
    );

    let before = c.state.clone();
    c.state = reset_session(&c.state, ID).expect("reset");
    assert_eq!(
        (c.state.version.generation, c.state.version.revision),
        (1, 0)
    );
    assert!(c.state.name_fact.is_none());
    assert_eq!(
        c.state.reply_count("GREETING/matched"),
        0,
        "reset forgets the order"
    );
    assert_ne!(before, c.state);
    assert_eq!(c.reply("สวัสดีครับ"), "สวัสดีครับ ยินดีที่ได้คุยด้วยครับ");
}

#[test]
fn unknown_and_thanks_rotate_too() {
    let mut c = Chat::new();
    let a = c.reply("asdf");
    let b = c.reply("asdf");
    assert_ne!(a, b, "a repeated message gets a different reply");
    let replies: Vec<String> = (0..4).map(|_| c.reply("ขอบคุณครับ")).collect();
    assert_eq!(replies[0], "ยินดีครับ");
    assert_ne!(replies[1], replies[0]);
    assert_ne!(replies[2], replies[1]);
    // Mosu chose 11 Dec 2569: past the end the list starts again, so the
    // same reply never comes twice in a row.
    assert_eq!(replies[3], replies[0], "past the end the list starts again");
}

#[test]
fn delegated_turns_keep_the_engine_decision() {
    let engine = Engine::builtin();
    let state = new_session(ID).expect("id");
    let cps: Vec<u32> = "สวัสดีค่ะ".chars().map(u32::from).collect();
    let t = transition(&engine, &cps, &state, ID, "t1").expect("turn");
    assert_eq!(t.result.status, Status::Delegated);
    let d = t.result.delegated.expect("decision");
    assert_eq!((d.intent(), d.layer), (Intent::Greeting, 2));
}

#[test]
fn metadata_and_snapshots_are_checked() {
    let engine = Engine::builtin();
    for bad in ["", "A B", "ก", "A\n", &"A".repeat(65)] {
        assert_eq!(
            new_session(bad),
            Err(SessionError::InvalidMetadata),
            "{bad:?}"
        );
    }
    let state = new_session("B").expect("id");
    let text: Vec<u32> = "ผมชื่ออะไร".chars().map(u32::from).collect();
    for (sid, tid) in [("A", "t"), ("B", ""), ("B", "t\n"), ("B", &"0".repeat(65))] {
        assert_eq!(
            transition(&engine, &text, &state, sid, tid).map(|_| ()),
            Err(SessionError::InvalidMetadata),
            "{sid:?} {tid:?}"
        );
    }
    assert_eq!(
        reset_session(&state, "A"),
        Err(SessionError::InvalidMetadata)
    );

    let named = transition(
        &engine,
        &"ผมชื่อเมฆ".chars().map(u32::from).collect::<Vec<_>>(),
        &state,
        "B",
        "t1",
    )
    .expect("intro")
    .next_state;
    let mut broken = Vec::new();
    let mut s = named.clone();
    s.version.revision = 0; // a name without a write
    broken.push(s);
    let mut s = state.clone();
    s.version.revision = 1; // a write without a name
    broken.push(s);
    let mut s = named.clone();
    if let Some(f) = s.name_fact.as_mut() {
        f.value = "เมฆ ".into(); // not a valid name
    }
    broken.push(s);
    let mut s = named.clone();
    if let Some(f) = s.name_fact.as_mut() {
        f.provenance.span = (0, 1); // span length differs from the name
    }
    broken.push(s);
    let mut s = named.clone();
    if let Some(f) = s.name_fact.as_mut() {
        f.provenance.rule_id = "name.recall".into(); // not a writing rule
    }
    broken.push(s);
    let mut s = named.clone();
    s.version.session_id = "bad id".into();
    broken.push(s);
    for s in broken {
        assert_eq!(
            reset_session(&s, "B"),
            Err(SessionError::InvalidState),
            "{s:?}"
        );
        assert_eq!(
            transition(&engine, &text, &s, "B", "t2").map(|_| ()),
            Err(SessionError::InvalidState)
        );
    }
    let surrogate = [0xD800];
    assert!(matches!(
        transition(&engine, &surrogate, &state, "B", "t1"),
        Err(SessionError::InvalidInput(_))
    ));
}

#[test]
fn the_same_conversation_twice_is_identical() {
    let script = [
        "สวัสดีครับ",
        "ผมชื่อเมฆ",
        "สวัสดีครับ",
        "คุณชื่ออะไร",
        "ขอบคุณครับ",
        "asdf",
        "บาย",
        "ผมชื่อฟ้าใช่ไหม",
        "เพื่อนผมชื่อฝน",
        "ใช่",
    ];
    let run = || {
        let mut c = Chat::new();
        script
            .iter()
            .map(|t| {
                let (status, reply) = c.say(t);
                (status, reply, c.state.clone())
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(run(), run());
}

#[test]
fn a_friend_name_is_said_back_not_the_users() {
    let mut c = Chat::new();
    assert_eq!(c.reply("เพื่อนผมชื่อฝน"), "อ๋อ คุณมีเพื่อนชื่อฝนนี่เองครับ");
    c.say("ผมชื่อเมฆ");
    assert_eq!(c.reply("เพื่อนผมชื่อฟ้า"), "อ๋อ คุณมีเพื่อนชื่อฟ้านี่เองครับ");
    assert_eq!(c.state.name_fact.map(|f| f.value), Some("เมฆ".into()));
}
