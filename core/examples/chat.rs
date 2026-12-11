//! Try Tim in a terminal: one message per line, Ctrl-D to quit. Tim
//! remembers your name for this run only; type /reset to start over.
//!
//!     cargo run --example chat
//!     echo "สวัสดีครับ" | cargo run --example chat
//!
//! A development aid, not the M7 CLI. The keyboard and screen live here; the
//! library itself still has no I/O. Messages are not stored anywhere.

use std::io::{self, BufRead, IsTerminal, Write};

use timmy_rule::{Engine, Status, new_session, reset_session, transition_str};

const SESSION_ID: &str = "chat";

fn main() -> io::Result<()> {
    let engine = Engine::builtin();
    let Ok(mut state) = new_session(SESSION_ID) else {
        return Ok(());
    };
    let interactive = io::stdin().is_terminal();
    let mut out = io::stdout().lock();
    if interactive {
        writeln!(
            out,
            "คุยกับ Tim: พิมพ์ข้อความแล้วกด Enter, /reset เริ่มใหม่, Ctrl-D เพื่อออก"
        )?;
        write!(out, "> ")?;
        out.flush()?;
    }
    for (n, line) in io::stdin().lock().lines().enumerate() {
        let line = line?;
        if line == "/reset" {
            if let Ok(next) = reset_session(&state, SESSION_ID) {
                state = next;
            }
            writeln!(out, "(เริ่มบทสนทนาใหม่)")?;
        } else {
            match transition_str(&engine, &line, &state, SESSION_ID, &format!("t{n}")) {
                Ok(t) => {
                    let r = &t.result;
                    let label = match (&r.delegated, r.status) {
                        (Some(d), _) => {
                            format!("{} {}", d.intent().as_str(), d.rule_id().unwrap_or("-"))
                        }
                        (None, Status::Delegated) => "DELEGATED".to_owned(),
                        (None, s) => format!(
                            "{} {}",
                            s.as_str(),
                            r.evidence.rule_id.as_deref().unwrap_or("-")
                        ),
                    };
                    writeln!(out, "[{label}] {}", r.response)?;
                    if t.base == state.version {
                        state = t.next_state;
                    }
                }
                Err(e) => writeln!(out, "ข้อความใช้ไม่ได้: {e}")?,
            }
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
