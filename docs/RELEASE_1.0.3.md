# Pirate Cinema Desktop 1.0.3

## Русский

- Ускорен повторный поиск: кэш результатов и однопроходный поиск по вариантам названий. Независимые запросы выполняются параллельно с ограничениями времени.
- Улучшено восстановление после потери сетевого маршрута: повторное обнаружение пиров и трекеров, обработка временных сетевых ошибок без изменения настроек VPN. На Windows пользователь проверил поиск, добавление и воспроизведение при включённом TUN; доступность отдельных раздач зависит от источника и пиров.
- Сохранены локальный профиль, история, RAM-бюджет медиабуферов и текущий плеер.
- Windows x64: NSIS; Linux x86_64: AppImage. На Linux проверенный режим совместимости — XWayland. Нативный Wayland остаётся отложенным.
- Flatpak x86_64 включён в стабильный релиз и Download Center. Схема GNOME 51 включает GStreamer 1.28.10 из закреплённых исходников, проверку версий плагинов, динамической загрузки, декодирования MPEG-TS и HTTP HLS. Исправления CVE-2026-125674 и CVE-2026-145196 применяются к медиаконвейеру приложения, а не ко всему runtime. На CachyOS предыдущая сборка прошла проверку установленного медиаконвейера; полноценное воспроизведение в графическом интерфейсе Flatpak вручную ещё не проверено.

## English

- Faster repeated searches: cached results and one-pass lookup across title aliases. Independent requests run concurrently with bounded timeouts.
- Improved recovery after route loss: peer and tracker rediscovery and transient-network error handling, without modifying VPN settings. The owner tested search, adding a torrent and playback in Windows TUN mode; individual torrents depend on sources and peers.
- Local profiles, viewing history, the media-buffer RAM budget and the existing player are preserved.
- Windows x64: NSIS; Linux x86_64: AppImage. XWayland is the tested compatibility mode. Native Wayland remains deferred.
- Flatpak x86_64 is included in the stable release and Download Center. GNOME 51 packaging bundles source-pinned GStreamer 1.28.10 and checks plugin versions, dynamic linkage, MPEG-TS decoding and HTTP HLS. The app media pipeline incorporates fixes for CVE-2026-125674 and CVE-2026-145196; this does not patch the entire runtime. The previous installed CachyOS build passed media-pipeline checks; full Flatpak GUI playback has not yet been manually verified.

[Flatpak installation and test limitations](../packaging/flatpak/README.md)
