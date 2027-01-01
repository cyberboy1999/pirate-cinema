# Pirate Cinema Desktop 1.0.4

## Русский

- На главной появились отдельные горизонтальные подборки Cinemeta для фильмов (19 жанров) и сериалов (22 жанра), до 50 карточек в каждой. При открытии главной страницы фоновые запросы автоматически загружают Action для фильмов и Drama для сериалов. Кэш отображается сразу, устаревшие данные обновляются в фоне; одновременно выполняется не более двух сетевых запросов. Кеш на 1 час, сохранение выбора при возврате на главную и резервный показ ранее загруженных данных при сетевой ошибке.
- Русские названия карточек популярных фильмов, популярных сериалов и жанровых подборок подгружаются пакетно через Wikidata в фоне, независимо от языка интерфейса. Все четыре полки используют общий кеш названий. Добавлена отдельная полка популярных сериалов. Названия сохраняются в локальном кеше; при отсутствии перевода отображается оригинал.
- Устранены повторные запросы метаданных по совпадающим русским и английским вариантам названий. Сохранены порядок источников и поведение текущей библиотеки.
- Усилена проверка реальных установочных пакетов: Windows — обновление с v1.0.3 с сохранением настроек, библиотеки, истории, кеша и избранного; AppImage и Flatpak — реальное воспроизведение, перемотка и восстановление позиции на синтетическом тестовом видео. Публикация только из точных проверенных артефактов.
- Windows x64 (NSIS), Linux x86_64 (AppImage, Flatpak). На Linux проверяется режим совместимости XWayland; нативный Wayland не заявляется. Приложение получает из Cinemeta публичные метаданные, не видео. Android выпускается отдельно.

## English

- Separate Cinemeta genre shelves on Home: 19 movie genres and 22 series genres, up to 50 cards per selected genre. Action movies and Drama series load automatically in the background on Home. Cached cards appear immediately; expired entries refresh in the background with at most two concurrent requests. One-hour cache, selection retained when returning Home, stale-cache fallback on network failures.
- Popular movies, popular series and genre-card Russian display titles load via batched Wikidata requests in the background, independently of interface language. All four shelves share one title cache; a separate popular series shelf has been added. Titles are cached locally, with original-title fallback.
- Deduplicate repeated bilingual metadata lookups without changing provider order or the existing library.
- Stronger real package smoke gates: Windows stable v1.0.3 in-place upgrade preserving profile data; AppImage and Flatpak actual owned-fixture playback, seeking and saved-position resume. The installed Windows Home GUI also checks default genre loading, switching, scrolling, stale-cache preview and returning Home. Stable releases use the exact checked artifacts.
- Windows x64 (NSIS) and Linux x86_64 (AppImage, Flatpak). XWayland compatibility mode is tested; native Wayland is not claimed. Cinemeta supplies public metadata, not media streams. Android is released separately.
