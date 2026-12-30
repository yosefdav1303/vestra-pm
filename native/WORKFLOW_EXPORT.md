# Bounded local Canvas workflow text exports

This dependent M2 draft combines the exact Tasks/Make date fix #436
(02a0379618a8d3b13312fbb496f9ad004e8e58e3), actual manual Canvas Note/Notch
workflow #435 (d2562a7fb238130da1fa7ad4a724663e5e40ba1e), and M1 private
history isolation #426 (bdd4dbf3068731a16c79c3e74d727a27952e15d9)
through ordinary two-parent commits. No default-branch merge.

Supported: the exact current workflow output text as an editable Word DOCX
or UTF-8 Markdown local file. A live run must already have its exact
approved bot, skill version, model route and current input. The Notch
review shows exact title/body, fixed managed destination, source SHA256,
and expected file SHA256. Fresh explicit physical Accept is required.
No arbitrary filename, implicit model order, existing chat history, or
queued affirmation authorizes publication. PPTX, Excel, arbitrary
diagram conversion, external sends and unrestricted filesystem access are
not implemented here.

A durable Publishing claim is written before touching the filesystem.
The destination is workspace Exports with an exact host-generated
run/node filename, no overwrite; the verified folder/file identity is
held and bytes hashed. Completion and the typed native.make.v1 Workflow
receipt are one SQLite transaction. If file publication succeeds but
completion cannot be committed, the run remains interrupted/unknown;
the possible orphan is held, not replayed or deleted. This is deliberate
fail-closed behavior, not a filesystem/SQLite atomicity guarantee.
Restarts, rejection, stale scope, failed verification and Stop before
publication deny the action. Once actually committed, Stop cannot
unwrite the file.

The gallery shows the exact historical run/node source and output hash,
never fabricates a Chat turn or selects the latest run by name. Source
opening validates the physical current root, live persisted receipt,
file identity and bytes; a copied/restored root or tampered file does
not silently become the original. Existing Chat receipts remain
compatible, including old numeric chat/turn fields. Exact gallery
removal leaves workflow history and the other output intact.

The local Word writer preserves approved text with the existing DOCX
renderer; it is not a general spreadsheet/PPTX/complex formatting
engine or a financial correctness claim. Installed Windows and combined
privacy regression must pass on the exact final candidate separately.
