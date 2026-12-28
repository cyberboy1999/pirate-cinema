"""Check ordered, pixel-matched frames from the numbered Linux QA fixture."""

import argparse
import csv
from dataclasses import dataclass
from math import isfinite


@dataclass(frozen=True)
class Sample:
    time: float
    frame: int
    margin: int


def check_order(samples, loop_frames, minimum_margin, seek_windows):
    reversals = []
    compared = 0
    previous = None
    for sample in samples:
        if not isfinite(sample.time) or not 0 <= sample.frame < loop_frames:
            raise ValueError(f"invalid capture sample: {sample}")
        if previous is not None:
            if sample.time <= previous.time:
                raise ValueError("recording timestamps must be strictly increasing")
            crosses_seek = any(
                start <= sample.time and end >= previous.time
                for start, end in seek_windows
            )
            if min(previous.margin, sample.margin) >= minimum_margin and not crosses_seek:
                compared += 1
                step = (sample.frame - previous.frame + loop_frames // 2) % loop_frames
                step -= loop_frames // 2
                if step < 0:
                    reversals.append((previous, sample, step))
        previous = sample
    return compared, reversals


def seek_window(value):
    try:
        start, end = map(float, value.split(":"))
        if not isfinite(start) or not isfinite(end) or not 0 <= start <= end:
            raise ValueError
        return start, end
    except ValueError as exc:
        raise argparse.ArgumentTypeError("expected START:END in recording seconds") from exc


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("matches", help="TSV with recording_pts, fixture_frame and margin")
    parser.add_argument("--loop-frames", type=int, default=450)
    parser.add_argument("--minimum-margin", type=int, default=7)
    parser.add_argument("--minimum-pairs", type=int, default=75)
    parser.add_argument("--seek", type=seek_window, action="append", default=[])
    args = parser.parse_args()
    if args.loop_frames < 3 or args.minimum_pairs < 1 or args.minimum_margin < 0:
        parser.error("invalid loop size, pair count or match margin")
    with open(args.matches, newline="", encoding="utf-8") as matches:
        rows = csv.DictReader(matches, delimiter="\t")
        samples = (
            Sample(float(row["recording_pts"]), int(row["fixture_frame"]), int(row["margin"]))
            for row in rows
        )
        compared, reversals = check_order(samples, args.loop_frames, args.minimum_margin, args.seek)

    print(f"Compared {compared} adjacent pairs. Backwards candidates: {len(reversals)}.")
    for previous, current, step in reversals[:10]:
        print(f"{previous.time:.3f} → {current.time:.3f} s: "
              f"{previous.frame} → {current.frame} ({step:+d} frames)")
    if compared < args.minimum_pairs:
        print(f"Insufficient matching pairs (need {args.minimum_pairs}).")
        return 2
    return int(bool(reversals))


if __name__ == "__main__":
    raise SystemExit(main())
