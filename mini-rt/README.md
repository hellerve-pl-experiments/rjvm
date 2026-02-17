# mini-rt

This directory holds Java sources for a tiny runtime library (`mini-rt.jar`) that can be placed on the classpath before app classes.

Current state:
- Minimal bootstrap class present: `java/lang/Object`
- Build helper script: `build.sh`
- The VM currently runs fixtures mainly via intrinsics (`System.out`, basic `PrintStream`, basic `String` methods), not a complete Java library.

Build command:

```bash
./mini-rt/build.sh
```
