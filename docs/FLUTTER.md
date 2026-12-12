# ใช้ Tim ในแอป Flutter

คู่มือนี้สำหรับคนที่จะใส่ Tim ลงแอป Flutter ของตัวเอง Tim ทำงานในเครื่องทั้งหมด ไม่ต้องใช้เน็ต ไม่มี server และไม่เก็บข้อความของผู้ใช้

> ตอนนี้รองรับแค่ **Android** ยังไม่มี iOS ทดสอบบน emulator แล้ว แต่ยังไม่ได้ลองบนโทรศัพท์จริง

**ทำตามลำดับ:** [1. เตรียมเครื่อง](#1-เตรียมเครื่อง-ทำครั้งเดียว) → [2. เพิ่ม package](#2-เพิ่ม-package) → [3. หน้าแชต](#3-หน้าแชตที่ใช้ได้เลย) → [4. เขียน tool](#4-เขียน-tool)

**เปิดดูเมื่อต้องใช้:** [5. ตัวอย่างเพิ่มกิจกรรม](#5-ตัวอย่างเต็ม-เพิ่มกิจกรรม) · [6. ไฟล์ JSON](#6-เพิ่มกฎหรือเปลี่ยนคำตอบด้วยไฟล์-json) · [7. ทดสอบ](#7-ทดสอบ) · [8. แก้ปัญหา](#8-แก้ปัญหา) · [9. API ระดับล่าง](#9-ใช้แบบไม่มี-tool-api-ระดับล่าง)

## 1. เตรียมเครื่อง (ทำครั้งเดียว)

- Flutter, Android SDK และ NDK (ชุดเดียวกับที่ใช้ build แอป Android ทั่วไป)
- Rust จาก <https://rustup.rs> และ target ของ Android:

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi
```

ส่วนที่เป็น Rust จะคอมไพล์ให้เองตอน `flutter run` หรือ `flutter build` ไม่ต้องสั่งแยก

## 2. เพิ่ม package

```bash
flutter pub add timmy_rule --git-url=https://github.com/Mosuzzzz/Timmy_rule.git --git-path=bindings/flutter
```

ถ้าอยากตรึงเวอร์ชัน เพิ่ม `--git-ref=<commit>` ต่อท้าย หรือจะเขียนใน `pubspec.yaml` เองก็ได้:

```yaml
dependencies:
  timmy_rule:
    git:
      url: https://github.com/Mosuzzzz/Timmy_rule.git
      path: bindings/flutter
```

จากนั้นเพิ่มบรรทัด `ndk` ใน `android/app/build.gradle.kts` เพื่อ build เฉพาะ ABI ที่ Tim มี:

```kotlin
android {
    defaultConfig {
        // ของเดิม ...
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a") }
    }
}
```

### อัปเดตเป็นตัวล่าสุด

```bash
flutter pub upgrade timmy_rule
```

### ใช้โค้ด Timmy_rule ในเครื่อง (ยังไม่ต้อง commit หรือ push)

ใช้ตอนกำลังแก้ Timmy_rule เองและอยากลองกับแอปก่อน เพิ่มที่ระดับนอกสุดของ `pubspec.yaml` ไม่ใช่ใต้ `dependencies:` และไม่ต้องลบของเดิม

```yaml
dependency_overrides:
  timmy_rule:
    path: /path/to/Timmy_rule/bindings/flutter
```

ช่องว่างหน้าบรรทัดคือ 0, 2 และ 4 ตัว ใช้ space ไม่ใช่ tab จากนั้นรัน:

```bash
flutter pub get
grep -A6 "timmy_rule:" pubspec.lock    # ต้องเห็น source: path
flutter run
```

- **แก้โค้ด Rust หรือ `rules/th.json`:** ปิดแอปแล้ว `flutter run` ใหม่ hot reload ใช้ได้กับโค้ด Dart เท่านั้น
- **ใช้เสร็จแล้ว:** ลบ `dependency_overrides` ออกก่อน commit แอป เพราะ path นี้มีแค่ในเครื่องคุณ

## 3. หน้าแชตที่ใช้ได้เลย

```dart
import 'package:flutter/material.dart';
import 'package:timmy_rule/timmy_rule.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await RustLib.init();                       // โหลด Tim ครั้งเดียวตอนเปิดแอป
  runApp(const MaterialApp(home: ChatPage()));
}

class ChatPage extends StatefulWidget {
  const ChatPage({super.key});
  @override
  State<ChatPage> createState() => _ChatPageState();
}

class _ChatPageState extends State<ChatPage> {
  final input = TextEditingController();
  final lines = <String>[];
  bool busy = false;

  // หนึ่ง TimAgent = หนึ่งบทสนทนา
  final agent = TimAgent(tools: [
    TimTool('check_order',
        when: ['เช็กออเดอร์ {order_no:number}', 'เช็กออเดอร์'],
        ask: 'ขอเลขออเดอร์ด้วยครับ',
        reply: 'ออเดอร์ {order_no}: {result}',
        run: (args) async => 'กำลังจัดส่ง'),    // ใส่โค้ดจริงของคุณตรงนี้
  ]);

  Future<void> send() async {
    final text = input.text.trim();
    if (text.isEmpty || busy) return;           // รอข้อความก่อนหน้าให้เสร็จก่อน
    input.clear();
    setState(() { busy = true; lines.add('คุณ: $text'); });
    final reply = await agent.chat(text);
    setState(() { busy = false; lines.add('Tim: $reply'); });
  }

  @override
  Widget build(BuildContext context) => Scaffold(
        body: SafeArea(
          child: Column(children: [
            Expanded(child: ListView(children: [for (final l in lines) Text(l)])),
            TextField(controller: input, onSubmitted: (_) => send()),
          ]),
        ),
      );
}
```

```bash
flutter run
```

การรันครั้งแรกช้าหน่อยเพราะต้องคอมไพล์ Rust ครั้งต่อไปจะเร็วขึ้น

ถ้าแค่อยากให้ Tim คุยเล่นโดยไม่เรียกฟังก์ชันอะไร ใช้ `TimAgent(tools: [])` ได้เลย Tim ยังทักทาย คุยเล่น และจำชื่อผู้ใช้ได้ตามปกติ

## 4. เขียน tool

tool คือฟังก์ชันในแอปของคุณที่ Tim เรียกได้เมื่อผู้ใช้สั่ง

```dart
TimTool('cancel_order',
    when: ['ยกเลิกออเดอร์ {order_no:number}', 'ยกเลิกออเดอร์'],
    ask: 'จะยกเลิกออเดอร์เลขอะไรครับ',
    confirm: 'จะยกเลิกออเดอร์ {order_no} ใช่ไหมครับ',
    reply: 'ยกเลิกออเดอร์ {order_no} แล้วครับ',
    failed: 'ยกเลิกไม่ได้ครับ ({result})',
    run: (args) async {
      final ok = await api.cancel(args['order_no']!);
      if (!ok) throw 'ออเดอร์นี้จัดส่งไปแล้ว';     // throw = ทำไม่สำเร็จ
      return 'ok';
    }),
```

| ฟิลด์ | ความหมาย |
| --- | --- |
| `name` | ชื่อ tool: a–z, 0–9 และ `_` ขึ้นต้นด้วยตัวอักษร ยาวไม่เกิน 40 ตัว |
| `when` | ประโยคที่ทำให้เรียก tool ต้องตรงทั้งประโยค ส่วนคำลงท้ายอย่าง "ครับ/ค่ะ" ใส่หรือไม่ใส่ก็ได้ ใส่ได้หลายประโยค |
| `{ชื่อ:number}` | ช่องรับตัวเลข ทั้งเลขไทยและเลขอารบิก ("๑๒๓๔" ได้ค่าเป็น "1234") |
| `{ชื่อ}` หรือ `{ชื่อ:text}` | ช่องรับข้อความ 1–3 คำ ตัด "ครับ/ค่ะ" ท้ายประโยคให้ ("เดินครับ" → "เดิน") แต่ไม่ตัด "หน่อย" |
| `run` | ฟังก์ชันจริง รับ `Map<String, String>` ของค่าต่าง ๆ คืน `String` หรือ `Future<String>` ถ้า throw ถือว่าไม่สำเร็จ |
| `ask` | คำถามเมื่อผู้ใช้สั่งโดยไม่ได้บอกค่า (ประโยคใน `when` ที่ไม่มี `{…}`) |
| `confirm` | ให้ถามก่อนทำ เหมาะกับสิ่งที่ย้อนกลับไม่ได้ |
| `reply` / `failed` | คำตอบตอนทำสำเร็จ / ไม่สำเร็จ ใช้ `{result}` และค่าต่าง ๆ ในคำตอบได้ |

ถ้าไม่ใส่ `ask`, `reply` หรือ `failed` Tim ใช้คำตอบกลางของตัวเอง

ถ้าประโยคตรงกับ `when` หลายแบบ Tim ใช้แบบที่เจาะจงที่สุด ลำดับไม่มีผล เช่น ใส่ทั้ง `เพิ่ม {title}` และ `เพิ่มกิจกรรม {title} ให้หน่อย` ได้

ข้อความที่ส่งซ้อนกันจะถูกตอบทีละข้อความตามลำดับ ดังนั้นห้ามเรียก `agent.chat` ของตัวเองใน `run` และถ้า `run` อาจค้าง (เช่น เรียก API) ให้ใส่ `.timeout(...)` ไม่งั้นข้อความถัดไปจะรอไปด้วย

**Tim เรียก tool เมื่อไร**

| ผู้ใช้พิมพ์ | ผล |
| --- | --- |
| "ยกเลิกออเดอร์ 1234" | ถาม "จะยกเลิกออเดอร์ 1234 ใช่ไหมครับ" ยังไม่เรียก |
| ต่อด้วย "ใช่ครับ" / "ยืนยัน" / "ตกลง" | เรียก `run` แล้วตอบด้วย `reply` |
| ต่อด้วย "ไม่เอา" / "ยกเลิก" | ไม่เรียก ตอบว่า "ได้ครับ ไม่ทำให้นะครับ" |
| ต่อด้วยเรื่องอื่น | ไม่เรียก ยกเลิกคำถาม แล้วตอบเรื่องนั้นตามปกติ |
| "ยกเลิกออเดอร์" | ถามตาม `ask` ถ้า tool มีช่องเดียวและเป็นตัวเลข ผู้ใช้ตอบแค่ "1234" มาในข้อความถัดไปได้ |
| "ไม่ต้องยกเลิกออเดอร์ 1234" | ไม่เรียก (ประโยคปฏิเสธ) |
| "เพื่อนบอกว่ายกเลิกออเดอร์ 1234" | ไม่เรียก (ไม่ตรง `when` ทั้งประโยค) |

### เพิ่มคำสั่งใหม่ของคุณ

1. เขียนฟังก์ชันในแอปให้ใช้ได้ก่อน เช่น `saveActivity(title)`
2. คิดว่าผู้ใช้จะพิมพ์อะไรบ้าง แล้วใส่ทุกแบบใน `when`
3. แทนส่วนที่เปลี่ยนได้ด้วย `{ชื่อ}` หรือ `{ชื่อ:number}` ชื่อตั้งเองได้ แต่ต้องใช้ชื่อเดียวกันใน `args['ชื่อ']` และ `{ชื่อ}` ในคำตอบ
4. ตรวจค่าใน `run` ก่อนใช้ Tim รู้แค่ว่าคำไหนอยู่ตรงช่อง ไม่รู้ความหมาย
5. ถ้าย้อนกลับไม่ได้ ใส่ `confirm`
6. ใส่ tool ใน `TimAgent(tools: [...])` แล้วเขียนเทสต์ตามหัวข้อ 7

## 5. ตัวอย่างเต็ม: เพิ่มกิจกรรม

ผู้ใช้พิมพ์ "ช่วยเพิ่มโยคะให้หน่อยครับ" แล้วแอปบันทึกกิจกรรม "โยคะ"

```
"ช่วยเพิ่มโยคะให้หน่อยครับ"
  → Tim เทียบกับ when           title = "โยคะ"
  → run: cleanTitle ตรวจค่า     ใช้ได้
  → save("โยคะ")               ฟังก์ชันของคุณ
  → Tim ตอบ                    บันทึก "โยคะ" แล้วครับ
```

`lib/add_activity.dart`:

```dart
import 'package:timmy_rule/timmy_rule.dart';

const _prefixes = ['', 'ช่วย', 'ขอ'];
const _verbs = ['เพิ่มกิจกรรม', 'สร้างกิจกรรม', 'เพิ่ม'];
const _suffixes = ['', ' หน่อย', ' ให้หน่อย', ' ด้วย'];

/// ผสมเป็นประโยค เช่น "ช่วยเพิ่ม {title} ให้หน่อย"
List<String> addPatterns() => [
  for (final p in _prefixes)
    for (final v in _verbs)
      for (final s in _suffixes) '$p$v {title}$s',
];

const _notATitle = {'กิจกรรม', 'ให้', 'เติม', 'อันนี้'};
final _question = RegExp(r'^อะไร|(?<!ผ้า)(ไหม|มั้ย)$');

/// ชื่อกิจกรรมที่ใช้ได้ หรือ null ถ้าไม่ใช่ชื่อกิจกรรม
String? cleanTitle(String raw) {
  final t = raw.trim();
  if (t.isEmpty || _notATitle.contains(t) || _question.hasMatch(t)) return null;
  return t;
}

/// tool ที่เรียก [save] ด้วยชื่อกิจกรรม
TimTool addActivityTool(Future<void> Function(String title) save) => TimTool(
  'add_activity',
  when: [...addPatterns(), 'เพิ่ม'], // "เพิ่ม" เฉย ๆ → ถามตาม ask
  ask: 'เพิ่มกิจกรรมอะไรครับ ลองพิมพ์ เช่น "เพิ่ม เดินเล่น"',
  reply: 'บันทึก "{result}" แล้วครับ',
  failed: '{result}',
  run: (args) async {
    final title = cleanTitle(args['title']!);
    if (title == null) {
      throw 'ไม่แน่ใจว่าเป็นกิจกรรมอะไรครับ ลองพิมพ์ เช่น "เพิ่ม เดินเล่น"';
    }
    try {
      await save(title).timeout(const Duration(seconds: 10));
    } catch (_) {
      throw 'บันทึกไม่สำเร็จครับ ลองใหม่อีกครั้งนะครับ';
    }
    return title;
  },
);
```

ใช้ในหน้าแชตของหัวข้อ 3:

```dart
late final agent = TimAgent(tools: [
  addActivityTool((title) async {
    await db.insertActivity(title);      // บันทึกจริงของคุณ
  }),
]);
```

| พิมพ์ | ผล |
| --- | --- |
| เพิ่มกิจกรรมเดินครับ | บันทึก "เดิน" |
| ช่วยเพิ่มโยคะให้หน่อย | บันทึก "โยคะ" |
| เพิ่มกิจกรรมวิ่งตอนเช้าหน่อยค่ะ | บันทึก "วิ่งตอนเช้า" |
| เพิ่ม | ไม่บันทึก ถามตาม `ask` |
| เพิ่มกิจกรรมให้หน่อย, เพิ่มอะไรดี, เพิ่มเดินไหม | ไม่บันทึก `cleanTitle` กรองออก |
| ไม่ต้องเพิ่มเดินเล่น | ไม่เรียก tool |

- **หลัง Tim ถามชื่อกิจกรรม:** ผู้ใช้ต้องพิมพ์ใหม่ทั้งประโยค เช่น "เพิ่ม โยคะ" การตอบแค่ค่าใช้ได้เฉพาะ tool ที่มีช่องเดียวและเป็นตัวเลข
- **ระวังคำสั่งสั้น ๆ:** `จด {title}` จะตรงกับ "จดหมายมาแล้ว" ด้วย ถ้าจะใช้คำแบบ จด, ใส่, สร้าง ให้กรองใน `cleanTitle` เพิ่ม
- **ชื่อยาว:** ช่องข้อความรับไม่เกิน 3 คำที่คั่นด้วยช่องว่าง และยาวไม่เกิน 40 ตัว

## 6. เพิ่มกฎหรือเปลี่ยนคำตอบด้วยไฟล์ JSON

ไฟล์เสริมใช้เพิ่มเรื่องใหม่ เพิ่มวลี หรือเปลี่ยนคำตอบของ Tim ได้ (รูปแบบไฟล์อยู่ใน [CUSTOM_RULES.md](CUSTOM_RULES.md)) วางไฟล์ไว้ใน assets แล้วส่งเป็นข้อความ:

```yaml
# pubspec.yaml
flutter:
  assets:
    - assets/shop.json
```

```dart
import 'package:flutter/services.dart' show rootBundle;

final shop = await rootBundle.loadString('assets/shop.json');
final agent = TimAgent(tools: [...], rules: [shop]);
```

## 7. ทดสอบ

**โค้ด Dart ล้วน** อย่าง `cleanTitle` ทดสอบบนคอมได้เลย (`test/clean_title_test.dart`):

```dart
import 'package:flutter_test/flutter_test.dart';
import 'package:your_app/add_activity.dart';

void main() {
  test('cleanTitle', () {
    expect(cleanTitle('โยคะ'), 'โยคะ');
    expect(cleanTitle('อะไรดี'), null);
    expect(cleanTitle('กิจกรรม'), null);
  });
}
```

```bash
flutter test
```

**`TimAgent`** ต้องทดสอบบน emulator หรือโทรศัพท์ เพราะ library ของ Tim build ไว้สำหรับ Android เพิ่ม package ก่อน:

```bash
flutter pub add 'dev:integration_test:{"sdk":"flutter"}'
```

`integration_test/activity_test.dart` (เปลี่ยน `your_app` เป็นชื่อแอปของคุณ):

```dart
import 'package:flutter_test/flutter_test.dart';
import 'package:integration_test/integration_test.dart';
import 'package:timmy_rule/timmy_rule.dart';
import 'package:your_app/add_activity.dart';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  setUpAll(() async => RustLib.init());

  // ประโยค → ชื่อที่ควรบันทึก (null = ต้องไม่บันทึก)
  const cases = <String, String?>{
    'เพิ่มกิจกรรมเดินครับ': 'เดิน',
    'ช่วยเพิ่มโยคะให้หน่อย': 'โยคะ',
    'ช่วยเพิ่มโยคะให้หน่อยครับ': 'โยคะ',
    'เพิ่มกิจกรรมวิ่งตอนเช้าหน่อยค่ะ': 'วิ่งตอนเช้า',
    'เพิ่มว่ายน้ำด้วยนะครับ': 'ว่ายน้ำ',
    'เพิ่ม': null,
    'เพิ่มกิจกรรม': null,
    'เพิ่มกิจกรรมให้หน่อย': null,
    'เพิ่มอะไรดี': null,
    'เพิ่มเดินไหม': null,
    'ไม่ต้องเพิ่มเดินเล่น': null,
    'สวัสดีครับ': null,
  };
  for (final MapEntry(key: text, value: want) in cases.entries) {
    test(text, () async {
      final saved = <String>[];
      final agent = TimAgent(
        tools: [addActivityTool((title) async => saved.add(title))],
      );
      final reply = await agent.chat(text);
      expect(reply, isNotEmpty);
      if (text == 'เพิ่ม') expect(reply, startsWith('เพิ่มกิจกรรมอะไรครับ'));
      expect(saved, [?want]);
    });
  }
}
```

```bash
flutter devices                                   # ดูชื่อเครื่อง
flutter test integration_test -d <ชื่อเครื่อง>
```

ควรมีทั้งประโยคที่ต้องเรียก และประโยคที่**ต้องไม่**เรียก (ปฏิเสธ, คำถาม, ไม่บอกค่า)

## 8. แก้ปัญหา

| อาการ | สาเหตุและวิธีแก้ |
| --- | --- |
| `Invalid version constraint: Could not parse version "/..."` | `path:` อยู่ระดับเดียวกับ `timmy_rule:` เลื่อนเข้าไปอีก 2 ช่อง (ดูหัวข้อ 2) |
| build ไม่ผ่านเพราะไม่มี Rust หรือ target | ติดตั้ง rustup แล้วรัน `rustup target add` ตามหัวข้อ 1 |
| error ว่า `flutter_rust_bridge` ยังไม่ได้ init | เรียก `await RustLib.init()` ใน `main()` ก่อนสร้าง `TimAgent` |
| แก้ Timmy_rule แล้วแอปยังทำงานแบบเดิม | ปิดแอปแล้วรันใหม่ ถ้ายังไม่หาย `flutter clean` แล้ว `flutter run` และเช็กว่า `pubspec.lock` เป็น `source: path` |
| `TimAgent(...)` throw ข้อความอย่าง `tools[0].name: invalid_action (...)` | tool หรือไฟล์เสริมผิดที่ตำแหน่งนั้น ควรสร้าง agent ตั้งแต่เปิดแอป จะได้เห็นตั้งแต่แรก |
| error ว่าไม่มี tool รันฟังก์ชัน (`no tool runs it`) | ไฟล์เสริมประกาศ `actions` ที่ไม่มี `TimTool` ชื่อเดียวกัน ให้เขียนเป็น `TimTool` อย่างเดียว แล้วลบออกจากไฟล์ |
| Tim ไม่เรียก tool | ประโยคไม่ตรง `when` ทั้งประโยค เพิ่มแบบที่ผู้ใช้พิมพ์ |
| ได้ค่าที่มีคำเกินมา เช่น "เดินให้หน่อย" | เพิ่มแบบที่มีคำนั้นใน `when` เช่น `เพิ่ม {title} ให้หน่อย` |
| แชตค้าง ไม่ตอบข้อความถัดไป | `run` ยังไม่จบ ใส่ `.timeout(...)` และอย่ารอ `agent.chat` ของตัวเองใน `run` |
| tool บันทึกแล้วแต่หน้าจอไม่เปลี่ยน | เรียก `setState` (หรือตัวจัดการ state ที่ใช้) ใน `save` |

อยากรู้ว่า Tim ส่งค่าอะไรมา ให้ใส่ `debugPrint('$args');` บรรทัดแรกของ `run`

## 9. ใช้แบบไม่มี tool (API ระดับล่าง)

ถ้าอยากจัดการบทสนทนาเอง:

```dart
var state = newSession(sessionId: 'chat-1');
final t = transition(
    codePoints: text.runes.toList(), state: state, sessionId: 'chat-1', turnId: 't1');
if (t.base == state.version) state = t.nextState;
print(t.response);                    // คำตอบของ Tim (มี t.intent, t.ruleId ด้วย)

processText(codePoints: text.runes.toList());   // ตอบข้อความเดียว ไม่จำบทสนทนา
```

## ข้อจำกัด

- **Android อย่างเดียว:** ยังไม่มี iOS
- **ภาษาไทยอย่างเดียว:** คำตอบของ Tim ใช้ "ผม" และลงท้าย "ครับ"
- **เป็นกฎ ไม่ใช่ LLM:** Tim เรียก tool เฉพาะเมื่อประโยคตรงกับ `when` ถ้าไม่แน่ใจจะตอบว่าไม่เข้าใจ ไม่เดา จึงควรใส่ประโยคใน `when` หลายแบบ
- **ขนาดแอป:** APK release ของแอปแชตง่าย ๆ (arm64 + armv7 รวม Flutter แล้ว) มีขนาดราว 35 MB

