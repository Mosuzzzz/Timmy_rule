# ใส่ข้อมูลของคุณเองให้ Tim

Tim อ่านกฎจาก `rules/th.json` คุณเพิ่มเรื่องใหม่ วลี และคำตอบของคุณเองได้ด้วย **ไฟล์เสริม** ที่วางทับไฟล์ของ Tim ตอนโหลด โดยไม่ต้องแก้ไฟล์ของ Tim และไม่ต้องแก้โค้ด Rust เมื่ออัปเดต Tim ไฟล์ของคุณก็ยังใช้ได้

ตัวอย่างพร้อมใช้: [`rules/examples/shop.json`](../rules/examples/shop.json) (ร้านค้าที่ตอบเวลาเปิดและที่ตั้งร้าน)

## ลองคุย

```bash
# Rust
cargo run --example chat -- --rules rules/examples/shop.json

# Python (build ก่อนครั้งแรก)
.tools/python/cpython-3.14-macos-aarch64-none/bin/python3.14 -B -I tools/build_python.py
.tools/python/cpython-3.14-macos-aarch64-none/bin/python3.14 -B -I bindings/python/chat.py --debug --rules rules/examples/shop.json
```

```
> สวัสดีครับ ร้านเปิดกี่โมง
Tim: สวัสดีครับ ร้านเปิดทุกวัน 9 โมงเช้าถึง 2 ทุ่มครับ  [SHOP_HOURS shop.hours L2]
```

ใส่ `--rules` ได้หลายไฟล์ ไฟล์หลังชนะไฟล์หน้า

## ใช้ในโค้ด

```rust
let mine = std::fs::read_to_string("my_rules.json")?;
let engine = timmy_rule::Engine::builtin_with(&[&mine])?; // ไฟล์ผิดได้ ConfigError บอกตำแหน่ง
let reply = engine.process_str("ร้านเปิดกี่โมง")?;
```

```python
import timmy_rule
tim = timmy_rule.Rules([open("my_rules.json", encoding="utf-8").read()])
tim.process_text("ร้านเปิดกี่โมง")   # {"intent": "SHOP_HOURS", "response": ..., "rule_id": "shop.hours"}
```

core ไม่อ่านไฟล์เอง คุณอ่านไฟล์แล้วส่งข้อความ JSON เข้าไป

## รูปแบบไฟล์เสริม

ทุกช่องไม่บังคับ ยกเว้น `"format": 1`

| ช่อง | ทำอะไร |
| --- | --- |
| `intents` | ประกาศเรื่องใหม่ ชื่อใช้ A-Z, 0-9, `_` ขึ้นต้นด้วยตัวอักษร ไม่เกิน 48 ตัว ห้ามซ้ำชื่อที่มีอยู่ ทุกเรื่องต้องมีคำตอบ `ชื่อ/matched` |
| `rules` | กฎ (รูปแบบเดียวกับ `rules/th.json`) ถ้า `id` ตรงกับกฎที่มีอยู่จะ**แทน**กฎนั้น ถ้าไม่ตรงจะเพิ่ม |
| `responses` | รายการคำตอบ ถ้า key ตรงกับที่มีอยู่จะ**แทน**ทั้งรายการ เช่น `"GREETING/matched"` เปลี่ยนคำทักของ Tim |
| `endings` | คำลงท้ายเพิ่มเติม ที่ตัดออกก่อนจับวลี |
| `courtesy_intents` | เพิ่มเรื่องที่เป็นคำสุภาพ (ต้องมีคำตอบ `ชื่อ/courtesy` ด้วย) |
| `keyword_filters` | ตัวกรองคำสำคัญสำหรับกฎในไฟล์นี้ที่ไม่มีตัวกรองของตัวเอง ไม่มีผลกับกฎของ Tim |
| `context_patterns` | รูปแบบประโยคเล่าต่อหรือปฏิเสธเพิ่มเติม ต้องมีวงเล็บกลุ่มที่ 1 ที่จับได้ทุกครั้ง: ใช้ `(?:ไม่ต้อง\|อย่า)(เปิดร้าน)` ไม่ใช่ `ไม่ต้อง(เปิดร้าน)\|อย่าเปิดร้าน` |
| `value_endings` | `cut`: คำลงท้ายที่ตัดจากค่า `text` ท้ายประโยค, `keep`: คำที่ห้ามตัดกลางคำ เช่น "ชนะ" |

### กฎหนึ่งข้อ

```json
{
  "id": "shop.hours",
  "intent": "SHOP_HOURS",
  "priority": 0,
  "specificity": 1,
  "layer": 2,
  "phrases": ["ร้านเปิดกี่โมง", "เปิดกี่โมง"],
  "keywords": ["เปิดกี่โมง"],
  "keyword_filters": {
    "max_length": 60,
    "block_before": ["ไม่", "เขา", "บอกว่า"],
    "block_after": ["ไม่", "แต่"],
    "allow_after": ["ครับ", "บ้าง", "วันนี้"]
  }
}
```

- **`phrases`** ต้องตรง**ทั้งประโยค** หลังตัดคำลงท้าย ("ร้านเปิดกี่โมงครับ" ตรง "ร้านเปิดกี่โมง") ปลอดภัยที่สุด
- **`keywords`** เจอที่ไหนในประโยคก็นับ จึงต้องมีตัวกรองเสมอ กันประโยคปฏิเสธ ("ไม่…") เล่าต่อ ("เขาถามว่า…") และประโยคยาวเกินไป ถ้าไม่แน่ใจ ใช้แค่ `phrases`
- **`layer`** ใช้ `2` สำหรับกฎของคุณ (`1` สงวนให้กฎที่มาจากต้นแบบ)
- **`id`** ใช้ a-z, 0-9, `.`, `-` ตั้งให้ขึ้นต้นด้วยชื่อของคุณ เช่น `shop.` จะได้ไม่ชนกับของ Tim

### คำตอบ

```json
"responses": {
  "SHOP_HOURS/matched": ["ร้านเปิด 9 โมงครับ", "บอกอีกทีนะครับ ร้านเปิด 9 โมงครับ"],
  "SHOP_HOURS/matched/named": ["คุณ{name}ครับ ร้านเปิด 9 โมงครับ"]
}
```

- **ลำดับคำตอบ:** ครั้งที่ n ที่เรื่องนี้ถูกตอบในบทสนทนา Tim ใช้คำตอบที่ n พอหมดรายการ Tim วนกลับไปคำตอบแรก (ในรายการเดียวกันห้ามมีคำตอบซ้ำ)
- **แบบ `/named`:** ใช้เมื่อ Tim รู้ชื่อผู้ใช้แล้ว และใส่ `{name}` ได้เฉพาะรายการนี้

## เรียกฟังก์ชันของคุณเอง

Tim สั่งงานโปรแกรมของคุณได้ เช่น เช็กออเดอร์ ค้นหาสินค้า **Tim ไม่เรียกอะไรเอง** แค่บอกว่าควรเรียกฟังก์ชันไหนด้วยค่าอะไร โปรแกรมของคุณเป็นคนเรียก แล้วส่งผลกลับให้ Tim เลือกคำตอบ ตัวอย่างอยู่ใน [`shop.json`](../rules/examples/shop.json) และ [`shop_actions.py`](../rules/examples/shop_actions.py)

```bash
.tools/python/cpython-3.14-macos-aarch64-none/bin/python3.14 -B -I bindings/python/chat.py --debug \
    --rules rules/examples/shop.json --actions rules/examples/shop_actions.py
```

```
> เช็กออเดอร์ 1234
Tim: ขอเช็กออเดอร์ 1234 ให้นะครับ
Tim: ออเดอร์ 1234: กำลังจัดส่ง ถึงพรุ่งนี้
> เช็กออเดอร์ครับ
Tim: ขอเลขออเดอร์ด้วยครับ เช่น เช็กออเดอร์ 1234
```

ในไฟล์เสริมมี 3 ส่วน:

```json
"intents": ["CHECK_ORDER"],
"actions": [
  {"intent": "CHECK_ORDER", "name": "check_order",
   "slots": [{"name": "order_no", "type": "number"}], "confirm": false}
],
"rules": [
  {"id": "shop.order-check", "intent": "CHECK_ORDER", "priority": 0, "specificity": 1, "layer": 2,
   "phrases": ["เช็กออเดอร์"], "templates": ["เช็กออเดอร์ {order_no}"]}
],
"responses": {
  "CHECK_ORDER/matched": ["ขอเช็กออเดอร์ {order_no} ให้นะครับ"],
  "CHECK_ORDER/missing": ["ขอเลขออเดอร์ด้วยครับ"],
  "CHECK_ORDER/done":    ["ออเดอร์ {order_no}: {result}"],
  "CHECK_ORDER/failed":  ["ขอโทษครับ เช็กออเดอร์ {order_no} ไม่ได้ ({result})"]
}
```

- **`actions`:** หนึ่งเรื่องมีได้หนึ่งฟังก์ชัน และต้องเป็นเรื่องที่ประกาศใน `intents` ชื่อฟังก์ชันและชื่อค่าใช้ `a-z 0-9 _` และห้ามตั้งชื่อค่าว่า `name` หรือ `result`
- **ชนิดของค่า:**
  - `number`: ตัวเลขไทยหรืออารบิก ส่งออกเป็นเลขอารบิก
  - `text`: 1–3 คำ ยาวไม่เกิน 40 ตัว ส่งออกตามที่ผู้ใช้พิมพ์
- **`templates`:**
  - ใช้ได้เฉพาะกฎชั้น 2 ต้องตรงทั้งประโยค
  - ช่องว่างในแม่แบบจะพิมพ์หรือไม่พิมพ์ก็ได้
  - คำลงท้ายอย่าง "ครับ" ตัดออกได้ รวมที่ติดมากับค่า `text` ท้ายประโยค ("เดินครับ" → "เดิน") คำอย่าง "หน่อย" หรือ "ให้หน่อย" ไม่ตัด ให้เขียนเป็นแม่แบบอีกแบบ
  - ตรงหลายแม่แบบ ใช้แบบที่เจาะจงที่สุด (ตัวอักษรนอกช่องมากที่สุด) ลำดับไม่มีผล
  - กฎที่มีแต่ `templates` ไม่ต้องมี `phrases`
- **`confirm: true`:** ใช้กับสิ่งที่ย้อนกลับไม่ได้ เช่น ยกเลิก ลบ ส่ง โปรแกรมต้องถามผู้ใช้ก่อนเรียก
- **คำตอบ:**
  - เรื่องที่มีฟังก์ชันต้องมี `matched`, `missing`, `done` และ `failed`
  - `{ชื่อค่า}` ใช้ได้ใน `matched`, `done` และ `failed`
  - `{result}` ใช้ได้เฉพาะใน `done` และ `failed`

**Tim ไม่สั่งเรียกฟังก์ชันเมื่อ:**
- ไม่เข้าใจ หรือข้อความตีความได้หลายเรื่อง
- ประโยคไม่ตรงแม่แบบทั้งประโยค เช่น "ไม่ต้องยกเลิกออเดอร์ 1234" หรือ "เขายกเลิกออเดอร์ 1234 ไปแล้ว"
- ค่าขาดหรือผิดชนิด กรณีนี้ Tim ถามกลับแทนการเดา

ในโค้ด:

```python
r = tim.process_text("เช็กออเดอร์ 1234")
a = r["action"]          # {"name": "check_order", "args": {"order_no": "1234"}, "confirm": False}
out = check_order(**a["args"])
tim.action_reply(a["name"], list(a["args"].items()), True, out)   # "ออเดอร์ 1234: ..."
```

```rust
let reply = engine.process_str("เช็กออเดอร์ 1234")?;
if let Some(a) = &reply.action {
    let out = my_functions(&a.name, &a.args);            // ของคุณเอง
    engine.action_reply(a, &timmy_rule::ActionOutcome::Done(out));
}
```

`--actions` โหลดไฟล์ Python แล้วรันในเครื่องคุณ ใช้เฉพาะไฟล์ที่เชื่อถือได้

## ใช้ Tim เป็น Agent ใน Rust

ถ้าเขียน Rust ไม่ต้องเขียน JSON หรือวนเรียกฟังก์ชันเอง ใส่ tool เป็น closure แล้วคุยได้เลย Agent จำบทสนทนา เรียก tool และตอบจากผลให้:

```rust
use timmy_rule::{Agent, Tool};

let mut agent = Agent::builder()
    .tool(Tool::new("check_order")
        .when("เช็กออเดอร์ {order_no:number}")       // ค่าอยู่ใน {…}
        .when("เช็กออเดอร์")                          // ไม่มีค่า → Tim ถามกลับ
        .ask("ขอเลขออเดอร์ด้วยครับ")
        .reply("ออเดอร์ {order_no}: {result}")
        .run(|args| Ok(my_lookup(args.get("order_no").unwrap_or_default()))))
    .tool(Tool::new("cancel_order")
        .when("ยกเลิกออเดอร์ {order_no:number}")
        .confirm("จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ")   // ถามก่อนทำ
        .reply("ยกเลิกออเดอร์ {order_no} แล้วครับ")
        .run(|args| my_cancel(args.get("order_no").unwrap_or_default())))
    .build()?;                                         // tool ผิดได้ ConfigError บอกตำแหน่ง

agent.chat("เช็กออเดอร์ 1234")?;      // "ออเดอร์ 1234: กำลังจัดส่ง"
agent.chat("เช็กออเดอร์")?;           // "ขอเลขออเดอร์ด้วยครับ"
agent.chat("1234")?;                  // เรียก check_order แล้วตอบผล
agent.chat("ยกเลิกออเดอร์ 1234")?;    // "จะยกเลิกออเดอร์ 1234 ใช่ไหมครับ" (ยังไม่เรียก)
agent.chat("ใช่ครับ")?;               // เรียก cancel_order แล้ว "ยกเลิกออเดอร์ 1234 แล้วครับ"
agent.chat("สวัสดีครับ")?;            // คุยเล่นและจำชื่อได้เหมือนเดิม
```

ลองตัวอย่างที่รันได้: `cargo run --example agent`

| เมธอดของ `Tool` | ความหมาย |
| --- | --- |
| `when(ประโยค)` | ประโยคที่เรียก tool ต้องตรงทั้งประโยค ("ครับ"/"ค่ะ" ท้ายประโยคตัดได้) `{ชื่อ:number}` รับเลขไทยหรืออารบิก `{ชื่อ}` หรือ `{ชื่อ:text}` รับ 1–3 คำ ใส่ได้หลายประโยค |
| `run(closure)` | ฟังก์ชันจริง รับ `&Args` (`args.get("ชื่อ")`) คืน `Ok(ผล)` หรือ `Err(เหตุผล)` |
| `reply` / `failed` | คำตอบหลังทำสำเร็จ / ไม่สำเร็จ มี `{result}` และค่าต่าง ๆ |
| `ask` | คำถามเมื่อขาดค่า |
| `confirm(คำถาม)` | ถามก่อนทำ ผู้ใช้ตอบ "ใช่/ยืนยัน/ตกลง…" ในข้อความถัดไปจึงเรียก ตอบ "ไม่/ยกเลิก…" หรือพูดเรื่องอื่นก็ไม่เรียก |

- **ไม่ตั้งคำตอบเอง:** ใช้คำตอบกลางของ Tim (`AGENT/…` ใน `rules/th.json`)
- **ไม่เรียก tool เมื่อ:** ประโยคปฏิเสธ ("ไม่ต้องยกเลิกออเดอร์ 1234"), เล่าเรื่องคนอื่น, ไม่เข้าใจ หรือไม่ตรง `when` ทั้งประโยค
- **ค่าที่ขาด:** tool ที่มีค่าเดียวเป็นตัวเลขรับเลขในข้อความถัดไปได้ ค่าแบบข้อความต้องพิมพ์ใหม่ทั้งประโยค
- **ฟังก์ชันใน `.rules(json)` ต้องมี tool:** ถ้าไฟล์ประกาศ `actions` ที่ไม่มี tool รัน `build()` จะไม่ผ่าน ถ้าจะเรียกเองให้ใช้ `build_core()`
- **หนึ่ง `Agent` = หนึ่งบทสนทนา:** ถ้ามีผู้ใช้หลายคน ให้สร้าง Agent ต่อคน และ `agent.reset()` ล้างบทสนทนา
- **ใส่ไฟล์เสริมได้ด้วย:** `.rules(json)` เช่น วลีหรือคำตอบของ Tim ที่อยากเปลี่ยน
- **มีใน Rust และ Flutter (Dart):** Python ยังไม่มี

## ใช้ Tim เป็น Agent ใน Flutter

ขั้นตอนตั้งแต่ติดตั้งจนมีหน้าแชตที่ใช้ได้อยู่ใน [FLUTTER.md](FLUTTER.md) ส่วนนี้สรุปแค่ตัว Agent

เขียน tool เป็นฟังก์ชัน Dart ได้เลย และเป็น `async` ได้ เช่น เรียก API หรืออ่านฐานข้อมูล ส่วนการตัดสินใจทั้งหมดอยู่ใน core Rust ตัวเดียวกับข้างบน ได้แก่ จะเรียกเมื่อไร ใช้ค่าอะไร ต้องถามก่อนไหม และคำตอบไหนนับเป็นใช่ ฝั่ง Dart แค่เรียกฟังก์ชันตามชื่อที่ core บอก

```yaml
# pubspec.yaml
dependencies:
  timmy_rule:
    git:
      url: https://github.com/Mosuzzzz/Timmy_rule.git
      path: bindings/flutter
```

```dart
import 'package:timmy_rule/timmy_rule.dart';

await RustLib.init();
final agent = TimAgent(tools: [
  TimTool('check_order',
      when: ['เช็กออเดอร์ {order_no:number}', 'เช็กออเดอร์'],
      ask: 'ขอเลขออเดอร์ด้วยครับ',
      reply: 'ออเดอร์ {order_no}: {result}',
      run: (args) async => await api.orderStatus(args['order_no']!)),   // throw = ไม่สำเร็จ
  TimTool('cancel_order',
      when: ['ยกเลิกออเดอร์ {order_no:number}'],
      confirm: 'จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ',
      reply: 'ยกเลิกออเดอร์ {order_no} แล้วครับ',
      run: (args) => api.cancel(args['order_no']!)),
]);

final reply = await agent.chat(text);   // เอาไปแสดงในหน้าแชต
```

- **ฟิลด์ของ `TimTool`:** ใช้แบบเดียวกับ `Tool` ใน Rust ได้แก่ `when`, `ask`, `confirm`, `reply`, `failed` และ `run`
- **เมื่อ `run` throw:** ข้อความ error ไปเป็น `{result}` ในคำตอบแบบไม่สำเร็จ
- **หนึ่ง `TimAgent` = หนึ่งบทสนทนา:** ส่งข้อความซ้อนกันได้ Tim ตอบทีละข้อความตามลำดับ ดังนั้นห้ามเรียก `agent.chat` ของตัวเองใน `run` และ tool ที่อาจค้างควรมี timeout
- **tool หรือไฟล์เสริมผิด:** `TimAgent(...)` จะ throw ข้อความที่บอกตำแหน่ง เช่น `tools[0].name: invalid_action (...)`
- **build:** เครื่องที่ build ต้องมี Rust และ target ของ Android (ดู README หัวข้อ "มือถือ")

## Tim ตัดสินอย่างไร (สรุป)

- **ประโยคตรงหลายเรื่อง:** Tim ตอบว่าไม่เข้าใจ ยกเว้นเรื่องหนึ่งเป็นคำสุภาพ เช่น "สวัสดีครับ ร้านเปิดกี่โมง"
- **ไม่ตรงอะไรเลย:** Tim ตอบว่าไม่เข้าใจ ไม่เดา
- **ผลซ้ำได้เสมอ:** ไฟล์ชุดเดิม ลำดับเดิม ข้อความเดิม ได้ผลเดิมทุกครั้ง

รายละเอียดทั้งหมดอยู่ใน [SPEC.md](SPEC.md) หัวข้อ "รูปแบบไฟล์กฎ" และ "ไฟล์เสริม"

## เมื่อไฟล์ผิด

ไฟล์ที่ผิดจะไม่ถูกใช้เลยทั้งไฟล์ ข้อความผิดพลาดบอกตำแหน่ง เช่น

```
overlay[0].rules[2].intent: invalid_intent (SHOP_HOUR: not a built-in intent or one in intents)
```

`overlay[0]` คือไฟล์เสริมไฟล์แรก ข้อผิดที่พบบ่อย:
- **พิมพ์ชื่อเรื่องผิด:** ชื่อไม่ตรงกับที่ประกาศไว้ใน `intents`
- **ลืมคำตอบ:** ไม่มีคำตอบ `ชื่อ/matched` (`missing_response`)
- **วลีไม่อยู่ในรูปมาตรฐาน:** วลีมีช่องว่างหัวท้าย (`invalid_literal`)
- **คำสำคัญไม่มีตัวกรอง:** `missing_keyword_filters`

## ข้อควรรู้

- **ข้อความของผู้ใช้:** Tim ไม่เก็บและไม่ส่งข้อความไปไหน ไฟล์เสริมก็ไม่ควรมีข้อมูลส่วนตัวของใคร
- **ตัวเลขผลวัด:** ตัวเลขใน `data/labeling.md` วัดจากกฎของ Tim เท่านั้น กฎของคุณควรทดสอบด้วยประโยคของคุณเอง ทั้งประโยคที่ควรเข้าใจและประโยคปฏิเสธหรือเล่าต่อที่ไม่ควรเข้าใจ
