#!/usr/bin/env python3
"""The table of tools/water-sweep.sh: GPU ms of the water for each setting.

Reads DIR/settings.txt and the logs DIR/<setting>-<repeat>-{off,on}.log.
Each number is a run with the setting, less the run without water just
before it. `--self-test` checks the arithmetic on made logs.
"""
import pathlib
import re
import sys
import tempfile

SEED = re.compile(r"^#### Seed (\d+)")
UNKNOWN = re.compile(r"unknown option (\S+)")
SHORT = {
    "the largest lake": "lake",
    "a river with rapids": "river",
    "the tallest fall": "tallest fall",
    "the widest fall": "widest fall",
}


def read_log(path):
    """Gives {(seed, view): GPU ms} and the list of the faults of a log."""
    values, faults, seed, column = {}, [], None, None
    if not path.exists():
        return values, [f"{path.name}: there is no log"]
    for line in path.read_text(errors="replace").splitlines():
        if m := SEED.match(line):
            seed = int(m.group(1))
        elif m := UNKNOWN.search(line):
            faults.append(f"{path.name}: the game does not know {m.group(1)}")
        elif line.startswith("This run had no window"):
            faults.append(f"{path.name}: no window, so the times are not valid")
        elif line.startswith("|") and seed is not None:
            cells = [c.strip() for c in line.strip().strip("|").split("|")]
            if "render gpu ms" in cells:
                column = cells.index("render gpu ms")
            elif column is not None and len(cells) > column:
                view = SHORT.get(cells[0].split(":")[0])
                if view:
                    values[(seed, view)] = float(cells[column])
    if not values:
        faults.append(f"{path.name}: no result (the run stopped before the end)")
    return values, faults


def mean(xs):
    return sum(xs) / len(xs)


def make_table(folder):
    settings = (folder / "settings.txt").read_text().splitlines()
    views = list(SHORT.values())
    rows, faults, off_all = [], [], []
    for i, name in enumerate(settings, 1):
        repeats = sorted(
            {int(p.name.split("-")[1]) for p in folder.glob(f"{i}-*-on.log")}
        )
        costs = []
        for r in repeats:
            off, f1 = read_log(folder / f"{i}-{r}-off.log")
            on, f2 = read_log(folder / f"{i}-{r}-on.log")
            faults += f1 + f2
            cost = {k: on[k] - off[k] for k in on if k in off}
            off_all += off.values()
            if cost:
                costs.append(cost)
        if not costs:
            rows.append(f"| `{name}` |" + " – |" * (len(views) + 2) + " 0 |")
            continue
        cells = []
        for v in views:
            xs = [x for c in costs for (_, view), x in c.items() if view == v]
            cells.append(f"{mean(xs):.2f}" if xs else "–")
        # The average of each repeat shows how much two runs differ.
        each = [mean(list(c.values())) for c in costs]
        rows.append(
            f"| `{name}` | "
            + " | ".join(cells)
            + f" | **{mean(each):.2f}** | {min(each):.2f} to {max(each):.2f} | {len(each)} |"
        )
    out = ["# Water sweep: GPU ms of the water", ""]
    out.append(
        "Each number is the run with the setting, less the run without water "
        "just before it. It is the average of the seeds and the repeats."
    )
    if off_all:
        out.append(f"The views without water cost {mean(off_all):.1f} ms on average.")
    out += ["", "| Setting | " + " | ".join(views) + " | all views | one repeat | repeats |"]
    out.append("|" + "---|" * (len(views) + 4))
    out += rows
    if faults:
        out += ["", "**Faults of the runs:**", ""] + [f"- {f}" for f in dict.fromkeys(faults)]
    return "\n".join(out)


def self_test():
    head = "| view | frames | render cpu ms | render gpu ms |\n|---|---|---|---|\n"

    def log(lake, river):
        return "".join(
            f"#### Seed {s}, view distance 768 m\n\n{head}"
            f"| the largest lake: lake #1 (x) | 9 | 0.0 | {lake + d:.1f} |\n"
            f"| a river with rapids: river #2 (y) | 9 | 0.0 | {river + d:.1f} |\n"
            f"| **all** | 18 | 0.0 | 99.0 |\n\n"
            for s, d in ((1, 0.0), (7, 2.0))
        )

    with tempfile.TemporaryDirectory() as d:
        folder = pathlib.Path(d)
        (folder / "settings.txt").write_text("default\nripple_layers=1\nbad=1\n")
        for r, extra in ((1, 0.0), (2, 0.4)):
            (folder / f"1-{r}-off.log").write_text(log(15.0, 12.0))
            (folder / f"1-{r}-on.log").write_text(log(18.0 + extra, 13.0 + extra))
        (folder / "2-1-off.log").write_text(log(15.0, 12.0))
        (folder / "2-1-on.log").write_text("the game crashed\n")
        (folder / "3-1-off.log").write_text(log(15.0, 12.0))
        (folder / "3-1-on.log").write_text(
            "BfWater: unknown option --bf-water-bad\n" + log(15.0, 12.0)
        )
        text = make_table(folder)
    for want in (
        "| `default` | 3.20 | 1.20 | – | – | **2.20** | 2.00 to 2.40 | 2 |",
        "| `ripple_layers=1` | – | – | – | – | – | – | 0 |",
        "| `bad=1` | 0.00 | 0.00 | – | – | **0.00** | 0.00 to 0.00 | 1 |",
        "- 2-1-on.log: no result (the run stopped before the end)",
        "- 3-1-on.log: the game does not know --bf-water-bad",
        "The views without water cost 14.5 ms on average.",
    ):
        assert want in text, f"missing: {want}\n{text}"
    print("water_sweep_table.py: the self-test passes")


if __name__ == "__main__":
    if sys.argv[1:] == ["--self-test"]:
        self_test()
    elif len(sys.argv) == 2:
        print(make_table(pathlib.Path(sys.argv[1])))
    else:
        sys.exit(__doc__)
