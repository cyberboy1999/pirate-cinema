"""Run Pirate Cinema with isolated data and collect local process measurements."""

import argparse
import csv
import json
import os
from pathlib import Path
import shutil
import signal
import sqlite3
import statistics
import subprocess
import time


def copy_profile(source, target):
    """Use SQLite's backup API so a committed WAL cannot be lost in the copy."""
    for entry in source.iterdir():
        if (
            entry.is_symlink()
            or entry.name.endswith(("-wal", "-shm", "-journal"))
            or (source.name == "rqbit" and entry.name == "downloads")
        ):
            continue
        destination = target / entry.name
        if entry.is_dir():
            destination.mkdir()
            copy_profile(entry, destination)
        elif entry.is_file() and entry.suffix == ".sqlite":
            with sqlite3.connect(entry.as_uri() + "?mode=ro", uri=True) as db:
                with sqlite3.connect(destination) as snapshot:
                    db.backup(snapshot)
        elif entry.is_file():
            shutil.copyfile(entry, destination)


def process_tree(pid):
    remaining = [pid] if pid else []
    visited = set()
    while remaining:
        current = remaining.pop()
        if current in visited:
            continue
        visited.add(current)
        try:
            children = (Path("/proc") / current / "task" / current / "children").read_text()
            remaining.extend(children.split())
        except OSError:
            pass
    return visited


def sample_processes(group, instance_pid=None):
    sandbox = process_tree(instance_pid)
    for proc in Path("/proc").iterdir():
        if not proc.name.isdecimal():
            continue
        try:
            name, stat = (proc / "stat").read_text().rsplit(")", 1)
            fields = stat.split()
            # Flatpak's inner application may have a separate session from its launcher.
            if int(fields[3]) != group and proc.name not in sandbox:
                continue
            io = {}
            try:
                io = dict(line.split(":") for line in (proc / "io").read_text().splitlines())
            except OSError:
                pass
            yield [proc.name, name.partition("(")[2], int(fields[11]) + int(fields[12]),
                   int(fields[21]) * os.sysconf("SC_PAGE_SIZE"),
                   io.get("read_bytes", "").strip(), io.get("write_bytes", "").strip()]
        except (OSError, ValueError, IndexError):
            continue


def command_output(*args):
    try:
        return subprocess.check_output(args, stderr=subprocess.DEVNULL, text=True, timeout=1).strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def flatpak_instance(path):
    if path.is_file():
        value = path.read_text().strip()
        if value.isascii() and value.isdecimal():
            return value
    return None


def flatpak_pid(instance):
    if instance is None:
        return None
    for line in command_output("flatpak", "ps", "--columns=instance,pid").splitlines():
        fields = line.split()
        if len(fields) == 2 and fields[0] == instance:
            return fields[1]
    return None


def profile_report(path):
    if not path.is_file():
        return []
    results = []
    queries = {
        "integrity": "PRAGMA quick_check",
        "library rows": "SELECT count(*) FROM engine_library",
        "playback rows": "SELECT count(*) FROM media_file_history",
        "metadata rows": "SELECT count(*) FROM media_metadata",
        "collection rows": "SELECT count(*) FROM media_collections",
    }
    try:
        with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True, timeout=1) as db:
            for label, query in queries.items():
                started = time.monotonic()
                try:
                    value = db.execute(query).fetchone()[0]
                except sqlite3.Error:
                    value = "unavailable"
                elapsed = (time.monotonic() - started) * 1000
                results.append(f"- SQLite {label}: {value} ({elapsed:.2f} ms)")
    except sqlite3.Error:
        results.append("- SQLite snapshot could not be opened read-only")
    return results

def timing_report(path, launch):
    records = [json.loads(line) for line in path.read_text().splitlines()]
    samples = [record["data"] for record in records if record["event"] == "webview_timing"]
    first = next((sample for sample in samples if sample["kind"] == "first_frames"), None)
    batches = [sample for sample in samples if sample["kind"] == "batch" and sample["scrolls"]]
    result = []
    if first:
        result.append(f"- First WebView frames: {(first['epoch_s'] - launch) * 1000:.1f} ms")
    for key, label in (("frames_ms", "Frame interval"), ("timer_delays_ms", "UI timer delay")):
        values = sorted(value for batch in batches for value in batch[key])
        if values:
            p95 = values[(len(values) * 95 + 99) // 100 - 1]
            result.append(f"- {label} during scroll: median {statistics.median(values):.1f} ms, "
                          f"p95 {p95:.1f} ms ({len(values)} samples)")
    for record in records:
        if record["event"] in {"read_library", "load_library_ui"}:
            result.append(f"- {record['event']}: {record['data']['ms']:.1f} ms")
    return "\n".join(result) or "No instrumented UI timing events were received."

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True, help="new, private run directory")
    parser.add_argument("--profile", type=Path, help="optional profile directory to snapshot")
    parser.add_argument("--warm-from", type=Path, help="copy the isolated profile and XDG state of a prior run")
    parser.add_argument("--seconds", type=float, default=90)
    parser.add_argument("--label", default="manual")
    parser.add_argument("--scroll-library", action="store_true",
                        help="open Library and perform a repeatable scroll in an instrumented build")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if args.profile and args.warm_from:
        parser.error("--profile and --warm-from are mutually exclusive")
    if not command or args.seconds <= 0:
        parser.error("provide a command after -- and a positive duration")

    out = args.out.resolve()
    warm = args.warm_from.resolve(strict=True) if args.warm_from else None
    source = (warm / "profile") if warm else args.profile
    source = source.resolve(strict=True) if source else None
    if (source and out.is_relative_to(source)) or (warm and out.is_relative_to(warm)):
        parser.error("run output must be outside the source run and profile")
    out.mkdir(mode=0o700, parents=True)
    profile = out / "profile"
    profile.mkdir()
    if source:
        copy_profile(source, profile)
    for folder in ("xdg-data", "xdg-cache", "xdg-config"):
        (out / folder).mkdir()
        if warm and (warm / folder).is_dir():
            copy_profile(warm / folder, out / folder)
    instance_file = out / "flatpak-instance"
    env = os.environ | {
        "PIRATE_CINEMA_DATA_DIR": str(profile),
        "XDG_DATA_HOME": str(out / "xdg-data"),
        "XDG_CACHE_HOME": str(out / "xdg-cache"),
        "XDG_CONFIG_HOME": str(out / "xdg-config"),
        "RUST_BACKTRACE": "1",
        "PIRATE_CINEMA_TEST_EVENTS": str(out / "events.jsonl"),
        "PIRATE_CINEMA_TEST_SCROLL": str(int(args.scroll_library)),
        "PIRATE_CINEMA_TEST_INSTANCE_FILE": str(instance_file),
    }
    start = time.monotonic()
    epoch = time.time()
    with (out / "events.jsonl").open("a", buffering=1) as events:
        with (out / "app.log").open("w") as log, (out / "metrics.csv").open("w") as metrics:
            def event(name, **details):
                events.write(json.dumps({"epoch_s": time.time(), "event": name, **details}) + "\n")

            writer = csv.writer(metrics)
            writer.writerow(["epoch_s", "elapsed_s", "pid", "process", "cpu_ticks",
                             "rss_bytes", "read_bytes", "write_bytes", "gpu_device_sample"])
            event("launch", label=args.label)
            if Path(command[0]).name == "flatpak" and command[1:2] == ["run"]:
                with instance_file.open("w") as descriptor:
                    fd = descriptor.fileno()
                    launch = [*command[:2], f"--instance-id-fd={fd}", *command[2:]]
                    app = subprocess.Popen(launch, env=env, stdout=log, stderr=subprocess.STDOUT,
                                           start_new_session=True, pass_fds=(fd,))
            else:
                app = subprocess.Popen(command, env=env, stdout=log, stderr=subprocess.STDOUT,
                                       start_new_session=True)
            reason = "exited"
            flatpak_still_running = False
            try:
                while app.poll() is None and time.monotonic() - start < args.seconds:
                    elapsed = time.monotonic() - start
                    for row in sample_processes(app.pid, flatpak_pid(flatpak_instance(instance_file))):
                        writer.writerow([epoch + elapsed, elapsed, *row, ""])
                    gpu = command_output("nvidia-smi", "--query-gpu=index,utilization.gpu,memory.used",
                                         "--format=csv,noheader,nounits")
                    if gpu:
                        writer.writerow([epoch + elapsed, elapsed, "", "", "", "", "", "", gpu])
                    metrics.flush()
                    time.sleep(max(0, 0.5 - (time.monotonic() - start - elapsed)))
                if app.poll() is None:
                    reason = "time_limit"
            except KeyboardInterrupt:
                reason = "interrupted"
            finally:
                instance = flatpak_instance(instance_file)
                cleanup = None
                if flatpak_pid(instance) is not None:
                    cleanup = subprocess.run(
                        ["flatpak", "kill", instance], stdout=log, stderr=subprocess.STDOUT,
                        check=False, timeout=5,
                    )
                # The session belongs to this run. Clean up children left after app exit.
                try:
                    os.killpg(app.pid, signal.SIGTERM)
                except ProcessLookupError:
                    pass
                try:
                    app.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    os.killpg(app.pid, signal.SIGKILL)
                    app.wait()
                if instance is not None:
                    deadline = time.monotonic() + 5
                    flatpak_still_running = flatpak_pid(instance) is not None
                    while flatpak_still_running and time.monotonic() < deadline:
                        time.sleep(0.1)
                        flatpak_still_running = flatpak_pid(instance) is not None
                    if cleanup is not None or flatpak_still_running:
                        event("flatpak_cleanup", instance=instance, stopped=not flatpak_still_running,
                              returncode=cleanup.returncode if cleanup is not None else None)
                event("exit", reason=reason, returncode=app.returncode)
    (out / "report.md").write_text(
        f"# Pirate Cinema Linux run\n\n"
        f"- Label: {args.label}\n"
        f"- Startup state: {'reused isolated data' if warm else 'fresh XDG state'}\n"
        f"- Kernel: {os.uname().release}\n"
        f"- OS: {command_output('lsb_release', '-ds') or Path('/etc/os-release').read_text().splitlines()[0]}\n"
        f"- Session: {os.environ.get('XDG_SESSION_TYPE', 'unknown')}\n"
        f"- GTK backend override: {os.environ.get('GDK_BACKEND', 'none')}\n"
        f"- WebKitGTK: {command_output('pkg-config', '--modversion', 'webkit2gtk-4.1') or 'unknown'}\n"
        f"- GPU: {command_output('nvidia-smi', '--query-gpu=name,driver_version', '--format=csv,noheader') or 'unknown'}\n"
        f"- CPU ticks per second: {os.sysconf('SC_CLK_TCK')}\n"
        f"- Exit: {reason} ({app.returncode})\n\n"
        "GPU samples describe the whole device. WebKit subprocess RSS is reported separately.\n"
        "Review events.jsonl for application timestamps and app.log for errors.\n\n"
        + timing_report(out / "events.jsonl", epoch) + "\n\n"
        + "\n".join(profile_report(profile / "history.sqlite")) + "\n"
    )
    if flatpak_still_running:
        return 1
    return app.returncode if reason == "exited" else 0


if __name__ == "__main__":
    raise SystemExit(main())
