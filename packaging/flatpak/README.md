# Pirate Cinema Flatpak

## Установка

Эти инструкции рассчитаны на локально собранный пакет. Установите Flatpak и backend XDG Desktop Portal для вашей графической среды. Пакету нужен GNOME Platform 51 с Flathub. Подставьте путь к выбранному файлу и сверьте его SHA-256 по манифесту сборки.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//51
flatpak install --user /path/to/verified-bundle.flatpak
# Запуск через XWayland в сеансе Wayland
flatpak run --user --nosocket=wayland --socket=x11 \
  io.github.cyberboy1999.PirateCinema --xwayland
```

Для этого режима в сеансе Wayland должен быть доступен XWayland. Параметры сокетов действуют только на этот запуск. Если приложение уже открыто, сначала закройте его. Запуск из меню использует штатный режим Flatpak.

XWayland — проверенный режим совместимости. На проверенной связке KDE, WebKitGTK и NVIDIA нативный Wayland иногда показывает более ранний видеокадр во время воспроизведения. Для локального тестирования используйте собственные материалы. Новая схема сборки включает исправленный GStreamer 1.28.10 в самом приложении; перед публикацией необходимо проверить итоговый пакет и реальное воспроизведение.

В AppImage откройте **Настройки → Обслуживание → Создать резервную копию**. Во Flatpak откройте **Импортировать копию AppImage**, выберите созданную папку `backup-…` и перезапустите приложение. Импорт переключает активный профиль на выбранную копию. Предыдущий профиль остаётся на диске. Проверка копии выполняется до переключения. Для повторной установки или обновления используйте тот же идентификатор приложения.

## Install

These steps use a locally built bundle. Install Flatpak and the XDG Desktop Portal backend for your desktop. Add Flathub, install GNOME Platform 51, then substitute the bundle path in the command above after verifying its SHA-256 against the build manifest.

The run command selects XWayland for this launch and requires an available XWayland display in a Wayland session. Close an existing application window first. The desktop launcher keeps the normal Flatpak display selection.

XWayland is the tested compatibility mode. Native Wayland on the tested KDE, WebKitGTK and NVIDIA stack can briefly present older video frames. Use locally built packages with owned test media. The new build includes a source-built GStreamer 1.28.10 stack; the finished package and real playback must be accepted before publication.

In the AppImage, open **Settings → Maintenance → Create backup**. In the Flatpak, select **Import AppImage backup**, choose the resulting `backup-…` folder, and restart the app. The imported profile becomes active. The previous profile remains on disk. A successful import persists across updates. Poster files are recoverable from the library's metadata.

## Build

On a Linux filesystem, install Flatpak, flatpak-builder, Rust stable, Python 3.11+ and the packaging validation tools. Install the matching SDK and Rust extension in the same Flatpak installation.

```sh
flatpak install --user flathub org.gnome.Platform//51 org.gnome.Sdk//51 org.freedesktop.Sdk.Extension.rust-stable//26.08
desktop-file-validate packaging/flatpak/*.desktop
appstreamcli validate --no-net packaging/flatpak/*.metainfo.xml
packaging/flatpak/build.sh /path/on/linux/flatpak-output
```

The build script archives the selected Git commit, stages lockfile-verified Cargo sources and uses the committed FX-Torrent patch. Cargo compiles with `--locked --offline` inside the GNOME SDK. Source staging and runtime installation require network access. The output includes a local OSTree repo, bundle and checksums. The app repo contains the application; GNOME Platform and needed extensions are separate installation dependencies. Record the SDK, platform and Rust extension OSTree commits for release provenance.

The networking permission is used by the local HTTP player, BitTorrent and optional indexers. File access is authorized through the desktop portal. FFmpeg and ffprobe come from the runtime.

## QA scope

The stable release ships Windows NSIS and AppImage after their acceptance gates pass. Flatpak remains an experimental QA candidate and is excluded from the stable Download Center. The previously published GNOME 50 QA bundle is unchanged and still has unverified fixes for CVE-2026-125674 and CVE-2026-145196.

The new GNOME 51 recipe builds six GStreamer 1.28.10 components from upstream SHA-256-pinned source archives into `/app`. Both cited CVEs are fixed upstream in this version. The app scans only `/app/lib/gstreamer-1.0`, uses its bundled plugin scanner, and verifies that the WebKit process resolves GStreamer libraries from `/app`. This avoids using the old GStreamer plugins in the platform for the app's media pipeline; it does not repair the GNOME runtime itself or certify unrelated CVEs. FFmpeg and its codecs-extra extension remain runtime dependencies. The Freedesktop SDK libav registry invalidation patch is retained.

Before producing a bundle, `build.sh` checks effective plugin versions and dynamic linkage and decodes generated H.264/AAC MPEG-TS and local HTTP HLS in the finished app against Platform. A failing check prevents bundle creation. On an installed candidate, the checks can be repeated independently:

```sh
flatpak run --user --command=pirate-cinema-gst-check io.github.cyberboy1999.PirateCinema
flatpak run --user --command=pirate-cinema-gst-smoke io.github.cyberboy1999.PirateCinema
```

[Security report and remaining acceptance](GSTREAMER_QA.md). Use locally built QA packages only with owned test media in an isolated profile until real Flatpak/WebKit playback is accepted. XWayland remains the tested compatibility path; native Wayland is still deferred. [MPEG-TS advisory](https://gstreamer.freedesktop.org/security/sa-2026-0102.html) · [H.264 advisory](https://gstreamer.freedesktop.org/security/sa-2026-0110.html).
