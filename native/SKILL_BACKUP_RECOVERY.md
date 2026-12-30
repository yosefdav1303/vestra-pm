# Managed skill backup recovery (M1-1)

Settings > Backup & restore keeps the SQLite history, approval status, owner,
active version, paused state, and all previous approved managed skill snapshots.
For a newly created Workspace copy, Back up & export, Restore point, or selected
backup file, the native app additionally reconstructs **only** the exact approved
active canonical SKILL.md from that destination's database. The approved raw,
version row, owner, current digest and file digest must agree. It reuses the
normal managed skill validator and no-clobber publisher. A sensitive metadata declaration
is reconstructed only when the exact committed version, consumed permission receipt,
original approved base, raw digest and unchanged procedure body all agree; this metadata
never authorizes an external action. Paused skills keep
their files but remain paused; inactive skills keep history without a new
active file. A direct edit not yet approved is not reconstructed.

The original workspace is never used as a recovery destination. The app
captures preexisting names before the action, verifies the returned fresh
workspace and its database, never traverses or bulk-copies the bots directory,
and never overwrites existing unknown files. The core writes a durable fresh-root
marker before creating the copied database. Native Main and Notch refuse to open
an incomplete or unverifiable new workspace. The native restore finalizer checks
that exact fresh marker, archives copied live authorization records (pending
publication/rollback claims, unconsumed permission decisions, reviewer config,
active retest failures, pending review candidates and notices) in the destination
SQLite audit table, disables the copied reviewer consent and advances its epoch,
and marks unconsumed copied authority stale. Committed history, approved/paused
pointers, raw snapshots, consumed receipts, actual observations and budget are
preserved. Existing same-root recovery semantics are unchanged. A new eligible
review needs fresh explicit consent; no historical pending review, rollback or
permission action is replayed. The marker is cleared only after the safe
transaction and canonical recovery result. Missing or conflicting metadata and
invalid/unknown local bytes are reported with unresolved bot/skill IDs; valid
siblings can still be recovered, with the number of copied authorization records
held for fresh review shown. No external model or connector is invoked. Standalone SQLite *export* remains database-only;
when restored, approved canonical files can be reconstructed from the DB.

Snapshot attachments are now preflighted against the snapshot's exact managed
file_assets paths and existing checksum manifest (older manifests without
checksums still require the exact regular file set). Unexpected paths, aliases,
symlinks, Windows junction/reparse points, missing recorded attachments, and
checksum substitutions fail before creating a restore destination. A selected
snapshot database uses the same gate; portable workspace restore only copies
its own recorded available assets and supported assistant history filenames.
A concurrent change after preflight is reported as an incomplete new restore,
not an accepted substitute; existing files are never overwritten. Ordinary
SQLite-only backups intentionally do not include attachment files.

This scope preserves managed, previously approved canonical versions. It does
not copy arbitrary imported skill folders, scripts, companion directories,
unapproved edits or unknown local files. Historical backups are not signed
authenticity proofs; the normal host permission and validation gates still apply.

## Exact post-use safety

Performance rollback is restricted to the previous approved version of a reviewed
active skill. The evidence fingerprint binds the twenty latest applicable verified
observations (ten on each version), exact approved raw and actual route, body and
activation receipt. Unknown/mixed-route, changed or forged evidence cannot switch
a skill. Independent active retest failures have a separate exact durable receipt.
A new-root fork holds these copied claims; normal same-root journal recovery remains
able to finish a genuine verified rollback once. Routine-source notices retain
an exact saved version until dismissal even when independent review completes
quickly, and distinguish currently active from historical approved versions.

Automatic evidence is intentionally narrow: supported exact formatting properties
and explicit declarations only. Unknown broad semantic behavior remains unverified
rather than receiving automatic approval. QA uses isolated synthetic providers and
fixtures; live paid reviewer accounts are not part of automated tests.
