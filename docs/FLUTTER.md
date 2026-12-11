# ใช้ Tim ในแอป Flutter

คู่มือนี้สำหรับคนที่จะใส่ Tim ลงแอป Flutter ของตัวเอง Tim ทำงานในเครื่องทั้งหมด ไม่ต้องใช้เน็ต ไม่มี server และไม่เก็บข้อความของผู้ใช้

> ตอนนี้รองรับแค่ **Android** ยังไม่มี iOS ทดสอบบน emulator แล้ว แต่ยังไม่ได้ลองบนโทรศัพท์จริง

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
| `{ชื่อ}` หรือ `{ชื่อ:text}` | ช่องรับข้อความ 1–3 คำ |
| `run` | ฟังก์ชันจริง รับ `Map<String, String>` ของค่าต่าง ๆ คืน `String` หรือ `Future<String>` ถ้า throw ถือว่าไม่สำเร็จ |
| `ask` | คำถามเมื่อผู้ใช้สั่งโดยไม่ได้บอกค่า (ประโยคใน `when` ที่ไม่มี `{…}`) |
| `confirm` | ให้ถามก่อนทำ เหมาะกับสิ่งที่ย้อนกลับไม่ได้ |
| `reply` / `failed` | คำตอบตอนทำสำเร็จ / ไม่สำเร็จ ใช้ `{result}` และค่าต่าง ๆ ในคำตอบได้ |

ถ้าไม่ใส่ `ask`, `reply` หรือ `failed` Tim ใช้คำตอบกลางของตัวเอง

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

## 5. เพิ่มกฎหรือเปลี่ยนคำตอบด้วยไฟล์ JSON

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

## 6. เมื่อมีข้อผิดพลาด

- **tool หรือไฟล์เสริมผิด:** `TimAgent(...)` จะ throw ข้อความ (`String`) ที่บอกตำแหน่งที่ผิด เช่น `tools[0].name: invalid_action (...)` แนะนำให้สร้าง agent ตั้งแต่ตอนเปิดแอป จะได้เห็นข้อผิดพลาดตั้งแต่แรก
- **build ไม่ผ่านเพราะหา target ของ Rust ไม่เจอ:** ให้รัน `rustup target add` ตามขั้นที่ 1

## 7. ใช้แบบไม่มี tool (API ระดับล่าง)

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

