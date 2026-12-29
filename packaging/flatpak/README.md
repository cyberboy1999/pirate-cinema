# Pirate Cinema Flatpak

## Установка

Установите Flatpak и backend XDG Desktop Portal для вашей графической среды. Пакету нужен GNOME Platform 50 с Flathub.

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user flathub org.gnome.Platform//50
flatpak install --user ./Pirate-Cinema-1.0.2-x86_64.flatpak
# Запуск 1.0.2 через XWayland в сеансе Wayland
flatpak run --user --nosocket=wayland --socket=x11 \
  io.github.cyberboy1999.PirateCinema --xwayland
```

Для этого режима в сеансе Wayland должен быть доступен XWayland. Параметры сокетов действуют только на этот запуск. Если приложение уже открыто, сначала закройте его. Запуск из меню использует штатный режим Flatpak.

В 1.0.2 проверен режим XWayland. На проверенной связке KDE, WebKitGTK и NVIDIA нативный Wayland иногда показывает более ранний видеокадр во время воспроизведения. Исправление перенесено на следующий релиз. Текущая сборка предназначена для QA на собственных материалах. Для релиза ещё требуется подтверждённое обновление безопасности GStreamer в GNOME Platform 50.

В AppImage откройте **Настройки → Обслуживание → Создать резервную копию**. Во Flatpak откройте **Импортировать копию AppImage**, выберите созданную папку `backup-…` и перезапустите приложение. Импорт переключает активный профиль на выбранную копию. Предыдущий профиль остаётся на диске. Проверка копии выполняется до переключения. Для повторной установки или обновления используйте тот же идентификатор приложения.

## Install

Install Flatpak and the XDG Desktop Portal backend for your desktop. Add Flathub, install GNOME Platform 50, then install the local bundle with the commands above.

The run command selects XWayland for this launch and requires an available XWayland display in a Wayland session. Close an existing application window first. The desktop launcher keeps the normal Flatpak display selection.

XWayland is the tested compatibility mode for 1.0.2. Native Wayland on the tested KDE, WebKitGTK and NVIDIA stack can briefly present older video frames. Work on that issue is deferred to the next release. Use this QA build with owned test media. Release still requires a verified GStreamer security update in GNOME Platform 50.

In the AppImage, open **Settings → Maintenance → Create backup**. In the Flatpak, select **Import AppImage backup**, choose the resulting `backup-…` folder, and restart the app. The imported profile becomes active. The previous profile remains on disk. A successful import persists across updates. Poster files are recoverable from the library's metadata.

## Build

On a Linux filesystem, install Flatpak, flatpak-builder, Rust stable, Python 3.11+ and the packaging validation tools. Install the matching SDK and Rust extension in the same Flatpak installation.

```sh
flatpak install --user flathub org.gnome.Platform//50 org.gnome.Sdk//50 org.freedesktop.Sdk.Extension.rust-stable//25.08
desktop-file-validate packaging/flatpak/*.desktop
appstreamcli validate --no-net packaging/flatpak/*.metainfo.xml
packaging/flatpak/build.sh /path/on/linux/flatpak-output
```

The build script archives the selected Git commit, stages lockfile-verified Cargo sources and uses the committed FX-Torrent patch. Cargo compiles with `--locked --offline` inside the GNOME SDK. Source staging and runtime installation require network access. The output includes a local OSTree repo, bundle and checksums. The app repo contains the application; GNOME Platform and needed extensions are separate installation dependencies. Record the SDK, platform and Rust extension OSTree commits for release provenance.

The networking permission is used by the local HTTP player, BitTorrent and optional indexers. File access is authorized through the desktop portal. FFmpeg and ffprobe come from the runtime.
