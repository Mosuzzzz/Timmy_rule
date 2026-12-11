//! Definition of done: no panic on at least one million random inputs, and
//! the same input always gives the same decision.
//!
//! The generator is a fixed-seed LCG in this test only (the core has no
//! randomness). Inputs mix the code points the rules care about (Thai, the
//! laugh digit, spaces, Latin, endings) with every kind the validator
//! refuses or treats specially, so every layer and the span mapping run.

use timmy_rule::Engine;

const CASES: usize = 1_000_000;

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }

    fn below(&mut self, n: usize) -> usize {
        self.next() as usize % n
    }
}

const PIECES: &[&str] = &[
    "ขอบคุณ",
    "ขอบคุน",
    "ครับ",
    "ค่ะ",
    "นะ",
    "ๆ",
    "555",
    "5",
    "+",
    " ",
    "  ",
    "สวัสดี",
    "หวัดดี",
    "บาย",
    "ไม่",
    "เขา",
    "บอกว่า",
    "ช่วย",
    "หน่อย",
    "คุณ",
    "ชื่ออะไร",
    "?",
    "hi",
    "THX",
    "a",
    "ก",
    "า",
    "\u{0E47}",
    "\u{200B}",
    "\u{FE0F}",
    "😊",
    "\n",
    "\t",
    "“",
    "”",
    "e\u{301}",
];

fn random_input(rng: &mut Lcg) -> Vec<u32> {
    let mut out = Vec::new();
    for _ in 0..rng.below(8) {
        match rng.below(10) {
            0 => out.push(rng.next() % 0x11_0000), // any code point, surrogates included
            1 => out.push([0x0, 0x7, 0x202E, 0x061C, 0xD800, 0xDFFF][rng.below(6)]),
            _ => out.extend(PIECES[rng.below(PIECES.len())].chars().map(u32::from)),
        }
        // Runs exercise the repeat and laughter rules.
        if rng.below(4) == 0
            && let Some(&last) = out.last()
        {
            for _ in 0..rng.below(5) {
                out.push(last);
            }
        }
    }
    out
}

#[test]
fn a_million_random_inputs_never_panic_and_are_deterministic() {
    let engine = Engine::builtin();
    let mut rng = Lcg(20_261_211);
    let mut decided = 0usize;
    for n in 0..CASES {
        let input = random_input(&mut rng);
        let first = engine.decide(&input);
        if let Ok(d) = &first {
            decided += 1;
            for c in &d.candidates {
                for &(start, end) in &c.spans {
                    assert!(
                        start <= end && end <= d.matching_text.len(),
                        "span out of range: {input:?}"
                    );
                }
            }
        }
        if n % 1000 == 0 {
            assert_eq!(engine.decide(&input), first, "not deterministic: {input:?}");
        }
    }
    assert!(decided > CASES / 10, "too few valid inputs: {decided}");
}
