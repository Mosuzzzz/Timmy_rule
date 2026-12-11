//! Try Tim in a terminal: one message per line, Ctrl-D to quit. Tim
//! remembers your name for this run only; type /reset to start over.
//!
//!     cargo run --example chat
//!     echo "สวัสดีครับ" | cargo run --example chat
//!     cargo run --example chat -- --rules rules/examples/shop.json
//!
//! `--rules FILE` (more than once for several) lays rules files of your own
//! over Tim's, later files winning (docs/CUSTOM_RULES.md).
//!
//! A development aid, not the M7 CLI. The keyboard and screen live here; the
//! library itself still has no I/O. Messages are not stored anywhere.

use std::io::{self, BufRead, IsTerminal, Write};

use timmy_rule::{Engine, Status, new_session, reset_session, transition_str};

const SESSION_ID: &str = "chat";

fn main() -> io::Result<()> {
    let mut files: Vec<String> = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match (arg.as_str(), args.next()) {
            ("--rules", Some(path)) => files.push(
                std::fs::read_to_string(&path)
                    .map_err(|e| io::Error::new(e.kind(), format!("อ่านไฟล์กฎ {path} ไม่ได้: {e}")))?,
            ),
            _ => {
                eprintln!("ใช้: cargo run --example chat [-- --rules FILE ...]");
                std::process::exit(2);
            }
        }
    }
    let overlays: Vec<&str> = files.iter().map(String::as_str).collect();
    let engine = match Engine::builtin_with(&overlays) {
        Ok(engine) => engine,
        Err(e) => {
            eprintln!("ไฟล์กฎใช้ไม่ได้: {e}");
            std::process::exit(1);
        }
    };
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
