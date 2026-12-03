# Compare two pitch CSV dumps frame by frame.
import sys, csv
a = list(csv.DictReader(open(sys.argv[1]))); b = list(csv.DictReader(open(sys.argv[2])))
assert len(a) == len(b), f"frame count {len(a)} vs {len(b)}"
vmis = 0; worst = 0.0; dt = 0.0; nv = 0
for ra, rb in zip(a, b):
    dt = max(dt, abs(float(ra["time"]) - float(rb["time"])))
    if (ra["f0"] == "") != (rb["f0"] == ""):
        vmis += 1; continue
    if ra["f0"]:
        nv += 1; worst = max(worst, abs(float(ra["f0"]) - float(rb["f0"])))
print(f"frames={len(a)} voiced={nv} voicing_mismatch={vmis} max|dt|={dt:.2e}s max|dF0|={worst:.3e}Hz")
