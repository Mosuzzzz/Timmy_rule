// Tim as an agent in Dart. The Rust core decides everything: whether to call
// a tool, with which values, what to ask first and when a yes counts. This
// class only runs the function the core names and passes its result back.

import 'dart:async';

import 'rust/api/agent.dart';

/// What a tool runs: the values by slot name in, the result text out.
/// Throw to fail; the error's text becomes `{result}` of the failed reply.
typedef TimToolRun = FutureOr<String> Function(Map<String, String> args);

/// One function Tim may call.
class TimTool {
  const TimTool(
    this.name, {
    required this.when,
    required this.run,
    this.ask,
    this.confirm,
    this.reply,
    this.failed,
  });

  /// `[a-z][a-z0-9_]*`, at most 40 long.
  final String name;

  /// Sentences that call the tool, matched whole ("ครับ"/"ค่ะ" at the end
  /// may be left off). `{name:number}` and `{name}` mark values; a sentence
  /// without values makes Tim ask for them ([ask]).
  final List<String> when;

  final TimToolRun run;

  /// Said when a value is missing.
  final String? ask;

  /// Asked first, with the values filled; the tool runs only after a yes.
  final String? confirm;

  /// After the tool worked: `{result}` and the values filled.
  final String? reply;

  /// After the tool failed: `{result}` is the error text.
  final String? failed;
}

/// Tim with tools, for one conversation. Messages are answered one at a time
/// in the order they were sent, also when [chat] is called again before the
/// last one is done. So a tool must not await [chat] of its own agent, and a
/// tool that may hang should have a timeout: later messages wait for it.
class TimAgent {
  TimAgent._(this._core, this._runs);

  /// Throws a `String` naming what is wrong if a tool or rules file is
  /// refused, e.g. `tools[0].name: invalid_action (...)`.
  factory TimAgent({
    required List<TimTool> tools,
    List<String> rules = const [],
  }) {
    final core = TimAgentCore.create(
      tools: [
        for (final t in tools)
          TimToolSpec(
            name: t.name,
            when: t.when,
            ask: t.ask,
            confirm: t.confirm,
            reply: t.reply,
            failed: t.failed,
          ),
      ],
      overlays: rules,
    );
    return TimAgent._(core, {for (final t in tools) t.name: t.run});
  }

  final TimAgentCore _core;
  final Map<String, TimToolRun> _runs;

  /// Done when every message so far has its reply.
  Future<void> _last = Future<void>.value();

  /// Tim's reply to [text], after running a tool if the user asked for one.
  Future<String> chat(String text) {
    final reply = _last.then((_) => _answer(text));
    // An error is for this caller only; the next message still runs.
    _last = reply.then<void>((_) {}, onError: (_) {});
    return reply;
  }

  Future<String> _answer(String text) async {
    final step = _core.chat(codePoints: text.runes.toList());
    final action = step.call;
    if (action == null) return step.say ?? '';
    final run = _runs[action.name];
    var ok = false;
    var result = '';
    if (run != null) {
      try {
        result = await run({for (final a in action.args) a.name: a.value});
        ok = true;
      } catch (e) {
        result = e is String ? e : e.toString();
      }
    }
    return _core.finish(action: action, ok: ok, result: result);
  }

  /// Forget the conversation: the name, reply order and anything waiting.
  void reset() => _core.reset();
}
