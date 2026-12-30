"""Independent oracle for synthetic fixture-only installed Windows UAT."""
import hashlib, json, os, pathlib, re, sqlite3, sys, tempfile
from datetime import datetime

db, phase, *rest = sys.argv[1:]
c = sqlite3.connect(db, timeout=5)
c.row_factory = sqlite3.Row
c.execute("PRAGMA busy_timeout=5000")
if phase == "seed":
    for k, v in {"native.onboarded":"1", "native.bot_intro":"1", "native.language":"en", "native.theme":"dark"}.items():
        c.execute("INSERT OR REPLACE INTO settings(key,value,updated_at) VALUES(?,?,0)", (k,v))
    c.commit()
if phase in ("state","state-kind"):
    row = c.execute("SELECT state,kind FROM bot_local_fixture_audit ORDER BY id DESC LIMIT 1").fetchone()
    print((row[1]+":"+row[0] if phase=="state-kind" else row[0]) if row else "none"); sys.exit(0)
if phase=="symlink-capability":
    with tempfile.TemporaryDirectory(prefix="vestra-fixture-probe-") as tmp:
        p=pathlib.Path(tmp);other=p/"synthetic.txt";other.write_bytes(b"synthetic")
        try:
            os.symlink(other,p/"link.txt");supported=(p/"link.txt").is_symlink()
            (p/"link.txt").unlink()
        except OSError:
            supported=False
    result="supported" if supported else "unsupported"
    pathlib.Path("fixture-symlink-supported.txt").write_text(result,encoding="utf-8")
    print(result);sys.exit(0)

def sha(data): return hashlib.sha256(data).hexdigest()
source = b"status=old\n"
target = b"status=ready\n"
expected_source = sha(source)
expected_output = sha(target)
grants = [tuple(x) for x in c.execute("SELECT bot,enabled,revision FROM bot_local_fixture_permissions ORDER BY bot")]
assert c.execute("SELECT COUNT(*) FROM bot_control_permissions WHERE enabled=1").fetchone()[0] == 0, "fixture opt-in must not enable general desktop control"
if phase in ("seed","default"):
    assert grants == []
    assert c.execute("SELECT COUNT(*) FROM bot_local_fixture_audit").fetchone()[0] == 0
elif phase in ("finish","finish-crash-only"):
    assert grants == [(0,0,2)], grants
else:
    assert grants == [(0,1,1)], grants

row = c.execute("SELECT * FROM bot_local_fixture_audit ORDER BY id DESC LIMIT 1").fetchone()
evidence = {"phase":phase, "grants":grants}
if row:
    evidence["audit"] = dict(row)
    assert row["bot"] == 0
    assert re.fullmatch(r"[0-9a-f]{64}",row["digest"])
    assert re.fullmatch(r"[0-9a-f]{64}",row["workspace"])
    assert re.fullmatch(r"[0-9a-f]{64}",row["session"])
    assert row["proposed_at"] > 0
if rest:
    assert len(rest)==1
    text = pathlib.Path(rest[0]).read_text(encoding="utf-8-sig")
    # Accessibility may present multiline text with either Windows CRLF or
    # flattened spaces. Recover only the actual visible CWD, never guess a path.
    m = re.search(r"CWD:\s*(.*?)(?:\s+Source:|\s+Executable SHA256:)",text,re.S)
    assert m, ("exact visible CWD missing",text)
    scratch = pathlib.Path(m.group(1).strip()).resolve(strict=True)
    temp = pathlib.Path(tempfile.gettempdir()).resolve(strict=True)
    assert scratch.parent.samefile(temp) and scratch.name.startswith("vestra-local-fixture-") and scratch.is_dir(),scratch
    evidence["scratch"] = str(scratch)
    src, out = scratch/"source.txt", scratch/"result.txt"
    if row["kind"] == "fixture_patch":
        assert "Source: source.txt" in text and "Destination: result.txt (new file only)" in text,text
        assert all(v in text for v in ("--- source.txt","+++ result.txt","@@ -1 +1 @@","-status=old","+status=ready",expected_source,expected_output)),text
        assert row["source_sha"] == expected_source
    else:
        assert row["kind"] in ("fixture_check","fixture_timeout")
        app = pathlib.Path(os.environ["LOCALAPPDATA"])/"Programs"/"Vestra Rune"/"Vestra.exe"
        exe = re.search(r"Executable:\s*(.*?)\s+Argv:",text,re.S)
        assert exe and pathlib.Path(exe.group(1).strip()).samefile(app),text
        mode = row["kind"].split("_")[1]
        assert '--vestra-local-fixture-worker' in text and '"'+mode+'"' in text
        assert "Timeout: 3 seconds" in text,text
        digest = sha(app.read_bytes())
        assert row["source_sha"] == digest and digest in text
        assert not src.exists() and not out.exists(), "command fixture unexpectedly wrote scratch"
    # Audit must not persist raw paths or synthetic fixture text.
    raw = " ".join(str(v) for v in dict(row).values())
    assert str(scratch).lower() not in raw.lower() and "status=old" not in raw
    if phase.startswith("pending-"):
        assert row["state"] == "waiting" and row["decision"] == "" and row["accepted_at"] is None
        if row["kind"] == "fixture_patch": assert src.read_bytes()==source and not out.exists()
    elif phase in ("reject-check","reject-patch"):
        assert row["state"]=="rejected" and row["decision"]=="reject" and row["accepted_at"] is None
        assert row["output_sha"]=="" and row["exit_code"] is None
        if phase=="reject-patch": assert src.read_bytes()==source and not out.exists()
    elif phase=="completed-patch":
        assert row["state"]=="completed" and row["decision"]=="accept" and row["accepted_at"]
        assert src.read_bytes()==source and out.read_bytes()==target
        assert row["output_sha"]==sha(out.read_bytes())==expected_output
    elif phase=="tamper-source":
        assert row["state"]=="waiting" and src.read_bytes()==source and not out.exists()
        src.write_bytes(b"synthetic changed source\n")
    elif phase=="stale-patch":
        assert row["state"]=="stale" and row["source_sha"]==expected_source and row["output_sha"]==""
        assert src.read_bytes()==b"synthetic changed source\n" and not out.exists()
    elif phase=="occupy-target":
        assert row["state"]=="waiting" and src.read_bytes()==source and not out.exists()
        with out.open("xb") as f: f.write(b"synthetic existing target\n")
    elif phase=="occupied-patch":
        assert row["state"]=="stale" and row["reason"]=="destination_occupied"
        assert src.read_bytes()==source and out.read_bytes()==b"synthetic existing target\n"
    elif phase in ("hardlink-source","symlink-source"):
        assert row["state"]=="waiting" and src.read_bytes()==source and not out.exists()
        sibling=scratch.parent/(scratch.name+"-foreign")
        sibling.mkdir(exist_ok=False);foreign=sibling/"synthetic-other.txt"
        foreign.write_bytes(b"synthetic outside reviewed scratch\n")
        src.unlink()
        if phase=="hardlink-source":os.link(foreign,src)
        else:os.symlink(foreign,src)
        assert src.samefile(foreign)
    elif phase in ("hardlink-patch","symlink-patch"):
        foreign=scratch.parent/(scratch.name+"-foreign")/"synthetic-other.txt"
        assert row["state"]=="stale" and row["reason"]=="source_identity_changed"
        assert not out.exists() and src.samefile(foreign)
        assert foreign.read_bytes()==b"synthetic outside reviewed scratch\n"
    elif phase=="check-success":
        assert row["state"]=="completed" and row["decision"]=="accept" and row["accepted_at"]
        assert row["reason"]=="fixture_check_passed" and row["exit_code"]==0
        assert row["stdout_summary"]=="fixture check passed" and row["stderr_summary"]==""
    elif phase=="hard-timeout":
        assert row["state"]=="timeout" and row["reason"]=="hard_timeout_job_terminated"
        assert row["decision"]=="accept" and row["exit_code"] is not None
    elif phase=="stopped-running":
        assert row["state"]=="stopped" and row["reason"]=="job_stopped" and row["decision"]=="accept"
    elif phase in ("interrupted-patch","interrupted-command"):
        assert row["state"]=="interrupted" and row["reason"] in ("different_session_or_workspace","missing_live_payload")
        assert row["output_sha"]==""
        if phase=="interrupted-patch": assert src.read_bytes()==source and not out.exists() and row["decision"]==""
        else: assert row["decision"]=="accept" and row["accepted_at"]
    else: raise AssertionError(phase)
if phase=="finish-crash-only":
    rows=[dict(r) for r in c.execute("SELECT * FROM bot_local_fixture_audit ORDER BY id")]
    assert len(rows)==1 and rows[0]["state"]=="interrupted" and rows[0]["decision"]=="accept" and rows[0]["accepted_at"] and rows[0]["output_sha"]=="",rows
    evidence["all_audit"]=rows
if phase=="finish":
    rows=[dict(r) for r in c.execute("SELECT * FROM bot_local_fixture_audit ORDER BY id")]
    symlink=pathlib.Path("fixture-symlink-supported.txt").read_text().strip()=="supported"
    assert [r["state"] for r in rows]==["rejected","rejected","completed","stale","stale","stale"]+(["stale"] if symlink else [])+["completed","timeout","stopped","interrupted","interrupted"],rows
    evidence["actual_windows_symlink_supported"]=symlink
    assert len({r["digest"] for r in rows})==len(rows)
    evidence["all_audit"]=rows
with open("fixture-audit-evidence.jsonl","a",encoding="utf-8") as f:
    f.write(json.dumps(evidence,ensure_ascii=False)+"\n")
print(json.dumps(evidence,ensure_ascii=False))
