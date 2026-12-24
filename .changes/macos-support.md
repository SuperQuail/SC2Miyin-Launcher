---
type: feat
scope: macos
packages:
  npm@miyin-launcher-ui: patch
  rust@miyin-cli: patch
  rust@miyin-core: patch
  rust@miyin-launcher: patch
---

Add macOS (Apple Silicon) support: platform-aware data roots and game discovery, Tauri .app/.dmg packaging, macOS CI and QuailEgg release builds, and in-app updates that download the -macos-arm64.zip, replace the running .app bundle after quitting and relaunch.
