# Compare two formant CSV dumps frame by frame.
import sys, csv, math
def load(p):
    with open(p) as fh:
        return list(csv.DictReader(fh))
a, b = load(sys.argv[1]), load(sys.argv[2])
assert len(a) == len(b), f"frame count {len(a)} vs {len(b)}"
maxn = sum(1 for k in a[0] if k.startswith("F"))
nmis = 0; worst = {"time": 0, "F": 0, "B": 0, "I": 0}
for ra, rb in zip(a, b):
    worst["time"] = max(worst["time"], abs(float(ra["time"]) - float(rb["time"])))
    ia, ib = float(ra["intensity"]), float(rb["intensity"])
    if ia and ib: worst["I"] = max(worst["I"], abs(ia - ib) / max(abs(ia), abs(ib)))
    if ra["n"] != rb["n"]:
        nmis += 1; continue
    for k in range(1, int(ra["n"]) + 1):
        worst["F"] = max(worst["F"], abs(float(ra[f"F{k}"]) - float(rb[f"F{k}"])))
        worst["B"] = max(worst["B"], abs(float(ra[f"B{k}"]) - float(rb[f"B{k}"])))
print(f"frames={len(a)} count_mismatch={nmis} max|dt|={worst['time']:.2e}s "
      f"max|dF|={worst['F']:.3e}Hz max|dB|={worst['B']:.3e}Hz max_rel_dI={worst['I']:.2e}")
