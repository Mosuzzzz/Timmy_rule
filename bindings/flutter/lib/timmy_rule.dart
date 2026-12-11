/// Tim, the Thai rule-based chat core, for Flutter. Runs on the device only.
library;

export 'src/agent.dart';
export 'src/rust/api/agent.dart' show TimToolSpec, TimStep, TimAgentCore;
export 'src/rust/api/tim.dart';
export 'src/rust/frb_generated.dart' show RustLib;
