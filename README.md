# Timmy_rule

core ภาษาไทยแบบกฎ (rule-based) เขียนด้วย Rust ให้บอตชื่อ **Tim** คุยและเข้าใจสิ่งที่ผู้ใช้พิมพ์ ทำงานในเครื่องทั้งหมด ไม่ใช้ ML หรือ LLM ไม่มี server และไม่เก็บข้อความของผู้ใช้

*A rule-based Thai conversational core in Rust. Fully offline and deterministic: no ML, no server, nothing stored.*

```
> สวัสดีครับ สบายดีไหม
Tim: สวัสดีครับ ผมพร้อมคุยกับคุณอยู่ตรงนี้ครับ แล้วคุณล่ะครับ เป็นยังไงบ้าง
> ผมชื่อเมฆ
Tim: ยินดีที่ได้รู้จักครับ คุณเมฆ
> วันนี้ทำงานทั้งวันเหนื่อยมาก
Tim: เหนื่อยก็พักบ้างนะครับคุณเมฆ
> แม่บอกว่าเหนื่อย
Tim: ผมยังตอบเรื่องนี้ไม่ได้ครับ ลองถามอีกแบบหรือเล่าเพิ่มเติมได้ไหมครับ?   (เรื่องของแม่ ไม่ใช่ผู้ใช้เหนื่อย)
```

## ทำอะไรได้

- **เข้าใจ 19 เรื่อง**
  - ทักทาย, ถามว่าเป็นใคร, ถามว่าทำอะไรได้, ขอบคุณ, ลาก่อน, ขอความช่วยเหลือ
  - คุยเล่น: สบายดีไหม, กินข้าวยัง, โอเค, หัวเราะ, เหนื่อย, ง่วง, เบื่อ, เศร้า, ดีใจ, ชม, บ่น
  - ไม่เข้าใจ และข้อความว่าง
- **รับภาษาแชตจริง:** คำลงท้าย ("สวัสดีค้าบบบ"), คำยืด, คำอังกฤษ (hi, thx, ok, 555), ประโยคยาว และสองเรื่องในข้อความเดียว ("ขอบคุณนะ ง่วงแล้ว")
- **ไม่หลงประโยคหลอก:** ประโยคปฏิเสธ ("ไม่เหนื่อยเลย"), เล่าเรื่องคนอื่น ("เพื่อนเศร้า") และคำถามกลับ ("เหนื่อยไหม")
- **ไม่แน่ใจก็ตอบว่าไม่เข้าใจ:** ไม่เดา และบอกได้เสมอว่ากฎไหนตัดสิน (`rule_id`) และเจอหลักฐานที่ตำแหน่งไหน
- **จำชื่อผู้ใช้ระหว่างคุย:** ใช้ชื่อในคำตอบ และแก้หรือลืมชื่อได้
- **ผลคงที่:** ข้อความเดิมที่จุดเดิมในบทสนทนาได้ผลเดิมทุกครั้ง ทุกแพลตฟอร์ม
- **ใส่ข้อมูลของคุณเองได้:** เพิ่มเรื่องใหม่ กฎ และคำตอบด้วยไฟล์ JSON ของคุณ โดยไม่แก้โค้ด ([คู่มือ](docs/CUSTOM_RULES.md))
- **ใช้เป็น Agent ใน Rust และ Flutter ได้:** ใส่ tool เป็น closure หรือฟังก์ชัน Dart (async ได้) แล้ว `agent.chat("เช็กออเดอร์ 1234")` Tim เรียก tool ให้และตอบจากผล ถามยืนยันในแชตก่อนทำสิ่งที่ย้อนกลับไม่ได้ (`cargo run --example agent`, คู่มือ [Rust](docs/CUSTOM_RULES.md#ใช้-tim-เป็น-agent-ใน-rust) · [Flutter](docs/FLUTTER.md))
- **ใช้ในแอป Android ได้:** ทำงานในเครื่อง ไม่ใช้เน็ต ([วิธีใส่ในแอป Flutter](docs/FLUTTER.md))
- **เรียกฟังก์ชันของคุณเองได้:** Tim บอกว่าควรเรียกฟังก์ชันไหนด้วยค่าอะไร เช่น "เช็กออเดอร์ 1234" → `check_order(order_no="1234")` โปรแกรมของคุณเป็นคนเรียก แล้ว Tim ตอบจากผลลัพธ์ ([คู่มือ](docs/CUSTOM_RULES.md#เรียกฟังก์ชันของคุณเอง))

## เริ่มใช้

ต้องมี Rust stable ที่รองรับ edition 2024 (ทดสอบกับ 1.99.1)

```bash
cargo run --example chat                                       # คุยกับ Tim, /reset เริ่มใหม่, Ctrl-D ออก
cargo run --example chat -- --rules rules/examples/shop.json   # พร้อมกฎของร้านค้าตัวอย่าง
cargo test -p timmy_rule                                       # เทสต์ของ core
```

### ใช้เป็น library (Rust)

```toml
# Cargo.toml
[dependencies]
timmy_rule = { git = "https://github.com/Mosuzzzz/Timmy_rule.git" }
```

```rust
use timmy_rule::{Engine, new_session, transition_str};

let engine = Engine::builtin();
let reply = engine.process_str("ขอบคุณครับ")?;          // reply.intent, reply.response, reply.rule_id

// จำชื่อในบทสนทนา: ผู้เรียกเก็บ state ไว้เอง
let state = new_session("chat-1")?;
let t = transition_str(&engine, "ผมชื่อเมฆ", &state, "chat-1", "t1")?;
let state = t.next_state;
```

แบบ Agent: ใส่ tool เป็น closure แล้วคุยได้เลย Agent จำบทสนทนาเองและเรียก tool ให้

```rust
use timmy_rule::{Agent, Tool};

let mut agent = Agent::builder()
    .tool(Tool::new("check_order")
        .when("เช็กออเดอร์ {order_no:number}")
        .reply("ออเดอร์ {order_no}: {result}")
        .run(|args| Ok(format!("กำลังจัดส่ง ({})", args.get("order_no").unwrap_or_default()))))
    .build()?;
agent.chat("เช็กออเดอร์ 1234")?;   // "ออเดอร์ 1234: กำลังจัดส่ง (1234)"
agent.chat("สวัสดีครับ")?;         // คุยเล่นได้เหมือนเดิม
```

### Python

binding ใช้ Python 3.14 ที่ `.tools/python/` (ตั้งไว้ใน `.cargo/config.toml` ไม่อยู่ใน git) ถ้าใช้ Python ที่อื่นให้ตั้ง `PYO3_PYTHON` ชี้ไปที่ `python3.14`

```bash
python3.14 -B -I tools/build_python.py
python3.14 -B -I bindings/python/chat.py --debug [--rules my_rules.json]
```

```python
import timmy_rule
timmy_rule.process_text("สวัสดีครับ")   # {"intent": "GREETING", "response": ..., "rule_id": "greeting.direct"}
```

`cargo test --workspace` build binding Python ด้วย จึงต้องมี Python 3.14 ตามที่ตั้งไว้ข้างบน

### ใช้ในแอป Flutter (Android)

คู่มือเต็มพร้อมตัวอย่าง วิธีทดสอบ และวิธีแก้ปัญหา: [docs/FLUTTER.md](docs/FLUTTER.md)

**1. เตรียมเครื่อง:** ต้องมี Flutter, Android SDK/NDK และ Rust พร้อม target ของ Android

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
```

**2. เพิ่ม package**

```bash
flutter pub add timmy_rule --git-url=https://github.com/Mosuzzzz/Timmy_rule.git --git-path=bindings/flutter
```

แล้วเพิ่มใน `android/app/build.gradle.kts` ส่วน `defaultConfig`:

```kotlin
ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
```

**3. ใช้งาน**

```dart
import 'package:timmy_rule/timmy_rule.dart';

await RustLib.init();                                  // ครั้งเดียวตอนเปิดแอป

final agent = TimAgent(tools: [                        // หนึ่ง agent = หนึ่งบทสนทนา
  TimTool('check_order',
      when: ['เช็กออเดอร์ {order_no:number}', 'เช็กออเดอร์'],
      ask: 'ขอเลขออเดอร์ด้วยครับ',
      reply: 'ออเดอร์ {order_no}: {result}',
      run: (args) async => await myApi.status(args['order_no']!)),
  TimTool('cancel_order',
      when: ['ยกเลิกออเดอร์ {order_no:number}'],
      confirm: 'จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ',   // ถามก่อนทำ
      reply: 'ยกเลิกออเดอร์ {order_no} แล้วครับ',
      run: (args) async => await myApi.cancel(args['order_no']!)),
]);

final reply = await agent.chat(text);                  // ส่งซ้อนกันได้ ตอบทีละข้อความตามลำดับ
```

- **ประโยคต้องตรงกับ `when` ทั้งประโยค:** ใส่ไว้หลายแบบได้ Tim ใช้แบบที่เจาะจงที่สุดเอง และตัด "ครับ/ค่ะ" ที่ติดมากับค่าท้ายประโยคให้
- **คุยอย่างเดียว:** ไม่มี tool ก็ใช้ `TimAgent(tools: [])` ได้ Tim ยังคุยเล่นและจำชื่อได้
- **การรันครั้งแรกช้า:** ต้องคอมไพล์ Rust ก่อน
- **ยังไม่มี iOS:** และยังไม่ได้ลองบนโทรศัพท์จริง

**ใช้โค้ดในเครื่องที่ยังไม่ได้ commit:** เพิ่มใน `pubspec.yaml` ของแอป (`path` ต้องเยื้องเข้าไปใต้ `timmy_rule`) แล้วรัน `flutter pub get`

```yaml
dependency_overrides:
  timmy_rule:
    path: /path/to/Timmy_rule/bindings/flutter
```

## ใส่ข้อมูลของคุณเอง

เขียนไฟล์ JSON ที่ประกาศเรื่องใหม่ (`intents`) พร้อมกฎและคำตอบ แล้วส่งตอนโหลด:

```rust
let mine = std::fs::read_to_string("my_rules.json")?;
let engine = Engine::builtin_with(&[&mine])?;
```

- **ใน Python:** ใช้ `timmy_rule.Rules([text])`
- **ใน CLI:** ใช้ `--rules FILE`
- **ไฟล์ผิด:** ไม่ถูกใช้ทั้งไฟล์ และข้อความผิดพลาดบอกตำแหน่ง

ดูรายละเอียดและตัวอย่างใน [docs/CUSTOM_RULES.md](docs/CUSTOM_RULES.md) และ [rules/examples/shop.json](rules/examples/shop.json)

## ทำงานอย่างไร

ข้อความผ่าน 3 ชั้น ชั้นแรกที่เจอหลักฐานเป็นตัวตัดสิน:

| ชั้น | ทำอะไร |
| --- | --- |
| 1. exact | จับวลีทั้งประโยคแบบตรงตัว เหมือนต้นแบบทุกอย่าง |
| 2. ending | ตัดคำลงท้ายและคำยืดออกก่อนจับ ("หวัดดีค้าบบ" → "หวัดดี") |
| 3. keyword | หาคำสำคัญในประโยคยาว ผ่านตัวกรองที่กันประโยคปฏิเสธ เล่าต่อ และคำถาม |

เจอหลายเรื่องที่ตัดสินไม่ได้ Tim จะถามกลับ ยกเว้นเรื่องหนึ่งเป็นคำสุภาพ ("สวัสดี", "ขอบคุณ") Tim จะตอบเรื่องหลักพร้อมรับคำสุภาพ

กฎ วลี คำลงท้าย และคำตอบทั้งหมดอยู่ใน [`rules/th.json`](rules/th.json) ไม่ได้เขียนในโค้ด ทุกคำตอบใช้ "ผม" และลงท้าย "ครับ"

## ผลวัด

| ชุด | เข้าใจถูก | เข้าใจผิด | ตอบไม่เข้าใจ (เมื่อควรตอบ) |
| --- | --- | --- | --- |
| ชุดพัฒนา (1,524 ข้อความ) | 94% | 0% | 84% |
| ชุดทดสอบจากข้อความจริง (M5, ก่อนมีคุยเล่น) | 55% | 4.5% | 84% |

- **เทียบต้นแบบ:** บนชุดทดสอบเดียวกัน ต้นแบบเข้าใจถูก 0%
- **ชุดทดสอบ:** เก็บไว้นอก repo ใน repo มีแค่ SHA-256 กฎเขียนจากชุดพัฒนาเท่านั้น
- **ที่มาของข้อมูล:** อยู่ใน [`data/sources.md`](data/sources.md) และ [`data/labeling.md`](data/labeling.md)

## ต้นแบบ

แปลงตรรกะจาก [siwakon8285/thai-anti-scam-ai](https://github.com/siwakon8285/thai-anti-scam-ai) commit `ec0c0cc` มาเขียนใหม่เป็น Rust

- **ต้นแบบเป็นพื้นขั้นต่ำ ไม่ใช่เพดาน:** ข้อความที่ต้นแบบเข้าใจ Tim ต้องเข้าใจเหมือนกัน
- **การตรวจว่าตรงต้นแบบ:**
  - golden test (`tests/golden/` สร้างจากต้นแบบ)
  - differential test (`tools/differential.py` เทียบผลกับต้นแบบทีละข้อความ)
- **ไม่มีโค้ด Python ของต้นแบบอยู่ใน core**

## โครงสร้าง

| ที่ | อะไร |
| --- | --- |
| `core/` | crate `timmy_rule`: ตัดสินใจ, Session, ตรวจไฟล์กฎ (ไม่มี I/O) |
| `bindings/python/` | binding Python (PyO3) และ CLI `chat.py` |
| `bindings/flutter/` | binding Dart (flutter_rust_bridge 2.13.0) package `timmy_rule` สำหรับแอป Flutter |
| `rules/` | `th.json` กฎของ Tim และ `examples/` ตัวอย่างไฟล์เสริม |
| `data/` | ชุดพัฒนา แหล่งข้อมูล และบันทึกการติดป้าย |
| `tests/golden/` | ผลจากต้นแบบที่ใช้เทียบ (ห้ามแก้ด้วยมือ) |
| `tools/` | สร้าง golden, เทียบต้นแบบ, วัดผล, จัดรูปไฟล์กฎ |
| `docs/` | [SPEC.md](docs/SPEC.md) (spec หลัก), [CUSTOM_RULES.md](docs/CUSTOM_RULES.md) (ไฟล์กฎและ Agent) และ [FLUTTER.md](docs/FLUTTER.md) (ใช้ในแอป Flutter) |

## สถานะ

| Milestone | สถานะ |
| --- | --- |
| M1–M6: core, ชั้น 1–3, Session | เสร็จ |
| M7: binding Python | เสร็จ |
| M7: แอปมือถือ (Flutter, Android) | เสร็จบน emulator (โทรศัพท์จริงยังไม่ได้ทดสอบ) |
| M8: คุยเล่น, ประโยคยาว, สองเรื่องในข้อความเดียว, ไฟล์เสริม | เสร็จ (ชุดทดสอบคุยเล่นมีเครื่องมือพร้อม รอสร้าง) |
| M9: เรียกฟังก์ชันของคุณเอง | กลไกเสร็จ (ทดสอบด้วยประโยคที่แต่ง ยังไม่มีชุดทดสอบจริง) |

แผนทั้งหมดอยู่ใน [docs/SPEC.md](docs/SPEC.md)

## ร่วมพัฒนา

อ่าน [AGENTS.md](AGENTS.md) และ [docs/SPEC.md](docs/SPEC.md) ก่อนเริ่มงาน ก่อนส่งงานต้องผ่าน:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace
```

## License

ยังไม่ได้กำหนด (เป็นคำถามที่ยังเปิดอยู่ใน spec)
