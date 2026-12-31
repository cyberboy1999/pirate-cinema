# Pirate Cinema

<!-- DOWNLOAD_CENTER_START -->
<p align="center"><a href="https://github.com/cyberboy1999/pirate-cinema/releases/tag/v1.0.2"><picture><source media="(max-width: 600px)" srcset="assets/readme/banner-desktop-mobile.svg"><img src="assets/readme/banner-desktop.svg" alt="Pirate Cinema — Desktop v1.0.2" width="38%"></picture></a><a href="https://github.com/cyberboy1999/pirate-cinema-android/releases/tag/v0.6.3"><picture><source media="(max-width: 600px)" srcset="assets/readme/banner-android-mobile.svg"><img src="assets/readme/banner-android.svg" alt="Pirate Cinema — Android v0.6.3" width="30%"></picture></a><picture><source media="(max-width: 600px)" srcset="assets/readme/banner-art-mobile.svg"><img src="assets/readme/banner-art.svg" alt="Pirate Cinema ship mark" width="32%"></picture></p>

## Download / Скачать

Stable builds only · Только стабильные сборки.

[<img src="assets/readme/download/desktop/generated-c8bb7c25755f35b2.svg" alt="Download Windows · x64 · Installer · EXE · 53.8 MiB · v1.0.2" width="260">](https://github.com/cyberboy1999/pirate-cinema/releases/download/v1.0.2/Pirate-Cinema-Setup-1.0.2-win-x64.exe) [<img src="assets/readme/download/desktop/generated-fb570b4ed7ed8d42.svg" alt="Download Linux · x64 · Portable · APPIMAGE · 13.7 MiB · v1.0.2" width="260">](https://github.com/cyberboy1999/pirate-cinema/releases/download/v1.0.2/Pirate-Cinema-1.0.2-x86_64.AppImage) [<img src="assets/readme/download/android/generated-d3e553a1ed91a40d.svg" alt="Download Android · ARM64 + ARMv7 · Application · APK · 37.4 MiB · v0.6.3" width="260">](https://github.com/cyberboy1999/pirate-cinema-android/releases/download/v0.6.3/Pirate-Cinema-Android-0.6.3-arm32-arm64.apk)

Desktop: [Releases](https://github.com/cyberboy1999/pirate-cinema/releases) · [Source](https://github.com/cyberboy1999/pirate-cinema) · [Changelog](https://github.com/cyberboy1999/pirate-cinema/releases/tag/v1.0.2) · 2026-12-30 · [SHA-256](https://github.com/cyberboy1999/pirate-cinema/releases/download/v1.0.2/SHA256SUMS)<br>
Android: [Releases](https://github.com/cyberboy1999/pirate-cinema-android/releases) · [Source](https://github.com/cyberboy1999/pirate-cinema-android) · [Changelog](https://github.com/cyberboy1999/pirate-cinema-android/releases/tag/v0.6.3) · 2026-12-12 · [SHA-256](https://github.com/cyberboy1999/pirate-cinema-android/releases/download/v0.6.3/SHA256SUMS)

[Report a bug / Сообщить об ошибке](https://github.com/cyberboy1999/pirate-cinema/issues) · [Documentation / Документация](COMPONENTS.md)
<!-- DOWNLOAD_CENTER_END -->

**Русский** · [English](#english)

![Главный экран Pirate Cinema Desktop с каталогом Cinemeta](docs/images/pirate-cinema-desktop-0.9.1.png)

Чистый профиль с публичным каталогом Cinemeta. / A clean profile showing the public Cinemeta catalog.

Pirate Cinema — локальная медиатека и плеер для Windows и Linux на Rust и Dioxus. Встроенный FX-Torrent читает выбранный файл с общим бюджетом медиабуферов до 1536 МиБ. FFmpeg готовит HLS-поток для ArtPlayer, а SQLite хранит медиатеку и позицию каждого файла на компьютере.

Используйте собственные материалы и потоки, к которым у вас есть законный доступ. Поиск работает через локальный индекс RuTor или настроенный Torznab. Описания и постеры загружаются из общедоступных источников.

Стабильный Desktop доступен на странице [последнего релиза](https://github.com/cyberboy1999/pirate-cinema/releases/latest). Для Windows x64 выберите NSIS-установщик, для Linux x86_64 — AppImage. Сверить файлы можно по опубликованному `SHA256SUMS`.

На Linux проверен режим совместимости XWayland. В нативном Wayland на проверенной конфигурации возможен неверный порядок видеокадров; исправление отложено. Для AppImage используйте актуальные системные декодеры с исправлениями безопасности.

**Flatpak — экспериментальная QA-сборка**, отдельно от стабильных загрузок. Новая схема сборки использует собственный GStreamer 1.28.10 с исправлениями CVE-2026-125674 и CVE-2026-145196 для медиаконвейера приложения; это не обновляет сам GNOME runtime. До проверки воспроизведения в интерфейсе используйте только доверенные собственные тестовые файлы в изолированном профиле. [Экспериментальные релизы](https://github.com/cyberboy1999/pirate-cinema/releases) · [Установка и перенос профиля](packaging/flatpak/README.md).

## Состав проекта

| Компонент | Назначение |
| --- | --- |
| Rust + Dioxus Desktop | интерфейс и локальная логика приложения |
| FX-Torrent | встроенный BitTorrent-движок |
| FFmpeg + HLS + ArtPlayer | подготовка и воспроизведение видео внутри приложения |
| SQLite | медиатека, настройки сопоставления и история просмотра |
| Cinemeta, TVmaze, Wikidata и Wikipedia | общедоступные метаданные и постеры; история им не передаётся |
| Jackett/Prowlarr Torznab | необязательный дополнительный поиск раздач |

Актуальная Android-версия выпускается в отдельном репозитории [Pirate Cinema Android](https://github.com/cyberboy1999/pirate-cinema-android). Находящийся здесь экспериментальный клиент Dioxus Mobile — отдельный старый прототип, он не входит в настольный релиз.

## Возможности

- локальный поиск по индексу RuTor и опциональный Jackett/Prowlarr Torznab;
- добавление `magnet:`-ссылок из приложения и браузера;
- медиатека с постерами, русскими описаниями, фильтрами и сортировкой;
- локальные типографические обложки с режимами «Авто», «Локальные» и «Постеры»;
- локальные списки «Избранное» и «Смотреть позже»;
- выбор фильма, сезона, серии и конкретного видеофайла;
- встроенный ArtPlayer: продолжение просмотра, перемотка, аудиодорожка, полноэкранный режим и следующий эпизод;
- отметка «Просмотрено» при первом запуске файла;
- блок «Продолжить просмотр»;
- онлайн-видео и плейлисты: сезоны, серии, качество, автопереход и локальная история;
- сохранённые плейлисты и недавно просмотренные онлайн-видео на главной;
- локальные резервные копии, диагностика, обновления и системный трей;
- русский и английский интерфейс.

Все пользовательские данные остаются на компьютере. Pirate Cinema обращается к Cinemeta, TVmaze, Wikidata и русской Wikipedia только за общедоступными названиями, описаниями и изображениями; история просмотра им не передаётся.

Онлайн-поиск отправляет источнику введённый запрос, а запуск — идентификатор выбранного видео или плейлиста. История остаётся локальной. Для просмотра нужен общедоступный поток; ограничения доступа не обходятся.

## Веб-пульт

Веб-пульт управляет только уже открытым ArtPlayer: воспроизведением, перемоткой, громкостью, следующей серией, полноэкранным режимом и озвучкой. Медиатека, поиск и magnet-ссылки с телефона недоступны.

1. Подключите телефон и компьютер к одной Wi-Fi сети.
2. Запустите видео и откройте в настройках ArtPlayer пункт **Веб-пульт → Показать QR-код**. Пульт также можно включить на странице **Настройки** приложения.
3. Отсканируйте QR-код камерой телефона и откройте локальную страницу.
4. При желании выберите в меню браузера **Добавить на главный экран**. Pirate Cinema должен оставаться запущенным.

Пульт выключен по умолчанию. Используйте его в доверенной локальной сети. QR-код содержит случайный токен, который можно отозвать в приложении. Порт по умолчанию — `8787`.

## Установка

Готовые пакеты находятся в [последнем релизе](https://github.com/cyberboy1999/pirate-cinema/releases/latest). Все сборки предназначены для 64-битных систем.

### Windows 10/11

Скачайте `Pirate-Cinema-Setup-*-win-x64.exe`. Нужен 64-битный Windows 10/11 и Microsoft Edge WebView2 Runtime. FFmpeg и Visual C++ Runtime уже входят в установщик. Он обновляет существующую установку или заменяет прежнюю Electron-версию, сохраняя пользовательские данные.

Установщик предлагает русский и английский языки, выбор папки и ярлыков. FFmpeg поддерживает NVIDIA NVENC и программный резерв libx264. Для Windows отдельный GStreamer не требуется. На Linux нужны системные декодеры, перечисленные ниже.

### Linux AppImage

AppImage содержит Pirate Cinema, а FFmpeg, GTK и WebKitGTK использует из системы. Перед первым запуском установите зависимости своей системы.

Готовый Linux AppImage требует glibc 2.39 или новее (например Ubuntu 24.04+).

Debian и Ubuntu:

```sh
sudo apt install ffmpeg libgtk-3-0 libwebkit2gtk-4.1-0 libayatana-appindicator3-1 xdotool libfuse2 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav
```

Fedora, RHEL и совместимые системы:

```sh
sudo dnf install ffmpeg gtk3 webkit2gtk4.1 libayatana-appindicator xdotool fuse-libs
```

Arch Linux и CachyOS:

```sh
sudo pacman -Syu --needed ffmpeg gtk3 webkit2gtk-4.1 libayatana-appindicator xdotool fuse2 gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav
```

**РЕД ОС / RED OS**

```sh
sudo dnf install -y \
  gtk3 librsvg2 \
  'libwebkit2gtk-4.1.so.0()(64bit)' \
  'libayatana-appindicator3.so.1()(64bit)' \
  'libxdo.so.3()(64bit)' \
  ffmpeg gstreamer1-plugin-libav
```

После установки зависимостей разрешите запуск AppImage:

```sh
chmod +x Pirate-Cinema-*-x86_64.AppImage
```

## Данные и миграция

Основной профиль Rust хранится в `%LOCALAPPDATA%\Pirate Cinema` на Windows и в `$XDG_DATA_HOME/Pirate Cinema` на Linux. При первом запуске выполняется одноразовый импорт из прежней Electron-версии и предыдущего Rust-прототипа. Импорт добавляет только отсутствующие записи и не изменяет исходные базы.

Торрент-движок FX-Torrent работает внутри приложения и открывает только временный read-only HTTP-порт на `127.0.0.1`. При просмотре торрент-части и HLS хранятся в RAM с общим бюджетом 1536 МиБ. При закрытии плеера освобождаются буферы и останавливается FFmpeg. Чтобы сохранить исходное видео, выберите «Сохранить файл» в списке файлов раздачи.

## Сборка из исходного кода

См. [сборку, тесты и упаковку настольного приложения](desktop-rust/README.md).

Сторонние компоненты и лицензии перечислены в [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

---

## English

Get the stable desktop build from the [latest release](https://github.com/cyberboy1999/pirate-cinema/releases/latest). Choose the NSIS installer for Windows x64 or the AppImage for Linux x86_64. Verify the files against the published `SHA256SUMS`.

Pirate Cinema is a local-first media library and player for Windows and Linux, built with Rust and Dioxus. Embedded FX-Torrent reads the selected file within a shared media buffer budget of up to 1536 MiB. FFmpeg prepares HLS for ArtPlayer, while SQLite keeps the library and per-file playback positions on your computer.

Use media you own and streams you may legally access. Search the local RuTor index or a configured Torznab provider. Descriptions and posters come from public metadata sources. XWayland is the tested Linux compatibility mode. Native Wayland can present frames out of order on the tested configuration; a fix is deferred. Use up-to-date system codecs with security fixes for AppImage.

**Flatpak is an experimental QA build**, separate from stable downloads. The new recipe bundles GStreamer 1.28.10 with fixes for CVE-2026-125674 and CVE-2026-145196 in the app media pipeline; it does not upgrade the GNOME runtime itself. Until playback in the GUI is accepted, use only trusted, owned test media in an isolated profile. [Experimental releases](https://github.com/cyberboy1999/pirate-cinema/releases) · [Installation and profile transfer](packaging/flatpak/README.md).

### Project components

| Component | Purpose |
| --- | --- |
| Rust + Dioxus Desktop | user interface and local application logic |
| FX-Torrent | embedded BitTorrent engine |
| FFmpeg + HLS + ArtPlayer | in-app video preparation and playback |
| SQLite | library, metadata mappings, and viewing history |
| Cinemeta, TVmaze, Wikidata, and Wikipedia | public metadata and posters; viewing history is never sent |
| Jackett/Prowlarr Torznab | optional additional torrent search |

The current Android edition is maintained in the separate [Pirate Cinema Android](https://github.com/cyberboy1999/pirate-cinema-android) repository. The experimental Dioxus Mobile client in this repository is an older, separate prototype and is not included in the desktop release.

### Features

- local RuTor index search and optional Jackett/Prowlarr Torznab;
- deterministic local cover art with Auto, Local, and Posters modes;
- local Favorites and Watch Later collections;
- `magnet:` links from the application or browser;
- a poster library with descriptions, filters, and sorting;
- movie, season, episode, and exact-file selection;
- embedded ArtPlayer resume, seeking, audio-track memory, fullscreen, and next episode;
- launch-based Viewed markers and Continue Watching;
- online videos and playlists with episode selection, quality memory, auto-next, and local history;
- saved playlists and recently watched online videos on Home;
- local backup, diagnostics, updates, and system tray;
- Russian and English interfaces.

Playback history stays on the computer. Cinemeta, TVmaze, Wikidata, and Russian Wikipedia receive only public metadata queries, never the local history database.

Online sources receive explicit search queries and selected video/playlist identifiers, not the history database. Playback requires an accessible public stream; access restrictions are not bypassed.

### Web remote

The Web remote controls only an already active ArtPlayer session: play/pause, seeking, volume, next episode, fullscreen, and audio track. It cannot browse the library, search, or submit magnet links.

1. Connect the phone and computer to the same Wi-Fi network.
2. Start a video, then open **Web remote → Show QR code** in ArtPlayer settings. You can also start it from the application **Settings** page.
3. Scan the QR code with the phone camera and open the local page.
4. Optionally use the browser menu to **Add to Home screen**. Pirate Cinema must remain running.

The remote is off by default. Use it on a trusted local network. The QR code contains a random token you can revoke in the app. The default port is `8787`.

### Installation

Download packages from the [latest release](https://github.com/cyberboy1999/pirate-cinema/releases/latest). Builds target 64-bit systems.

#### Windows 10/11

Run `Pirate-Cinema-Setup-*-win-x64.exe`. It requires 64-bit Windows 10/11 and Microsoft Edge WebView2 Runtime. FFmpeg and Visual C++ Runtime are bundled. The installer updates an existing installation or replaces the former Electron edition while preserving user data.

The installer offers Russian and English, installation location and shortcuts. FFmpeg supports NVIDIA NVENC and libx264 software fallback. Windows does not require a separate GStreamer installation. Linux uses the system codecs listed below.

#### Linux AppImage

The AppImage contains Pirate Cinema and uses the system FFmpeg, GTK, and WebKitGTK. Install the runtime for your distribution before first launch.

The prebuilt Linux AppImage requires glibc 2.39 or newer (for example Ubuntu 24.04+).

Debian and Ubuntu:

```sh
sudo apt install ffmpeg libgtk-3-0 libwebkit2gtk-4.1-0 libayatana-appindicator3-1 xdotool libfuse2 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav
```

Fedora, RHEL, and compatible distributions:

```sh
sudo dnf install ffmpeg gtk3 webkit2gtk4.1 libayatana-appindicator xdotool fuse-libs
```

Arch Linux and CachyOS:

```sh
sudo pacman -Syu --needed ffmpeg gtk3 webkit2gtk-4.1 libayatana-appindicator xdotool fuse2 gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav
```

**РЕД ОС / RED OS**

```sh
sudo dnf install -y \
  gtk3 librsvg2 \
  'libwebkit2gtk-4.1.so.0()(64bit)' \
  'libayatana-appindicator3.so.1()(64bit)' \
  'libxdo.so.3()(64bit)' \
  ffmpeg gstreamer1-plugin-libav
```

Then make the AppImage executable:

```sh
chmod +x Pirate-Cinema-*-x86_64.AppImage
```

### Data migration

The Rust profile lives in `%LOCALAPPDATA%\Pirate Cinema` on Windows and `$XDG_DATA_HOME/Pirate Cinema` on Linux. On first launch it performs a one-time, non-destructive import from the former Electron edition and Rust prototype. Existing source databases are never modified.

The embedded FX-Torrent engine exposes only an ephemeral read-only HTTP port on `127.0.0.1`. Torrent pieces and HLS share a 1536 MiB RAM budget during playback. Closing the player releases its buffers and stops FFmpeg. Choose **Save file** in a torrent's file list to save the original video.

### Development

See [desktop build, test and packaging instructions](desktop-rust/README.md).

Third-party components and licenses are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

Готовому AppImage не нужны Rust и компилятор. Нужны FFmpeg, GTK3,
WebKitGTK 4.1 и GStreamer-декодеры: FFmpeg приложения не заменяет
декодеры HTML5-видео внутри WebKitGTK.

Ubuntu / Debian:

```sh
sudo apt update
sudo apt install ffmpeg libgtk-3-0 libwebkit2gtk-4.1-0 libayatana-appindicator3-1 librsvg2-2 xdotool libfuse2 gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-plugins-bad gstreamer1.0-plugins-ugly gstreamer1.0-libav
```

В новых Ubuntu пакет FUSE может называться `libfuse2t64`.

Arch Linux / CachyOS:

```sh
sudo pacman -Syu --needed ffmpeg gtk3 webkit2gtk-4.1 libayatana-appindicator librsvg xdotool fuse2 gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-plugins-ugly gst-libav
chmod +x Pirate-Cinema-*-x86_64.AppImage
```

**РЕД ОС / RED OS**

```sh
sudo dnf install -y \
  gtk3 librsvg2 \
  'libwebkit2gtk-4.1.so.0()(64bit)' \
  'libayatana-appindicator3.so.1()(64bit)' \
  'libxdo.so.3()(64bit)' \
  ffmpeg gstreamer1-plugin-libav
```

После установки декодеров полностью закройте и снова запустите приложение.
При ошибках EGL/Mesa проверьте драйвер GPU и доступ текущего пользователя
к `/dev/dri/renderD*`. Программная отрисовка пригодна для диагностики,
но не является рекомендуемой постоянной настройкой.

### English

The AppImage needs system FFmpeg, GTK3, WebKitGTK 4.1 and GStreamer codecs.
Rust and a compiler are only required when building from source. Use the
Ubuntu/Debian or Arch/CachyOS commands above; restart the app after installing
codecs. The FFmpeg executable does not supply codecs to WebKitGTK HTML5 video.
On recent Ubuntu versions, use `libfuse2t64` if `libfuse2` is unavailable.
EGL/Mesa failures require checking GPU drivers and access to `/dev/dri/renderD*`.

Package references: [Arch WebKitGTK](https://archlinux.org/packages/extra/x86_64/webkit2gtk-4.1/),
[Arch gst-libav](https://archlinux.org/packages/extra/x86_64/gst-libav/),
[Ubuntu GStreamer packages](https://packages.ubuntu.com/search?keywords=gstreamer).

## Fedora codecs / Кодеки Fedora

Enable [RPM Fusion](https://rpmfusion.org/Configuration) first / Сначала подключите RPM Fusion.

```sh
sudo dnf install gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-bad-free gstreamer1-plugins-bad-freeworld gstreamer1-plugins-ugly gstreamer1-libav
```

Restart the app after installing codecs / После установки перезапустите приложение.

