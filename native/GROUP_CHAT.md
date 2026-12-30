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
  Group responses are read-only visible text, never executed as Vestra orders.
  Workspace writes/approval cards must still be requested in the ordinary Bot
  flow. This bounded candidate does not claim group C06 action approval support.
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
  tasks; it never replays them. No automatic retry. History is not deleted or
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
external credential, or deployed provider used in QA. Group workspace writes,
subscription-agent execution, and complete #302/#303 predecessor acceptance
remain held, not silently reported as complete.
