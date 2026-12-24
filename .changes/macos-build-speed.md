---
type: perf
scope: build
packages:
  npm@miyin-launcher-ui: patch
  rust@miyin-core: patch
  rust@miyin-cli: patch
  rust@miyin-launcher: patch
release: false
---

Speed up macOS CI and release builds: use thin LTO with parallel codegen units, build once for arm64 without a separate `--target` directory, and pin macOS runners to the stable `macos-15` image.
