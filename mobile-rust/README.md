# Archived Rust Android prototype

This directory preserves a historical Rust/Dioxus Android experiment under the app ID `com.piratecinema.rust`. It is separate from the desktop application. The maintained [Pirate Cinema Android](https://github.com/cyberboy1999/pirate-cinema-android) edition lives in its own repository.

The prototype used embedded `librqbit` 8.1.1 and a local RuTor index. It handed torrent playback to the separately installed mpv-android (`is.xyz.mpv`) and recorded per-file playback positions in app-private SQLite. Its loopback HTTP endpoint supported open byte ranges. These notes describe that prototype only.

## Historical local build

The prototype was built with Dioxus CLI 0.7.10, JDK 21, Android SDK 36, NDK r27c and the generated Gradle 9.1.0 wrapper. From this directory, set `JAVA_HOME`, `ANDROID_HOME`, `ANDROID_SDK_ROOT`, `NDK_HOME` and `ANDROID_NDK_HOME` to those installations. The Windows build used paths without spaces.

```powershell
rustup target add x86_64-linux-android aarch64-linux-android
dx build --android --target x86_64-linux-android --no-default-features --features mobile --locked --rustc-args=-Clink-arg=-Wl,-z,max-page-size=16384
```

Repeat with `--target aarch64-linux-android` for ARM64. Use both native libraries from the same revision for a combined APK and check that ELF LOAD alignment is at least `0x4000` for devices using 16 KiB pages. The validated wrapper produced `outputs/apk/debug/app-debug.apk` with a debug signature, including when the Rust libraries were optimized with `--release`.
