//! Messages with a courtesy and a main topic ("สวัสดี สบายดีไหม",
//! "ขอบคุณนะ ง่วงแล้ว"): Tim answers the main topic and acknowledges the
//! courtesy, in the order the user wrote them. Two main topics stay
//! ambiguous, and layer 1 alone stays the prototype. Written before the
//! code (AGENTS.md §4).

use timmy_rule::{Engine, Intent, SelectionBasis, new_session, transition_str};

fn decide(text: &str) -> (&'static str, Option<(&'static str, bool)>) {
    let d = Engine::builtin().decide_str(text).expect("valid");
    let c = d
        .courtesy
        .as_ref()
        .map(|c| (leak(c.intent.as_str()), c.first));
    (leak(d.intent().as_str()), c)
}

/// Intent names are owned by the engine now; the table below compares them
/// as `&'static str`.
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

#[test]
fn the_main_topic_wins_and_the_courtesy_is_kept() {
    for (text, main, courtesy, first) in [
        ("สวัสดีครับ สบายดีไหม", "HOW_ARE_YOU", "GREETING", true),
        ("หวัดดี กินข้าวยัง", "EATEN_YET", "GREETING", true),
        ("ขอบคุณนะ ง่วงแล้ว", "FEEL_SLEEPY", "THANKS", true),
        ("ง่วงแล้ว บายนะ", "FEEL_SLEEPY", "FAREWELL", false),
        ("555 เก่งมาก", "PRAISE", "LAUGH", true),
        ("โอเค ขอบคุณครับ", "THANKS", "ACKNOWLEDGE", true),
        ("ขอบคุณครับ บาย", "FAREWELL", "THANKS", true),
        ("สวัสดีครับ ขอบคุณครับ", "THANKS", "GREETING", true),
    ] {
        assert_eq!(decide(text), (main, Some((courtesy, first))), "{text}");
    }
    let d = Engine::builtin()
        .decide_str("ขอบคุณนะ ง่วงแล้ว")
        .expect("valid");
    assert_eq!(d.selection_basis, Some(SelectionBasis::CourtesyPair));
}

#[test]
fn prototype_pairs_keep_their_basis_and_gain_the_courtesy() {
    let d = Engine::builtin()
        .decide_str("สวัสดีครับ คุณคือใคร")
        .expect("valid");
    assert_eq!(d.intent(), Intent::BotIdentity);
    assert_eq!(d.selection_basis, Some(SelectionBasis::C08IntroQuestion));
    assert_eq!(d.courtesy.map(|c| c.intent), Some(Intent::Greeting));
    let r = Engine::builtin()
        .process_str("สวัสดีครับ คุณคือใคร")
        .expect("valid");
    assert!(r.response.starts_with("สวัสดีครับ ผมชื่อ Tim"), "{}", r.response);
}

#[test]
fn two_main_topics_stay_unknown() {
    for text in ["เหนื่อยจัง เบื่อมาก", "ง่วง เศร้า", "สบายดีไหม กินข้าวยัง"]
    {
        assert_eq!(decide(text), ("UNKNOWN", None), "{text}");
    }
}

#[test]
fn layer_one_alone_is_still_the_prototype() {
    let d = Engine::builtin()
        .with_max_layer(1)
        .decide_str("สวัสดีครับ ขอบคุณครับ")
        .expect("valid");
    assert_eq!(
        d.intent(),
        Intent::Unknown,
        "the prototype finds this ambiguous"
    );
    assert_eq!(d.courtesy, None);
    let d = Engine::builtin()
        .with_max_layer(1)
        .decide_str("สวัสดีครับ คุณคือใคร")
        .expect("valid");
    assert_eq!(d.courtesy, None);
}

#[test]
fn replies_follow_the_users_order() {
    let engine = Engine::builtin();
    let reply = |text: &str| engine.process_str(text).expect("valid").response;
    assert_eq!(
        reply("สวัสดีครับ สบายดีไหม"),
        "สวัสดีครับ ผมพร้อมคุยกับคุณอยู่ตรงนี้ครับ แล้วคุณล่ะครับ เป็นยังไงบ้าง"
    );
    assert_eq!(
        reply("ขอบคุณนะ ง่วงแล้ว"),
        "ยินดีครับ ง่วงก็ไปนอนพักนะครับ ไว้ค่อยมาคุยกันใหม่ครับ"
    );
    assert_eq!(
        reply("ง่วงแล้ว บายนะ"),
        "ง่วงก็ไปนอนพักนะครับ ไว้ค่อยมาคุยกันใหม่ครับ แล้วพบกันใหม่ครับ"
    );
}

#[test]
fn in_a_session_the_name_goes_to_the_main_reply_only() {
    let engine = Engine::builtin();
    let s = new_session("tt").expect("id");
    let s = transition_str(&engine, "ผมชื่อเมฆ", &s, "tt", "t1")
        .expect("intro")
        .next_state;
    let t = transition_str(&engine, "สวัสดีครับ เหนื่อยจัง", &s, "tt", "t2").expect("turn");
    assert_eq!(t.result.response, "สวัสดีครับ เหนื่อยก็พักบ้างนะครับคุณเมฆ");
    assert_eq!(t.next_state.reply_count("GREETING/courtesy"), 1);
    assert_eq!(t.next_state.reply_count("FEEL_TIRED/matched"), 1);
}
