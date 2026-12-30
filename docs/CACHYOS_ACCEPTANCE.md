# Финальная проверка AppImage на CachyOS

Один прогон с собственным коротким двухдорожечным роликом. Скопируйте в отдельную папку три файла из Windows-рабочего каталога:

| Файл | Откуда в `Z:\ChatGPT\desktop-rust\profile` |
| --- | --- |
| `Pirate-Cinema-1.0.2-x86_64.AppImage` | `rc-102-current-linux-artifacts` |
| `owned-qa.mp4` | `rc-102-owned/runs/flatpak-compact-playback` |
| `fx-owned-live-seed.py` | корень `profile` |

AppImage собран из `b13afd5`. В папке проверки выполните:

```bash
sha256sum -c <<'HASHES'
ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99  Pirate-Cinema-1.0.2-x86_64.AppImage
15f1e068894af228ba61ab41c844e52442e322f73b91905499370f9a259c735e  owned-qa.mp4
a4d2d7b483ca83cceeb3ad1b31969e2fea249442025d3bee5a8b1e0d28638fd2  fx-owned-live-seed.py
HASHES
pacman -Q gstreamer gst-plugins-base-libs gst-plugins-bad gst-plugins-bad-libs
gst-inspect-1.0 h264parse | grep -E 'Filename|Version|Origin'
gst-inspect-1.0 tsdemux | grep -E 'Filename|Version|Origin'
```

Запишите вывод. Для обоих плагинов требуется GStreamer 1.28.10 или новее из доверенного репозитория дистрибутива либо подтверждённые backport-исправления обоих бюллетеней. При расхождении источника или версии остановите приёмку и сохраните вывод. [Пакет Arch](https://archlinux.org/packages/extra/x86_64/gst-plugins-bad/) · [MPEG-TS](https://gstreamer.freedesktop.org/security/sa-2026-0102.html) · [H.264](https://gstreamer.freedesktop.org/security/sa-2026-0110.html)

Запустите локальный сид и AppImage с отдельным профилем. В сеансе Wayland должен быть доступен XWayland.

```bash
work=$(mktemp -d)
trap 'kill "$seed" 2>/dev/null || true' EXIT
export PIRATE_CINEMA_DATA_DIR="$work/profile"
export XDG_DATA_HOME="$work/data" XDG_CACHE_HOME="$work/cache" XDG_CONFIG_HOME="$work/config"
python3 fx-owned-live-seed.py "$PWD/owned-qa.mp4" "$PIRATE_CINEMA_DATA_DIR" >"$work/seed.log" 2>&1 &
seed=$!
for i in {1..20}; do grep -q '^READY' "$work/seed.log" && break; sleep 1; done
grep '^READY' "$work/seed.log" || exit 1
printf '{}\n' >"$PIRATE_CINEMA_DATA_DIR/migration-0.5.8-complete.json"
printf '%s\n' '{"onboarding_complete":true,"close_to_tray":false,"close_behavior_configured":true}' >"$PIRATE_CINEMA_DATA_DIR/settings.json"
chmod u+x ./Pirate-Cinema-1.0.2-x86_64.AppImage
GDK_BACKEND=x11 ./Pirate-Cinema-1.0.2-x86_64.AppImage --appimage-extract-and-run --xwayland >"$work/app.log" 2>&1
printf 'Логи: %s\n' "$work"
```

1. Прокрутите главную страницу вниз и обратно. Проверьте, что интерфейс остаётся отзывчивым.
2. Откройте **Медиатека → Owned fixture → owned-qa.mp4**. Убедитесь, что время воспроизведения идёт. Перемотайте примерно на 12 с, затем назад на 5 с. Переключитесь на дорожку 2.
3. Войдите в полноэкранный режим и выйдите из него. Штатно закройте плеер и окно. Запишите позиции после перемотки и любые ошибки. Сохраните `app.log`, `seed.log` и вывод проверки версий.

Этот прогон проверяет AppImage и системные кодеки CachyOS. Гейт отдельного Flatpak остаётся открытым.

## Если запуск останавливается в AppImageLauncher

Для проверенного AppImage с SHA-256 `ea6f82684dbc65b281dc939cf060701cc9a4e9f58143a3c035cc950adfff6e99` есть резервная точка входа. После проверки суммы и запуска локального сида из инструкции выше используйте следующие две команды вместо строки запуска AppImage. Утилита `unsquashfs` должна быть уже установлена. Команды извлекают только этот пакет в отдельную папку и сохраняют тот же тестовый профиль.

```bash
unsquashfs -o 944632 -d "$work/AppDir" ./Pirate-Cinema-1.0.2-x86_64.AppImage
GDK_BACKEND=x11 "$work/AppDir/AppRun" --xwayland >"$work/app.log" 2>&1
```

Запишите, какой из двух способов использовался. Ночной тест подтвердил воспроизведение и закрытие извлечённого AppRun в приватном Xvfb. Проверка штатного запуска AppImage и физического вывода KDE остаётся частью утреннего прогона.

### Qualification by host

- CachyOS KDE under XWayland has the owner's physical 432-second playback result at Linux commit `ec6bb77`. For the exact AppImage hash above, record `ffmpeg -version`, `pacman -Q webkit2gtk-4.1 gtk3` and the GStreamer package/plugin checks above. Use signed distribution packages and record the plugin revisions and origins alongside the artifact hash. The existing physical playback result does not contain this complete receipt.
- Ubuntu WSL with Xvfb confirmed startup for the exact AppImage. The packaging baseline requires glibc 2.39+, GTK3, WebKitGTK 4.1 and host FFmpeg. Successful startup confirms those components loaded in that environment. To qualify any Ubuntu host for playback, confirm both GStreamer fixes from the distro's package security records and then test actual playback. Native Wayland remains deferred.
- Flatpak resolves GStreamer from GNOME Platform 50. Host qualification for AppImage does not qualify the Flatpak runtime.
