# Pirate Cinema Desktop 1.0.2

Локальный кандидат · Local release candidate

## Русский

- Linux загружает локальные постеры по мере отображения карточек и выполняет подготовку медиатеки в фоновом потоке.
- Для Linux проверен режим совместимости XWayland. Исправление порядка видеокадров в нативном Wayland отложено.
- Flatpak x86_64 использует GNOME Platform 50. Публикация этого пакета ожидает подтверждённых исправлений GStreamer в runtime. AppImage использует системные мультимедийные библиотеки.
- Windows NSIS предлагает русский и английский языки, выбор ярлыков и папки при чистой установке. При обновлении используется зарегистрированная папка. Изолированное обновление и удаление сохранили тестовый профиль.
- Медиатеку, историю и настройки можно перенести из AppImage через резервную копию и файловый портал.

[Установка Flatpak и импорт профиля](../packaging/flatpak/README.md)

## English

- Linux loads cached posters as cards come into view and prepares the library on a background worker.
- XWayland is the tested Linux compatibility mode. The native Wayland frame-order fix is deferred.
- The x86_64 Flatpak uses GNOME Platform 50. Publication awaits verified GStreamer fixes in that runtime. AppImage uses the host media libraries.
- Windows NSIS offers Russian and English, optional shortcuts, and a destination folder on first install. Updates use the registered folder. Isolated update and uninstall preserved the test profile.
- Transfer your library, viewing history and settings from AppImage using a local backup and the file portal.

[Flatpak installation and profile import](../packaging/flatpak/README.md)
