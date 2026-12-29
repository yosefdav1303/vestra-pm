import json, sys
a, b = (json.load(open(p)) for p in sys.argv[1:3])
bad = 0
for key in a:
    same = a[key] == b[key]
    if key == "chats": same = [c["turns"] for c in a[key]["chats"]] == [c["turns"] for c in b[key]["chats"]] and a[key]["folders"] == b[key]["folders"]
    if key == "settings": same = set(a[key]) <= set(b[key])
    print(key, "same" if same else "DIFFERENT", len(a[key]) if hasattr(a[key], "__len__") else a[key])
    if not same: bad = 1; print(" before", str(a[key])[:1500]); print(" after ", str(b[key])[:1500])
sys.exit(bad)
