//! Batch classifier for tools/evaluate and tools/dev_report: each input line
//! is a JSON string (one message); each output line is the intent, the
//! deciding layer and the rule id, tab-separated. Prints no message text.
//!
//!     printf '"สวัสดีค่ะ"\n' | cargo run -q --release --example classify

use std::io::{self, BufRead, Write};

use timmy_rule::Engine;

fn main() -> io::Result<()> {
    let engine = Engine::builtin();
    let mut out = io::BufWriter::new(io::stdout().lock());
    for line in io::stdin().lock().lines() {
        let line = line?;
        let text: String = serde_json::from_str(&line)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let cps: Vec<u32> = text.chars().map(u32::from).collect();
        match engine.decide(&cps) {
            Ok(d) => writeln!(
                out,
                "{}\t{}\t{}",
                d.intent().as_str(),
                d.layer,
                d.rule_id().unwrap_or("-")
            )?,
            Err(_) => writeln!(out, "UNKNOWN\t0\t-")?,
        }
    }
    out.flush()
}
