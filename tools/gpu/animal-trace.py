"""Read world-space animal observations. No renderer required."""
import csv
import math
from typing import NamedTuple

BODIES = [f"{name}-{i+1}" for name, n in (("swimmer", 3), ("crawler", 8)) for i in range(n)]
PREY = [f"pikaia-{i+1}" for i in range(3)]
FIELDS = "tick subject state x y z forward_x forward_y forward_z feeding".split()


class Observation(NamedTuple):
    state: str
    position: tuple
    forward: tuple
    feeding: float | None


def observations(folder, count):
    """Yield a complete frame keyed by selection name. Never infer absence from xyz."""
    path = folder / "animals.csv"
    with path.open() as stream:
        rows = csv.reader(stream)
        if next(rows, None) != FIELDS:
            raise ValueError(f"Bad animal header in {path}")
        for tick in range(count):
            frame = {}
            for _ in BODIES + PREY:
                row = next(rows, [])
                if len(row) != len(FIELDS) or row[0] != str(tick):
                    raise ValueError(f"Missing or invalid animal at {tick} in {path}")
                _, name, state, *data = row
                if name in frame or (name not in BODIES and name not in PREY):
                    raise ValueError(f"Unexpected animal {name} at {tick} in {path}")
                allowed = ("absent", "swimming", "held") if name in PREY else ("present",)
                allowed += ("unsampled",)
                size = {"absent": 0, "unsampled": 0, "held": 7}.get(state, 6)
                if state not in allowed or any(data[size:]):
                    raise ValueError(f"Unexpected state for {name} at {tick} in {path}")
                values = tuple(map(float, data[:size]))
                if not all(map(math.isfinite, values)) or (size == 7 and not 0 <= values[-1] <= 2):
                    raise ValueError(f"Invalid observation for {name} at {tick} in {path}")
                if name in PREY and size and abs(math.hypot(*values[3:6]) - 1.) > 1e-5:
                    raise ValueError(f"Invalid heading for {name} at {tick} in {path}")
                frame[name] = Observation(state, values[:3], values[3:6], values[6] if state == "held" else None)
            yield frame
        if next(rows, None) is not None:
            raise ValueError(f"Extra animals in {path}")


def legacy(folder, count):
    """Read archived pose-only captures. Only two prey positions survived."""
    path = folder / "pose.csv"
    with path.open() as stream:
        rows = csv.DictReader(stream)
        for tick in range(count):
            frame = {}
            for index in range(51):
                row = next(rows, {})
                if (row.get("tick"), row.get("id")) != (str(tick), str(index)):
                    raise ValueError(f"Unexpected pose at {tick}/{index} in {path}")
                if index < len(BODIES) or index == 50:
                    values = tuple(float(row[p + k]) for p in ("", "attitude_") for k in "xyz")
                    if not all(map(math.isfinite, values)):
                        raise ValueError(f"Invalid pose at {tick}/{index} in {path}")
                    if index == 50:
                        frame[PREY[0]] = Observation("unknown", values[:3], (), None)
                        frame[PREY[1]] = Observation("unknown", values[3:], (), None)
                    else:
                        frame[BODIES[index]] = Observation("present", values[:3], values[3:], None)
            yield frame
        if next(rows, None) is not None:
            raise ValueError(f"Extra poses in {path}")


def difference(a, b):
    return max(abs(u - v) for u, v in zip(a, b, strict=True))


def angle(a, b):
    # Pikaia heading uses two positions only 30 ms apart. Subtraction
    # magnifies rounding. Measure angular error between unit directions.
    chord = math.dist(a, b)
    opposite = math.hypot(*(u + v for u, v in zip(a, b)))
    return math.degrees(2 * math.atan2(chord, opposite))


def compare_animals(left, right, count):
    readers = [observations if (p / "animals.csv").exists() else legacy for p in (left, right)]
    limited = legacy in readers
    names = BODIES + (PREY[:2] if limited else PREY)
    peak = dict(position=0., attitude=0., prey=0., prey_angle_deg=0., feeding=0.)

    def measure(label, delta, limit=1e-5):
        if not delta <= limit:
            raise ValueError(f"{left} {tick} {name} {label} delta {delta}")
        peak[label] = max(peak[label], delta)

    streams = (read(folder, count) for read, folder in zip(readers, (left, right)))
    for tick, (a, b) in enumerate(zip(*streams, strict=True)):
        for name in names:
            x, y = a[name], b[name]
            if limited and "unsampled" in (x.state, y.state):
                continue
            if limited and name in PREY:
                # The old position of an absent animal was the origin.
                measure("prey", difference(x.position or (0.,)*3, y.position or (0.,)*3))
                continue
            if x.state != y.state:
                raise ValueError(f"{left} {tick} {name} state {x.state} vs {y.state}")
            if not x.position:
                continue
            if name in PREY:
                measure("prey", difference(x.position, y.position))
                measure("prey_angle_deg", angle(x.forward, y.forward), limit=0.01)
                if x.feeding is not None:
                    measure("feeding", abs(x.feeding - y.feeding))
            else:
                measure("position", difference(x.position, y.position))
                measure("attitude", difference(x.forward, y.forward))
    result = {key: float(f"{value:.6g}") for key, value in peak.items()}
    if limited:
        result.update(prey_angle_deg=None, feeding=None)
    return dict(prey_coverage="legacy-positions" if limited else "full", **result)
