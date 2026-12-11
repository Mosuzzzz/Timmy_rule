//! Try Tim in a terminal: one message per line, Ctrl-D to quit.
//!
//!     cargo run --example chat
//!     echo "สวัสดีครับ" | cargo run --example chat
//!
//! A development aid, not the M7 CLI. The keyboard and screen live here; the
//! library itself still has no I/O. Messages are not stored anywhere.

use std::io::{self, BufRead, IsTerminal, Write};

use timmy_rule::Engine;

fn main() -> io::Result<()> {
    let engine = Engine::builtin();
    let interactive = io::stdin().is_terminal();
    let mut out = io::stdout().lock();
    if interactive {
        writeln!(out, "คุยกับ Tim: พิมพ์ข้อความแล้วกด Enter, Ctrl-D เพื่อออก")?;
        write!(out, "> ")?;
        out.flush()?;
    }
    for line in io::stdin().lock().lines() {
        let line = line?;
        match engine.process_str(&line) {
            Ok(reply) => match reply.rule_id {
                Some(rule) => writeln!(
                    out,
                    "{} ({rule}): {}",
                    reply.intent.as_str(),
                    reply.response
                )?,
                None => writeln!(out, "{}: {}", reply.intent.as_str(), reply.response)?,
            },
            Err(e) => writeln!(out, "ข้อความใช้ไม่ได้: {e}")?,
        }
        if interactive {
            write!(out, "> ")?;
            out.flush()?;
        }
    }
    if interactive {
        writeln!(out)?;
    }
    Ok(())
}
