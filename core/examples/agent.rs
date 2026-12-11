//! Tim as an agent with three tools of a made-up shop, in a terminal: one
//! message per line, /reset to start over, Ctrl-D to quit.
//!
//!     cargo run --example agent
//!     printf 'เช็กออเดอร์ 1234\nยกเลิกออเดอร์ 1234\nใช่\n' | cargo run --example agent
//!
//! The orders below are made up. The tools are plain Rust closures: this is
//! all a program needs to give Tim functions of its own.

use std::collections::BTreeMap;
use std::io::{self, BufRead, IsTerminal, Write};
use std::sync::{Arc, Mutex};

use timmy_rule::{Agent, Tool};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let orders = Arc::new(Mutex::new(BTreeMap::from([
        ("1234".to_owned(), "กำลังจัดส่ง ถึงพรุ่งนี้".to_owned()),
        ("5678".to_owned(), "ส่งถึงแล้ว".to_owned()),
    ])));
    let (seen, cancel) = (orders.clone(), orders);
    let mut agent = Agent::builder()
        .tool(
            Tool::new("check_order")
                .when("เช็กออเดอร์ {order_no:number}")
                .when("ออเดอร์ {order_no:number} ถึงไหนแล้ว")
                .when("เช็กออเดอร์")
                .ask("ขอเลขออเดอร์ด้วยครับ")
                .reply("ออเดอร์ {order_no}: {result}")
                .failed("ขอโทษครับ เช็กออเดอร์ {order_no} ไม่ได้ ({result})")
                .run(move |args| {
                    let no = args.get("order_no").unwrap_or_default();
                    let orders = seen.lock().map_err(|e| e.to_string())?;
                    orders
                        .get(no)
                        .cloned()
                        .ok_or_else(|| "ไม่พบออเดอร์นี้".to_owned())
                }),
        )
        .tool(
            Tool::new("cancel_order")
                .when("ยกเลิกออเดอร์ {order_no:number}")
                .confirm("จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ")
                .reply("ยกเลิกออเดอร์ {order_no} แล้วครับ")
                .run(move |args| {
                    let no = args.get("order_no").unwrap_or_default();
                    let mut orders = cancel.lock().map_err(|e| e.to_string())?;
                    orders
                        .remove(no)
                        .map(|_| "ok".to_owned())
                        .ok_or_else(|| "ไม่พบออเดอร์นี้".to_owned())
                }),
        )
        .tool(
            Tool::new("add")
                .when("{a:number} บวก {b:number}")
                .when("{a:number} บวก {b:number} เท่ากับเท่าไหร่")
                .reply("{a} บวก {b} ได้ {result} ครับ")
                .run(|args| {
                    let n = |k| {
                        args.get(k)
                            .and_then(|v| v.parse::<u64>().ok())
                            .ok_or("เลขใหญ่เกินไป")
                    };
                    n("a")?
                        .checked_add(n("b")?)
                        .map(|s| s.to_string())
                        .ok_or_else(|| "เลขใหญ่เกินไป".into())
                }),
        )
        .build()?;

    let interactive = io::stdin().is_terminal();
    if interactive {
        println!("คุยกับ Tim (agent): ลอง \"เช็กออเดอร์ 1234\", \"ยกเลิกออเดอร์ 5678\", \"12 บวก 30\"");
    }
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line == "/reset" {
            agent.reset();
            writeln!(out, "(เริ่มบทสนทนาใหม่)")?;
            continue;
        }
        match agent.chat(&line) {
            Ok(reply) => writeln!(out, "Tim: {reply}")?,
            Err(e) => writeln!(out, "ข้อความใช้ไม่ได้: {e}")?,
        }
    }
    Ok(())
}
