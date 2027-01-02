import csv
from collections import Counter
from pathlib import Path

DATA = Path(__file__).parent.parent / "data/latency.csv"
STEP = 20  # ms
WIDTH = 24


def buckets(path: Path) -> Counter[int]:
    with path.open() as file:
        rows = csv.DictReader(file)
        return Counter(
            int(float(r["ms"]) // STEP) for r in rows
        )


def plot(count: Counter[int]) -> None:
    top = max(count.values())
    for i in range(max(count) + 1):
        bar = "█" * round(count[i] / top * WIDTH)
        print(f"{i * STEP:>4} ms \033[35m{bar}\033[0m")


if __name__ == "__main__":
    plot(buckets(DATA))
