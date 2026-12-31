# #373 — local fixture command/patch approval foundation

This is an isolated prerequisite, **not** general local command execution or a
project patcher. The product's proposed PowerShell/build/test allowlist is not
defined or enabled here. #311/#312/#313 and a separately reviewed user/project
allowlist remain release prerequisites; no model/ACP/connector/queue tool is
registered. No arbitrary executable, shell, chaining, download, elevation,
network request, user-selected file or user desktop input is accepted.

## What the host actually permits

On ordinary Windows desktop builds only (never Store), an eligible non-project
bot can opt into its **independent, default-OFF** Local fixture execution Beta
setting. This grants only three profile buttons, not a general command permission.
A separate, fresh physical Notch Accept is mandatory for every exact proposal.
The control permission and fixture permission are independent.

- **Fixture check**: only the same installed Windows app's tiny static worker
  branch. Exact absolute executable, literal two arguments, private synthetic
  scratch CWD, startup-pinned binary identity/SHA256 and timeout are displayed.
  The actual worker accepts only the fixed check or timeout modes and a fixed
  stdin handshake; it never reads user files, network, environment secrets or
  spawns children. The parent clears inherited environment, uses no shell,
  re-pins the installed executable by identity/hash, and refuses to release
  the handshake unless a Windows kill-on-close Job with no breakaway is assigned.
  The check emits fixed text; timeout sleeps in the same harmless worker and
  must be terminated by the Job after three seconds. Success/timeout requires a confirmed child exit and zero active processes in the Job; ambiguous termination is recorded uncertain. Failure to establish the
  Job or verify identity fails closed. Process launch itself is a Windows API
  operation; the three-second deadline bounds the released worker, not installer
  or OS startup. No general arbitrary process-tree/sandbox certification.
- **Fixture patch**: fixed known synthetic `source.txt` bytes are prepared in a
  new direct-child OS temporary directory (not the user's project or workspace).
  The exact target is a **new** `result.txt`, complete unified diff, source
  SHA256 and expected result SHA256 displayed. Original source is never overwritten. After acceptance,
  pin the scratch and source identity, reject links/reparse points/hardlinks,
  verify exact original bytes, create a same-directory temporary output,
  flush and persist-no-clobber, then verify actual result hash. Occupied or
  stale target refuses. No user-supplied paths or arbitrary diff parsing.
  Synthetic baseline setup precedes the card; Reject leaves that baseline
  unchanged and no target is created. Scratch is retained for inspection, not
  recursively deleted after an uncertain external path replacement.

Physical Reject consumes the review without spawn/publication. Ordinary user
text, queued yes, model-generated content and another bot cannot call it.
Permission revision, originating bot, canonical workspace, random process
session, exact proposal digest, a monotonic 30-second review deadline and
shared Emergency Stop epoch all bind the in-memory review. SQLite first claims
the exact durable row once, then invokes the worker outside the transaction.
A completed irreversible output cannot be recalled by Stop. Stop/permission
change cancels a live worker; pre-publication patch cancellation checks are
performed before the final no-clobber publish. The commit boundary is explicit.

## Receipt and interruption

Separate local privacy-preserving audit stores timestamp, bot, fixed synthetic
action kind (static argv/diff identified by that kind), exact opaque review
digest, source and actual output digest, decision/Accept timestamp, state,
exit code and fixed redacted stdout/stderr summaries. Raw absolute local paths,
user data, arbitrary command output, credential material and source text are
not persisted. Exact full preview is ephemeral. Audit rows are never treated
as permission to retry. Restart or copied workspace terminally interrupts
waiting/claimed rows without reconstructing their payload or rerunning work.
If app/filesystem/DB failure occurs after an irreversible publish, the scratch
can contain an orphan; no replay or false completed receipt is permitted.

## Validation boundaries

Native local tests cover real synthetic file output, original unchanged,
reject/stale/occupied/duplicate, Stop/revoke, simulated missing live payload
restart, root and digest mismatch, hardlink/symlink negatives. Actual Windows
installed QA must separately prove physical Notch, static child success/timeout,
no surviving worker, exact review/receipt and actual restart. A synthetic
fixture cannot demonstrate arbitrary PowerShell, production code/test invocation,
user workspace editing, general process sandboxing or full #373.
