# Linux diagnostics

Run the monitor against an instrumented Linux build. The output directory must be new. Pass `--profile` to snapshot an existing profile, or omit it for a clean run. SQLite files are copied using SQLite's backup API. Play temporary media from an owned test fixture. Avoid sharing the profile copy or raw logs because they may contain library information.

```sh
tools/linux-test.sh --out /path/on/linux/runs/cold-01 \
  --profile "/path/to/Pirate Cinema" --label old-profile \
  --seconds 120 -- /path/to/pirate-cinema
```

Open the library and scroll, search, open a card, play the owned test video, seek, change audio tracks and close the app. A launch with `--scroll-library` navigates to Library and scrolls it programmatically for a repeatable comparison. A second launch with `--warm-from /path/on/linux/runs/cold-01` copies that run's isolated application and WebView state.

Each run writes `metrics.csv`, `events.jsonl`, `app.log` and `report.md`. The process metrics include each sampled PID's CPU ticks, RSS and kernel I/O counters. GPU readings, where available, cover the whole NVIDIA device. The WebView reports frame intervals, timer delays and first-frame timing. Library timing includes both SQL access and local data preparation. Record the OS, toolkit, GPU, backend, binary revision and fixture for comparisons. Treat the sum of RSS across processes as an upper estimate because pages may be shared.

The diagnostics harness does not capture video. For an owner-approved recording in OBS, select the single Pirate Cinema window in the PipeWire screen capture portal and save `video.mp4` beside the run. Repeat the performance pass with recording off.

For a direct `flatpak run` launch, the monitor records that specific Flatpak instance, includes its inner processes in metrics, and stops it when the run ends. A launch wrapper may open a descriptor at `PIRATE_CINEMA_TEST_INSTANCE_FILE` and forward its number to `flatpak run --instance-id-fd` to enable the same handling. Use only a separate test profile and test directory when granting file access to the Flatpak.

## Experimental Linux renderer flags

`--xwayland` and `--wayland-no-dmabuf` are Linux-only, opt-in experimental mitigations, not a proven fix. Without either flag, the application leaves renderer selection and environment variables unchanged. Each flag sets `GDK_BACKEND` and `WEBKIT_DISABLE_DMABUF_RENDERER=1` only in the current process before GTK, Tao and Dioxus initialization. Passing both flags exits with an error without changing the environment.

To try XWayland for one AppImage launch:

```sh
./Pirate-Cinema-1.0.2-x86_64.AppImage --xwayland
```

For one XWayland Flatpak launch, grant X11 instead of Wayland only for that command:

```sh
flatpak run --nosocket=wayland --socket=x11 \
  io.github.cyberboy1999.PirateCinema --xwayland
```

This does not add a global X11 permission or change the Flatpak manifest. To try native Wayland with WebKitGTK's DMA-BUF renderer disabled, use:

```sh
./Pirate-Cinema-1.0.2-x86_64.AppImage --wayland-no-dmabuf
flatpak run io.github.cyberboy1999.PirateCinema --wayland-no-dmabuf
```

The flags affect only that launch; package defaults and desktop settings stay in place. [Flatpak socket permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html)
