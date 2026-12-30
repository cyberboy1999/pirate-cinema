# Pirate Cinema Desktop 1.0.2

Стабильные пакеты Windows и Linux AppImage · Flatpak QA (экспериментальный)

## Русский

- Linux загружает локальные постеры по мере отображения карточек и выполняет подготовку медиатеки в фоновом потоке.
- Для Linux проверен режим совместимости XWayland. Исправление порядка видеокадров в нативном Wayland отложено.
- Встроенный FX-Torrent использует общий бюджет медиабуферов до 1536 МиБ; при перемотке может потребоваться дополнительная буферизация. Это ограничение буферов, а не всего процесса.
- Windows включает FFmpeg 9.1, собранный из проверенных исходников, с аппаратным NVIDIA NVENC и программным резервом libx264. На реальном ПК обновление сохранило медиатеку и историю; видео и звук воспроизводились синхронно.
- AppImage использует системные мультимедийные библиотеки. Используйте GStreamer 1.28.10 или поддерживаемый пакет дистрибутива с подтверждёнными исправлениями.
- **Flatpak x86_64: экспериментальная QA-сборка, не стабильный пакет.** GNOME Platform 50 пока не имеет подтверждённых исправлений CVE-2026-125674 и CVE-2026-145196. Обе устранены в GStreamer 1.28.10. До обновления runtime используйте Flatpak только для изолированных тестов на доверенных собственных файлах. [MPEG-TS](https://gstreamer.freedesktop.org/security/sa-2026-0102.html) · [H.264](https://gstreamer.freedesktop.org/security/sa-2026-0110.html).
- Windows NSIS предлагает русский и английский языки, выбор ярлыков и папки при чистой установке. При обновлении используется зарегистрированная папка. Изолированное обновление и удаление сохранили тестовый профиль.
- Медиатеку, историю и настройки можно перенести из AppImage через резервную копию и файловый портал.

[Установка Flatpak и импорт профиля](../packaging/flatpak/README.md)

## English

- Linux loads cached posters as cards come into view and prepares the library on a background worker.
- XWayland is the tested Linux compatibility mode. The native Wayland frame-order fix is deferred.
- Embedded FX-Torrent uses a shared media-buffer budget of up to 1536 MiB; seeking may require additional buffering. This is a buffer budget, not a whole-process memory limit.
- Windows bundles source-built FFmpeg 9.1 with NVIDIA NVENC and libx264 software fallback. The real-PC upgrade preserved the library and viewing history, and video/audio playback remained synchronized.
- AppImage uses host media libraries. Use GStreamer 1.28.10 or a supported distribution package with verified fixes.
- **Flatpak x86_64: experimental QA artifact, not a stable package.** GNOME Platform 50 has not been verified to contain fixes for CVE-2026-125674 and CVE-2026-145196. Both are fixed upstream in GStreamer 1.28.10. Until the runtime is updated, only test with trusted, owned media in an isolated profile. [MPEG-TS](https://gstreamer.freedesktop.org/security/sa-2026-0102.html) · [H.264](https://gstreamer.freedesktop.org/security/sa-2026-0110.html).
- Windows NSIS offers Russian and English, optional shortcuts, and a destination folder on first install. Updates use the registered folder. Isolated update and uninstall preserved the test profile.
- Transfer your library, viewing history and settings from AppImage using a local backup and the file portal.

[Flatpak installation and profile import](../packaging/flatpak/README.md)
