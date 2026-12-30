# Managed skill backup recovery (M1-1)

Settings > Backup & restore keeps the SQLite history, approval status, owner,
active version, paused state, and all previous approved managed skill snapshots.
For a newly created Workspace copy, Back up & export, Restore point, or selected
backup file, the native app additionally reconstructs **only** the exact approved
active canonical SKILL.md from that destination's database. The approved raw,
version row, owner, current digest and file digest must agree. It reuses the
normal managed skill validator and no-clobber publisher. Paused skills keep
their files but remain paused; inactive skills keep history without a new
active file. A direct edit not yet approved is not reconstructed.

The original workspace is never used as a recovery destination. The app
captures preexisting names before the action, verifies the returned fresh
workspace and its database, never traverses or bulk-copies the bots directory,
and never overwrites existing unknown files. Pending journals, missing or
conflicting metadata, and invalid skill bytes are not replayed or guessed:
the user sees the new root and unresolved bot/skill IDs instead of a success
claim. Approved valid siblings can be recovered separately. No external model
or connector is invoked. Standalone SQLite *export* remains database-only;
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
