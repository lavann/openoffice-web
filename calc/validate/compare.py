# Compares what OpenOffice sees in an original file and in the copy saved by the engine.
# Usage: compare.py original.json saved.json
import json
import sys

original = json.load(open(sys.argv[1]))
saved = json.load(open(sys.argv[2]))
before, after, recalculated = original["loaded"], saved["loaded"], saved["recalculated"]

format_diffs, content_diffs, result_diffs, cells, volatile = [], [], [], 0, 0
for sheet in sorted(set(before) | set(after)):
    a, b = before.get(sheet), after.get(sheet)
    if a is None or b is None:
        format_diffs.append(f"{sheet}: sheet {'added' if a is None else 'missing'}")
        continue
    # Random numbers and the current time change on every load, as do cells that use them.
    if any(k in c["f"].upper() for c in a["cells"].values() for k in ("RAND(", "NOW(")):
        volatile += 1
        continue
    for key, label in (("colw", "column width"), ("rowh", "row height")):
        for i, (x, y) in enumerate(zip(a[key], b[key])):
            if x != y:
                format_diffs.append(f"{sheet}: {label} {i + 1}: {x} -> {y}")
    for key in ("charts", "shapes", "notes", "protected", "print", "chartRanges", "names", "dbRanges"):
        if a.get(key) != b.get(key):
            format_diffs.append(f"{sheet}: {key} {a.get(key)} -> {b.get(key)}")
    for name in sorted(set(a["cells"]) | set(b["cells"])):
        cells += 1
        x, y = a["cells"].get(name), b["cells"].get(name)
        if x is None or y is None:
            content_diffs.append(f"{sheet}.{name}: {'(empty)' if x is None else x['s']!r} -> {'(empty)' if y is None else y['s']!r}")
            continue
        if x["p"] != y["p"]:
            changed = {k: (x["p"][k], y["p"][k]) for k in x["p"] if x["p"][k] != y["p"][k]}
            format_diffs.append(f"{sheet}.{name}: {changed}")
        if x["f"] != y["f"] or x["s"] != y["s"]:
            content_diffs.append(f"{sheet}.{name}: {x['s']!r} -> {y['s']!r}")
    # Does OpenOffice, calculating for itself, agree with the results the engine stored?
    again = recalculated[sheet]["cells"]
    for name, y in b["cells"].items():
        z = again.get(name)
        if z is None or z["s"] != y["s"]:
            result_diffs.append(f"{sheet}.{name}: stored {y['s']!r}, OpenOffice calculates {None if z is None else z['s']!r}")

print(f"{cells} cells in {len(after)} sheets seen by OpenOffice" + (f" ({volatile} sheets with random or time values skipped)" if volatile else ""))
print(f"formatting differences: {len(format_diffs)}")
for d in format_diffs[:12]:
    print("   ", d)
print(f"content changes: {len(content_diffs)}")
for d in content_diffs[:12]:
    print("   ", d)
print(f"stored results OpenOffice disagrees with: {len(result_diffs)}")
for d in result_diffs[:12]:
    print("   ", d)

# Optional: the same edits made by OpenOffice itself. Does the engine's file match it?
if len(sys.argv) > 3:
    reference = json.load(open(sys.argv[3]))["loaded"]
    diffs = []
    for sheet in sorted(set(reference) | set(after)):
        a, b = reference.get(sheet), after.get(sheet)
        if a is None or b is None:
            diffs.append(f"{sheet}: sheet {'added' if a is None else 'missing'}")
            continue
        if any(k in c["f"].upper() for c in a["cells"].values() for k in ("RAND(", "NOW(")):
            continue
        for key, label in (("colw", "column width"), ("rowh", "row height")):
            for i, (x, y) in enumerate(zip(a[key], b[key])):
                if x != y:
                    diffs.append(f"{sheet}: {label} {i + 1}: OpenOffice {x}, engine {y}")
        for key in ("print", "chartRanges", "names", "dbRanges"):
            if a.get(key) != b.get(key):
                diffs.append(f"{sheet}: {key}: OpenOffice {a.get(key)}, engine {b.get(key)}")
        for name in sorted(set(a["cells"]) | set(b["cells"])):
            x, y = a["cells"].get(name), b["cells"].get(name)
            if x is None or y is None:
                diffs.append(f"{sheet}.{name}: OpenOffice {'(empty)' if x is None else x['s']!r}, engine {'(empty)' if y is None else y['s']!r}")
            elif x["f"] != y["f"] or x["s"] != y["s"]:
                diffs.append(f"{sheet}.{name}: OpenOffice {x['s']!r} ({x['f']}), engine {y['s']!r} ({y['f']})")
            elif x["p"] != y["p"]:
                changed = {k: (x["p"][k], y["p"][k]) for k in x["p"] if x["p"][k] != y["p"][k]}
                diffs.append(f"{sheet}.{name}: format, OpenOffice then engine: {changed}")
    print(f"differences from OpenOffice making the same edits itself: {len(diffs)}")
    for d in diffs[:12]:
        print("   ", d)
