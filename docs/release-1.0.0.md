# Pirate Cinema Desktop 1.0.0

## Русский

- Встроенный FX-Torrent обслуживает потоковые запросы ArtPlayer через локальный мост FFmpeg/HLS.
- Торрент-части и HLS используют общий RAM-бюджет 1536 МиБ. При перемотке вытесненные части могут быть загружены заново.
- История просмотра и настройки хранятся локально. Старый кэш сохраняется при обновлении.

## English

- Embedded FX-Torrent serves ArtPlayer playback through the local FFmpeg/HLS bridge.
- Torrent pieces and HLS share a 1536 MiB RAM budget. Seeking can fetch evicted pieces again.
- Playback history and settings stay local. Upgrading preserves the old cache.
