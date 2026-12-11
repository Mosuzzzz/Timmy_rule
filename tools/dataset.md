# M3: สร้างชุดพัฒนาและชุดทดสอบ

ขั้นตอนนี้ทำให้ coding agent (Claude ที่เขียนกฎ) **ไม่เคยเห็นข้อความในชุดทดสอบ** ตาม AGENTS.md §1

## กติกาสำคัญ

- รันทุกคำสั่งใน**หน้าต่าง terminal แยก** ห้ามรันด้วย `!` ใน session ของ coding agent และห้ามวางผลที่มีข้อความลงในแชตนั้น
- สคริปต์พิมพ์แค่จำนวน ข้อความทั้งหมดอยู่ใน `~/Timmy_test/` ยกเว้นชุดพัฒนาที่ไปอยู่ใน `data/dev.jsonl`
- ขั้นคัดข้อความและติดป้ายชุดทดสอบให้ใช้ **AI session ใหม่ที่ไม่ใช่ session ที่เขียนกฎ**
- หลังขั้น `split` ห้ามรัน `split` ซ้ำ เพราะจะได้ชุดใหม่

ตั้งตัวแปรก่อน (รันจากโฟลเดอร์ repo):

```bash
PY=.tools/python/cpython-3.14-macos-aarch64-none/bin/python3.14
W=~/Timmy_test
```

## ขั้นตอน

| ขั้น | ใครทำ | คำสั่ง / งาน | ผลลัพธ์ |
| --- | --- | --- | --- |
| 1. ดาวน์โหลด | Mosu | `$PY -B -I tools/build_dataset.py fetch --work $W` | `$W/raw/` ตรวจ hash ตาม `data/sources.md` |
| 2. ทำความสะอาด | Mosu | `$PY -B -I tools/build_dataset.py pool --work $W` | `$W/pool.jsonl`, `$W/filter/in/chunk-*.jsonl` |
| 3. คัดข้อความ | AI session ใหม่ | ให้อ่าน `tools/prompts/filter.md` แล้วทำทุก chunk | `$W/filter/out/chunk-*.jsonl` |
| 4. ตรวจการคัด | Mosu | `$PY -B -I tools/build_dataset.py check --work $W` | ต้องได้ `missing: 0` |
| 5. แบ่งชุด | Mosu | `$PY -B -I tools/build_dataset.py split --work $W` | `$W/test.unlabeled.jsonl` (400), `data/dev.jsonl` |
| 6. ติดป้ายรอบ 1 | AI session ใหม่ | ให้อ่าน `tools/prompts/label.md` ทำรอบที่ 1 | `$W/labels/round1.jsonl` |
| 7. ติดป้ายรอบ 2 | AI session ใหม่อีกอัน | `tools/prompts/label.md` รอบที่ 2 ห้ามดูรอบ 1 | `$W/labels/round2.jsonl` |
| 8. เทียบ 2 รอบ | Mosu | `$PY -B -I tools/build_dataset.py merge --work $W` | `$W/review/disagreements.jsonl`, `spotcheck.jsonl` |
| 9. ตัดสิน | Mosu | `$PY -B -I tools/build_dataset.py review --work $W` แล้วกดปุ่มทีละข้อ | คำตอบถูกบันทึกลง `$W/review/` |
| 9b. ถ้าสุ่มตรวจเจอผิดเยอะ | Mosu | `$PY -B -I tools/build_dataset.py merge --all --work $W` แล้ว `review` อีกครั้ง | ตรวจป้ายที่ AI ตอบตรงกันครบทุกข้อ `lock` จะยอมรับเมื่อตรวจครบแล้ว |
| 10. ล็อก | Mosu | `$PY -B -I tools/build_dataset.py lock --work $W` | `$W/test.jsonl`, `data/test.sha256` |
| 11. ตัวเลขพื้นฐาน | Mosu | `$PY -B -I tools/evaluate --set $W/test.jsonl --system prototype --prototype .tools/thai-anti-scam-ai` | ตัวเลข 3 ตัวของต้นแบบ |
| 11b. ตรวจการรั่ว | Mosu | `$PY -B -I tools/build_dataset.py leak-check --work $W` (รันซ้ำทุกครั้งที่ชุดพัฒนาหรือกฎเปลี่ยน) | ต้องได้ 0 ทุกบรรทัด |
| 12. ป้ายชุดพัฒนา | coding agent | ติดป้าย `data/dev.jsonl` และเพิ่มประโยคปฏิเสธ/เล่าต่อ (`"source": "authored"`) | `data/dev.jsonl` |

**ขั้น 9: ปุ่มที่ใช้ใน `review`**

| ตอน | ปุ่ม | ผล |
| --- | --- | --- |
| ข้อที่ AI 2 รอบไม่ตรงกัน | `1` / `2` | ใช้คำตอบของรอบนั้น |
| | `x` แล้วตามด้วยตัวอักษร | เลือก intent เอง |
| สุ่มตรวจ | `Enter` | ป้ายถูก |
| | `n` แล้วตามด้วยตัวอักษร | ป้ายผิด แล้วเลือกป้ายที่ถูก |
| ทุกตอน | `q` หรือ Ctrl-D | บันทึกแล้วออก รัน `review` อีกครั้งเพื่อทำต่อ |

ตัวอักษร intent: `g`=GREETING `i`=BOT_IDENTITY `c`=BOT_CAPABILITIES `t`=THANKS `f`=FAREWELL `h`=HELP `u`=UNKNOWN
ใช้เกณฑ์ใน `data/labeling.md` ช่วยตัดสิน

ถ้าสุ่มตรวจชุดล่าสุดมีป้ายผิดแม้แต่ข้อเดียว `lock` จะไม่ยอมล็อก ให้รัน `merge --work $W --more` แล้ว `review` อีกครั้งเพื่อตรวจอีก 30 ข้อ

## ค่าที่ตั้งไว้

| ตัวเลือก | ค่าเริ่มต้น | ความหมาย |
| --- | --- | --- |
| `--seed` | 20261210 | seed ของการสุ่มทุกขั้น |
| `--max-length` | 200 | ตัดข้อความที่ยาวเกิน 200 code point |
| `--test-size` | 400 | ขนาดชุดทดสอบ |
| `--unrelated-ratio` | 0.3 | สัดส่วนข้อความที่ไม่เกี่ยวหลังคัด (ใช้วัดการเข้าใจผิด) |
| `--spot-size` | 30 | จำนวนข้อที่สุ่มตรวจต่อรอบ |

หลังล็อกแล้ว ถ้าต้องแก้ป้ายที่ผิด ให้แก้ใน `$W/test.jsonl` จดเหตุผลไว้ แล้วอัปเดต `data/test.sha256` ด้วย `shasum -a 256 $W/test.jsonl`

## ชุดทดสอบคุยเล่น (M8)

ชุดที่สองสำหรับ Intent คุยเล่น ทำแบบเดียวกับ M3 ทุกขั้น โดยใส่ `--set smalltalk` ทุกคำสั่ง ไฟล์ทั้งหมดอยู่ใน `~/Timmy_test/smalltalk/` และไม่แตะชุด M3 ทำหลังจากชุด M3 ล็อกแล้วเท่านั้น

| ขั้น | ใครทำ | คำสั่ง / งาน | ผลลัพธ์ |
| --- | --- | --- | --- |
| 1. ตั้งกอง | Mosu | `$PY -B -I tools/build_dataset.py pool --set smalltalk --work $W` | กอง M3 ลบข้อความที่อยู่ในชุดทดสอบ M3 หรือชุดพัฒนาแล้ว (รวมข้อความเกือบซ้ำ) → `$W/smalltalk/pool.jsonl`, `filter/in/` |
| 2. คัดข้อความ | AI session ใหม่ | ให้อ่าน `tools/prompts/filter_smalltalk.md` แล้วทำทุก chunk | `$W/smalltalk/filter/out/` |
| 3. ตรวจการคัด | Mosu | `check --set smalltalk` | ต้องได้ `missing: 0` |
| 4. แบ่งชุด | Mosu | `split --set smalltalk` | `$W/smalltalk/test.unlabeled.jsonl` (400), `data/dev.smalltalk.jsonl` (ยังไม่มีป้าย) |
| 5–6. ติดป้าย 2 รอบ | AI session ใหม่ 2 อัน | `tools/prompts/label_smalltalk.md` รอบที่ 1 และ 2 | `$W/smalltalk/labels/round1.jsonl`, `round2.jsonl` |
| 7. เทียบ 2 รอบ | Mosu | `merge --set smalltalk` | `$W/smalltalk/review/` |
| 8. ตัดสิน | Mosu | `review --set smalltalk` | ปุ่มเหมือน M3 และมีปุ่ม 2 ตัวอักษรสำหรับคุยเล่น (ด้านล่าง) |
| 9. ล็อก | Mosu | `lock --set smalltalk` | `$W/smalltalk/test.jsonl`, `data/test_smalltalk.sha256` |
| 10. ป้ายชุดพัฒนา | coding agent | ติดป้าย `data/dev.smalltalk.jsonl` แล้ว `dev-merge --set smalltalk` | ต่อท้าย `data/dev.jsonl` แล้วลบไฟล์ชั่วคราว |
| 11. ตรวจการรั่ว | Mosu | `leak-check --set smalltalk` | ต้องได้ 0 ทุกบรรทัด |
| 12. วัดผล | Mosu | `$PY -B -I tools/evaluate --set $W/smalltalk/test.jsonl --system timmy` | ตัวเลข 3 ตัว (`evaluate` รู้จักชุดนี้จาก `data/test_smalltalk.sha256` และใช้ป้ายครบทุกตัว) |

ปุ่ม Intent คุยเล่นใน `review`: `ha`=HOW_ARE_YOU `ey`=EATEN_YET `ok`=ACKNOWLEDGE `la`=LAUGH `ti`=FEEL_TIRED `sl`=FEEL_SLEEPY `bo`=FEEL_BORED `sa`=FEEL_SAD `hp`=FEEL_HAPPY `pr`=PRAISE `co`=COMPLAINT (ปุ่มตัวเดียวของ M3 ใช้ได้เหมือนเดิม)

ข้อสำคัญ: ขั้น 1 เลือกเฉพาะข้อความที่ยังไม่เคยใช้ แต่กฎคุยเล่นเขียนขึ้นก่อนชุดนี้มีอยู่ จึงวัดได้ตรง ส่วนผลชุดนี้ใช้รายงาน ห้ามใช้ปรับกฎ (AGENTS.md §1)
