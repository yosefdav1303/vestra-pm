# Local Bot group chat — bounded M2 #314 candidate

This is an isolated group route, not the ordinary chat or the existing coordinator.
Do not release before the final M1 privacy integration and exact M2 QA.

## Existing #302/#303 dependency audit (frozen #425)
* Existing `bot_turn/hand.rs` offers coordinator collaboration from Vestra only,
  defaults to Ask, shows an exact recipient/task/source consent card for protected
  context, and combines helper answers. Helpers are read-only and do not recurse.
  The existing three-branch limit is not a three-hop chain. Prior helpers match
  names by first match, not stable mention IDs; project intersection is not a
  complete #302 H07 proof. Existing helper transfer copies some sender context.
* Therefore neither #302 H01–H10 nor #303 L01–L07 is claimed complete from
  source existence. #426 M1 privacy safeguards remain independently required.
  This candidate never calls the legacy helper/brief/ordinary memory mechanism.

## Supported bounded group
* From the actual Bot rail, choose 2–4 existing stable Bot IDs. The first chosen
  member leads when an input has no mention. `@#ID` is exact; exact unique
  displayed name is also accepted; ambiguous or unknown mentions do not call a
  provider. Member names and IDs are disclosed to the selected model as group
  membership metadata, not unrelated profile/model-route data.
* Every message is an independent, explicitly supplied current text to exactly
  one member and its own current approved role and matching approved skill.
  No ordinary conversation, old group replies, memory facts, attachment, note,
  task, file, web tool, or other Bot role/model route is implicitly supplied.
  Group responses are visible text, never executed as ordinary Vestra orders.
  The dependent C06 slice allows only a single exact terminal typed `group-workspace`
  creation proposal: `{"kind":"create_task","title":"..."}` or
  `{"kind":"create_note","title":"...","body":"..."}`. No model-selected
  destination, updates, deletes, sends, arbitrary commands, or external effects.
  Only a fresh actual group Accept button can create the exact displayed item.
  Typed yes, queued text, a prior handoff Accept, or model instructions cannot
  authorize a workspace creation. The host displays source member/model, title,
  full note body (scrollable) and stable destination before creating anything.
* The target is a single exact common project from every actual chain member,
  or Personal Inbox only when all are active, unrestricted and Workspace-enabled.
  Conflicting, missing or archived projects and Workspace Off/unknown flags fail
  closed. Current dispatch-bound routes, role, matching approved skill, source
  task, live persisted profile, permission, project identity and room prior
  bytes are checked; no historical context is added to the model. Changes or
  stale cards require a new request. A task/note insert and exact accepted
  receipt are committed in the same SQLite transaction, with no second write
  on restart or duplicate callback. Task/Note records are actual workspace
  items; group provenance remains the group job receipt, not an invented
  ordinary chat deed. #363's optional cross-surface source link needs an
  explicit typed group-origin adapter during integration. New bound proposals
  record a hash of the canonical workspace/actual SQLite path plus physical
  filesystem identifiers (not the raw paths) and a stable logical room ID.
  The exact accepted item receipt adds its identifier, creation time and accepted
  timestamp to the action fingerprint. Current physical root/DB pin is checked
  at offer and again inside the atomic Accept. A copied/moved/replaced database
  cannot link the historical receipt or replay the pending action. Legacy unbound
  receipts remain unchanged readable audit, never backfilled; a legacy room
  gets an identity only when a genuinely new action is offered. Read-only
  typed Task origin lookup verifies exact root, room, job, receipt and live
  stable item/project identity, never returns raw chat or profile content. Reject, Stop and interrupted pending cards
  retain the audit proposal but confer no future authority.
* The model can place one exact `group-handoff` JSON proposal at the end. The
  host displays the exact task, recipient, captured model, and explicit Accept /
  Reject. Nothing is forwarded without the fresh approval. The receiver sees
  only that approved task. Exact current profile/skill/model/API endpoint/key
  fingerprint is rechecked at approval and dispatch, no key persisted.
* The hard chain cap is three actual handoffs (four distinct Bot participants).
  A loop/unknown recipient is rejected; at the cap, only a fresh visible
  Continue authorization starts a new chain. A group's pending proposal does
  not silently dispatch queued work. At most one group API request runs at once.
* Pending/running tasks, stable membership, raw replies, displayed replies,
  source job links, proposals and decisions are persisted locally (strict schema
  + transactional exact prior-value check). A restart holds queued/running
  tasks, and marks unconsumed workspace approvals interrupted; it never replays them. No automatic retry. History is not deleted or
  truncated to make room; bounded queue/storage refuses additional requests.
  A deleted Bot ID becomes unavailable, never remapped to another Bot.
* Pause holds the queue, Stop terminates the isolated actual request child in
  the packaged app, closes its socket, stops pending work and suppresses late
  results. Provider computation/billing after receipt cannot be guaranteed
  reversible. The installed test must prove client disconnection ≤1s, not infer
  it from UI. Child receives only bounded route credential and exact text through
  inherited stdin; no key argv/file/log, workspace/keyring/tools or app startup.
  Direct configured API/local routes only; subscription/ACP account agents
  lack independently bound group transport/cancellation and are visibly refused.
  Redirects are disabled for this exact group endpoint. Windows uses a mandatory kill-on-close Job Object before sending stdin (binding failure stops the child without a model call); Linux uses a parent-death signal. This keeps the group model child from surviving a forced Windows Main exit.
* The Notch displays group typing or proposed/capped handoff status below
  existing ordinary Bot, focus, reminders/reports and sensitive-approval urgency,
  and opens the actual group without performing any effect.
* Existing ordinary chat and its single timeline remain unchanged.

## Verification and limits
#368 test-only native UI entry assertion first; native group logic, actual fake
provider sequence, exact role/approved skill vs private-history absence, FIFO,
loop/cap and explicit Continue, changed-route denial, restart and late response
suppression, redirect refusal are separate tests. Packaged Windows synthetic
UI/socket stop must be tested before release. No real account, user workspace,
external credential, or deployed provider used in QA. The read-only #427 base
passed exact Windows CI and installed group consent/Stop/recovery UAT. The new
C06 draft adds red-first actual native creation consent, stale/atomic failure and
restart tests; the new exact head still needs full Windows and installed UAT.
General task/note updates, subscription-agent execution and complete #302/#303
predecessor acceptance remain held, not silently reported as complete.
