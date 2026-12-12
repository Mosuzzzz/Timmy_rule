//! Tim as an agent in a Rust program (Mosu, 11 Dec 2569): tools defined in
//! code, called by the agent, and a tool that cannot be undone asked about
//! in the chat first. Written before the code (AGENTS.md §4).

use std::sync::{Arc, Mutex};

use timmy_rule::{Agent, ConfigErrorKind as K, Tool};

/// The calls a tool received, as `name(arg=value, …)`.
type Calls = Arc<Mutex<Vec<String>>>;

fn record(calls: &Calls, name: &str, args: &timmy_rule::Args) {
    let list: Vec<String> = args.iter().map(|(k, v)| format!("{k}={v}")).collect();
    calls
        .lock()
        .expect("lock")
        .push(format!("{name}({})", list.join(",")));
}

fn shop(calls: &Calls) -> Agent {
    let (c1, c2, c3) = (calls.clone(), calls.clone(), calls.clone());
    Agent::builder()
        .tool(
            Tool::new("check_order")
                .when("เช็กออเดอร์ {order_no:number}")
                .when("ออเดอร์ {order_no:number} ถึงไหนแล้ว")
                .when("เช็กออเดอร์")
                .ask("ขอเลขออเดอร์ด้วยครับ")
                .reply("ออเดอร์ {order_no}: {result}")
                .run(move |args| {
                    record(&c1, "check_order", args);
                    match args.get("order_no") {
                        Some("1234") => Ok("ส่งถึงแล้ว".into()),
                        _ => Err("ไม่พบออเดอร์นี้".into()),
                    }
                }),
        )
        .tool(
            Tool::new("find_product")
                .when("ค้นหาสินค้า {product}")
                .when("ร้านมี {product} ไหม")
                .when("ค้นหาสินค้า")
                .ask("อยากให้ค้นหาสินค้าอะไรครับ")
                .reply("{result}")
                .run(move |args| {
                    record(&c2, "find_product", args);
                    Ok(format!("มี {} ครับ", args.get("product").unwrap_or_default()))
                }),
        )
        .tool(
            Tool::new("cancel_order")
                .when("ยกเลิกออเดอร์ {order_no:number}")
                .when("ยกเลิกออเดอร์")
                .ask("จะยกเลิกออเดอร์เลขอะไรครับ")
                .confirm("จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ")
                .reply("ยกเลิกออเดอร์ {order_no} แล้วครับ")
                .run(move |args| {
                    record(&c3, "cancel_order", args);
                    Ok("ok".into())
                }),
        )
        .build()
        .expect("the tools are valid")
}

fn default_reply(key: &str) -> String {
    let doc: serde_json::Value =
        serde_json::from_str(timmy_rule::BUILTIN_RULES_JSON).expect("rules/th.json");
    doc["responses"][key][0]
        .as_str()
        .expect("a reply")
        .to_owned()
}

fn calls(c: &Calls) -> Vec<String> {
    c.lock().expect("lock").clone()
}

fn say(agent: &mut Agent, text: &str) -> String {
    agent.chat(text).expect("valid text")
}

#[test]
fn a_command_calls_the_tool_and_answers_with_its_result() {
    let c = Calls::default();
    let mut agent = shop(&c);
    assert_eq!(say(&mut agent, "เช็กออเดอร์ 1234"), "ออเดอร์ 1234: ส่งถึงแล้ว");
    assert_eq!(say(&mut agent, "ร้านมี Nike Air ไหมครับ"), "มี Nike Air ครับ");
    assert_eq!(
        calls(&c),
        [
            "check_order(order_no=1234)",
            "find_product(product=Nike Air)"
        ]
    );
}

#[test]
fn a_failed_tool_gets_the_default_failed_reply() {
    let c = Calls::default();
    let mut agent = shop(&c);
    let reply = say(&mut agent, "ออเดอร์ 9999 ถึงไหนแล้ว");
    assert!(reply.contains("ไม่พบออเดอร์นี้"), "{reply}");
    assert!(reply.contains("ครับ"), "{reply}");
}

#[test]
fn a_missing_number_is_asked_for_and_the_next_message_can_give_it() {
    let c = Calls::default();
    let mut agent = shop(&c);
    assert_eq!(say(&mut agent, "เช็กออเดอร์ครับ"), "ขอเลขออเดอร์ด้วยครับ");
    assert!(calls(&c).is_empty());
    assert_eq!(say(&mut agent, "๑๒๓๔ ครับ"), "ออเดอร์ 1234: ส่งถึงแล้ว");
    // Only the message right after; anything else goes on as usual.
    assert_eq!(say(&mut agent, "เช็กออเดอร์"), "ขอเลขออเดอร์ด้วยครับ");
    let reply = say(&mut agent, "สวัสดีครับ");
    assert!(!reply.contains("ออเดอร์"), "{reply}");
    say(&mut agent, "1234");
    assert_eq!(calls(&c), ["check_order(order_no=1234)"]);
}

#[test]
fn what_cannot_be_undone_is_asked_in_the_chat_first() {
    let c = Calls::default();
    let mut agent = shop(&c);
    assert_eq!(
        say(&mut agent, "ยกเลิกออเดอร์ 1234"),
        "จะยกเลิกออเดอร์ 1234 ใช่ไหมครับ"
    );
    assert!(calls(&c).is_empty(), "nothing before the answer");
    assert_eq!(say(&mut agent, "ใช่ครับ"), "ยกเลิกออเดอร์ 1234 แล้วครับ");
    assert_eq!(calls(&c), ["cancel_order(order_no=1234)"]);

    // No: nothing is called, and Tim says so (AGENT/CANCELLED).
    say(&mut agent, "ยกเลิกออเดอร์ 5678");
    assert_eq!(
        say(&mut agent, "ไม่เอาดีกว่า"),
        default_reply("AGENT/CANCELLED")
    );
    // Something else: the question is dropped, the message answered as usual.
    say(&mut agent, "ยกเลิกออเดอร์ 5678");
    let reply = say(&mut agent, "สวัสดีครับ");
    assert!(reply.starts_with("สวัสดี"), "{reply}");
    // A late yes confirms nothing.
    say(&mut agent, "ใช่");
    assert_eq!(calls(&c), ["cancel_order(order_no=1234)"]);
}

#[test]
fn no_call_unless_the_user_asks() {
    let c = Calls::default();
    let mut agent = shop(&c);
    for text in [
        "ไม่ต้องยกเลิกออเดอร์ 1234",
        "เขายกเลิกออเดอร์ 1234 ไปแล้ว",
        "เช็กออเดอร์ 1234 เหนื่อยจัง",
        "ใช่",
        "1234",
    ] {
        say(&mut agent, text);
    }
    assert!(calls(&c).is_empty(), "{:?}", calls(&c));
}

#[test]
fn tim_still_chats_and_remembers_the_name() {
    let c = Calls::default();
    let mut agent = shop(&c);
    say(&mut agent, "ผมชื่อเมฆ");
    assert!(say(&mut agent, "ผมชื่ออะไร").contains("เมฆ"));
    assert!(say(&mut agent, "ขอบคุณครับ").contains("ครับ"));
    agent.reset();
    assert!(!say(&mut agent, "ผมชื่ออะไร").contains("เมฆ"));
}

#[test]
fn the_same_conversation_gives_the_same_replies() {
    let script = [
        "สวัสดีครับ",
        "เช็กออเดอร์",
        "1234",
        "ยกเลิกออเดอร์ 1234",
        "ใช่",
        "ขอบคุณครับ",
    ];
    let run = || {
        let c = Calls::default();
        let mut agent = shop(&c);
        let replies: Vec<String> = script.iter().map(|t| say(&mut agent, t)).collect();
        (replies, calls(&c))
    };
    assert_eq!(run(), run());
}

fn refused(name: &str, kind: K, tool: Tool) {
    match Agent::builder().tool(tool).build() {
        Ok(_) => panic!("{name}: accepted"),
        Err(e) => assert_eq!(e.kind, kind, "{name}: {e}"),
    }
}

#[test]
fn bad_tools_are_refused() {
    let ok = |n: &str| {
        Tool::new(n)
            .when("ปิง {n:number}")
            .run(|_| Ok(String::new()))
    };
    Agent::builder()
        .tool(ok("ping"))
        .build()
        .expect("a valid tool");
    refused("bad name", K::InvalidAction, ok("Ping!"));
    refused(
        "no when",
        K::NoPhrases,
        Tool::new("ping").run(|_| Ok(String::new())),
    );
    refused("no run", K::InvalidAction, Tool::new("ping").when("ปิง"));
    refused(
        "slot type",
        K::InvalidTemplate,
        ok("ping").when("ปอง {m:time}"),
    );
    refused(
        "two types",
        K::InvalidTemplate,
        ok("ping").when("ปอง {n:text}"),
    );
    refused(
        "unknown placeholder",
        K::InvalidResponse,
        ok("ping").reply("{m}"),
    );
    match Agent::builder().tool(ok("ping")).tool(ok("ping")).build() {
        Ok(_) => panic!("two tools with one name: accepted"),
        Err(e) => assert_eq!(e.kind, K::InvalidAction, "{e}"),
    }
}

#[test]
fn a_value_given_later_follows_the_same_rules() {
    let c = Calls::default();
    let mut agent = shop(&c);
    // Only a number may come alone: a text value needs the whole sentence.
    assert_eq!(say(&mut agent, "ค้นหาสินค้า"), "อยากให้ค้นหาสินค้าอะไรครับ");
    say(&mut agent, "1234");
    assert!(calls(&c).is_empty(), "{:?}", calls(&c));
    // A number given later for a tool that cannot be undone is asked first.
    assert_eq!(say(&mut agent, "ยกเลิกออเดอร์"), "จะยกเลิกออเดอร์เลขอะไรครับ");
    assert_eq!(say(&mut agent, "1234"), "จะยกเลิกออเดอร์ 1234 ใช่ไหมครับ");
    assert!(calls(&c).is_empty(), "{:?}", calls(&c));
    assert_eq!(say(&mut agent, "ยืนยัน"), "ยกเลิกออเดอร์ 1234 แล้วครับ");
    assert_eq!(calls(&c), ["cancel_order(order_no=1234)"]);
}

#[test]
fn the_core_says_what_to_call_and_the_caller_runs_it() {
    use timmy_rule::{ActionOutcome, AgentStep};
    // No run: the program calls its own functions (the Dart binding does).
    let mut core = Agent::builder()
        .tool(
            Tool::new("check_order")
                .when("เช็กออเดอร์ {order_no:number}")
                .reply("ออเดอร์ {order_no}: {result}"),
        )
        .tool(
            Tool::new("cancel_order")
                .when("ยกเลิกออเดอร์ {order_no:number}")
                .confirm("จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ"),
        )
        .build_core()
        .expect("valid tools");
    assert_eq!(core.tools(), ["check_order", "cancel_order"]);
    let AgentStep::Call(action) = core.chat("เช็กออเดอร์ 1234").expect("valid")
    else {
        panic!("expected a call");
    };
    assert_eq!(action.name, "check_order");
    assert_eq!(action.args, [("order_no".to_owned(), "1234".to_owned())]);
    assert_eq!(
        core.finish(&action, &ActionOutcome::Done("ส่งแล้ว".into())),
        "ออเดอร์ 1234: ส่งแล้ว"
    );
    assert_eq!(
        core.chat("ยกเลิกออเดอร์ 1234").expect("valid"),
        AgentStep::Say("จะยกเลิกออเดอร์ 1234 ใช่ไหมครับ".into())
    );
    assert!(
        matches!(core.chat("ตกลง").expect("valid"), AgentStep::Call(a) if a.name == "cancel_order")
    );
    assert!(matches!(
        core.chat("สวัสดีครับ").expect("valid"),
        AgentStep::Say(_)
    ));
    // build() still needs run for every tool.
    let no_run = Agent::builder().tool(Tool::new("ping").when("ปิง {n:number}"));
    assert!(no_run.build().is_err());
}

/// A rules file with a function of its own and two replies after it.
const OPEN_SHOP: &str = r#"{"format": 1, "intents": ["OPEN_SHOP"],
  "actions": [{"intent": "OPEN_SHOP", "name": "open_shop"}],
  "rules": [{"id": "shop.open", "intent": "OPEN_SHOP", "priority": 0, "specificity": 1,
             "layer": 2, "phrases": ["เปิดร้าน"]}],
  "responses": {"OPEN_SHOP/matched": ["ได้ครับ"], "OPEN_SHOP/missing": ["อะไรครับ"],
                "OPEN_SHOP/done": ["หนึ่งครับ", "สองครับ"],
                "OPEN_SHOP/failed": ["พังหนึ่งครับ", "พังสองครับ"]}}"#;

#[test]
fn an_action_without_a_tool_is_refused_at_build() {
    let e = Agent::builder()
        .rules(OPEN_SHOP)
        .build()
        .expect_err("nothing can run open_shop");
    assert_eq!(e.kind, K::InvalidAction);
    assert!(e.to_string().contains("open_shop"), "{e}");
    // A program that calls the functions itself may have it.
    let core = Agent::builder().rules(OPEN_SHOP).build_core().expect("ok");
    assert!(core.check_tools().is_err());
    let none = Agent::builder().build_core().expect("ok");
    assert!(none.check_tools().is_ok());
}

#[test]
fn replies_after_a_call_take_turns_and_reset_starts_over() {
    use timmy_rule::{ActionOutcome, AgentStep};
    let mut core = Agent::builder().rules(OPEN_SHOP).build_core().expect("ok");
    let AgentStep::Call(a) = core.chat("เปิดร้าน").expect("valid") else {
        panic!("expected a call");
    };
    let done = ActionOutcome::Done(String::new());
    let failed = ActionOutcome::Failed(String::new());
    assert_eq!(core.finish(&a, &done), "หนึ่งครับ");
    assert_eq!(core.finish(&a, &failed), "พังหนึ่งครับ");
    assert_eq!(core.finish(&a, &done), "สองครับ");
    assert_eq!(core.finish(&a, &failed), "พังสองครับ");
    assert_eq!(core.finish(&a, &done), "หนึ่งครับ");
    core.reset();
    assert_eq!(core.finish(&a, &done), "หนึ่งครับ");
}
