# Pirate Cinema 0.9.2

- Исправлено полное завершение приложения: остановка плеера, FFmpeg и встроенного торрент-движка до закрытия окна.
- Большой временный кэш раздач удаляется при полном выходе. История просмотра, настройки и метаданные сессии сохраняются.
- Улучшена обработка 4К: увеличены допустимый размер HLS-сегмента и время ожидания данных, исправлены интервалы ключевых кадров; добавлена проверка NVENC с программным резервным вариантом.
- Ограничено хранение старых HLS-сегментов и неиспользуемых звуковых дорожек.
- Исправлены сохранение настроек, проверка года при подборе метаданных и резервное копирование истории онлайн-просмотра.
- Усилена обработка временных файлов обновления и проверка данных при восстановлении резервных копий.

Windows x64: основной установщик. Linux x86_64: AppImage, glibc 2.39 или новее (например Ubuntu 24.04+). Системные зависимости перечислены в README.

На Windows проверены запуск 4К, перемотка вперёд и назад, полный выход с активным FFmpeg, очистка кэша и сохранение истории. Для Linux выполнена проверка запуска готового AppImage. Доступность и скорость отдельных раздач зависят от пиров и сети. HDR-цветопередача и производительность на всех конфигурациях не гарантируются.

---

- Fixed complete application shutdown and cleanup of temporary torrent/HLS payloads while retaining viewing history and settings.
- Improved 4K segment handling, keyframe timing, bounded cache retention and optional NVENC encoding with software fallback.
- Improved settings persistence, metadata year matching, backup validation and updater temporary-file handling.

Packages: Windows x64 installer and Linux x86_64 AppImage. See README for Linux runtime dependencies.