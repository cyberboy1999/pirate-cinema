# Pirate Cinema Desktop 1.0.2

## Русский

- Linux загружает локальные постеры по мере отображения карточек и выполняет подготовку медиатеки в фоновом потоке.
- При нативном запуске на Wayland Linux сохраняет возможность использовать графический путь WebKitGTK с DMA-BUF. Исправление сокращает задержку прокрутки на проверенной конфигурации CachyOS.
- Новый формат Flatpak x86_64 использует GNOME Platform 50. Пакеты AppImage и Windows NSIS остаются доступны.
- Медиатеку, историю и настройки можно перенести из AppImage через резервную копию и файловый портал.

[Установка Flatpak и импорт профиля](../packaging/flatpak/README.md)

## English

- Linux loads cached posters as cards come into view and prepares the library on a background worker.
- Native Wayland lets WebKitGTK use its DMA-BUF rendering path. This reduces scrolling delays on the tested CachyOS configuration.
- The x86_64 Flatpak uses GNOME Platform 50. AppImage and Windows NSIS remain available.
- Transfer your library, viewing history and settings from AppImage using a local backup and the file portal.

[Flatpak installation and profile import](../packaging/flatpak/README.md)
