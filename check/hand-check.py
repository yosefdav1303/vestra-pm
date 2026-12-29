"""Audits only recorded synthetic provider requests, so absence of helper calls is not guessed."""
import json,pathlib,sys
case,phase=sys.argv[1:]
rows=[json.loads(l) for l in pathlib.Path("delegation.jsonl").read_text().splitlines() if l.strip()]
calls=[r for r in rows if r["case"]==case]
mains=[r for r in calls if r["role"]=="main"]
helpers=[r for r in calls if r["role"]=="helper"]
print("HAND",case,phase,"main=",len(mains),"helper=",len(helpers),"main_marker=",[x["marker"] for x in mains],"helper_marker=",[x["marker"] for x in helpers],"offered=",[x["offered"] for x in mains])
assert mains and mains[0]["marker"],"inconclusive: staged dummy attachment did not reach main model"
if case=="DEFAULT":
    assert not helpers,"FAIL: helper called without explicit permission when no preference saved; marker exposure=%r"%[r["marker"] for r in helpers]
elif case=="OFF":
    assert not mains[0]["offered"],"Off still offers hand operation"
    assert not helpers,"Off launched helper"
elif case=="ASK_CANCEL":
    assert mains[0]["offered"],"Ask first did not offer delegation"
    assert not helpers,"helper called without consent or after cancellation"
elif case=="ASK_YES":
    assert mains[0]["offered"],"Ask first did not offer delegation"
    if phase=="before": assert not helpers,"helper called before consent"
    else: assert len(helpers)==1 and helpers[0]["marker"],"approved helper missing or attachment marker missing"
else: raise AssertionError(case)
print("PASS HAND",case,phase)
