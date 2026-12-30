# Computer Control Beta — #311 safety foundation only

The dependent #312 synthetic testbed is documented separately in [CONTROL-LAB.md](CONTROL-LAB.md). The general desktop/browser actuator remains unavailable. This document records the original #311 safety substrate and its acceptance.

The current implementation deliberately has **no production Windows input, screenshot, browser, shell, code, or model tool adapter**. The per-bot profile setting enables only this safety substrate. No user desktop is operated. The only actuator in the native tests is a synthetic fake that returns a typed result, never OS input or data.

## User control

- New installations and new bots start OFF. Project-scoped or archived bots cannot opt in. The Windows Microsoft Store build has no control setting or Notch control card and the gate refuses execution. No auto-approve mode.
- Each future action must pass a trusted host-generated target attestation, exact original bot/chat/model-route identity, current per-bot permission revision, and a fresh physical Notch review. Typed yes, queued messages, tool outputs, another bot, or an old approval cannot execute an action.
- Exact review displays the complete bounded ordinary action and attested target before approval. Sensitive/prohibited/unknown target categories fail closed. No passwords, passcodes/OTP, sign-in, payment, credential store, UAC/elevated targets, sensitive screens or untrusted-prompt targets. No arbitrary scripts, URLs, paths, or shell from this layer.
- Reject consumes the pending review without execution. Exact approval is claimed once in a SQLite compare-and-set before the synthetic adapter is called; retry/restart/restore cannot replay it. Permission revocation increments revision and invalidates outstanding cards immediately.
- Emergency Stop in the expanded Notch/profile and global Windows Ctrl+Alt+Esc (when registration is available) advances a process-wide atomic cancellation generation. Pending reviews expire after 30 seconds via monotonic time. Every subsequent action requires a fresh approval. The in-flight signal supports a future overlay; an irreversible completed action cannot be recalled. No real screen overlay or actual OS action latency has been implemented or claimed here.

## Adapter boundary for #312 / #313 / #373

The module's target fields are private; current construction is synthetic-only. A future audited native adapter must establish protected form/page and screen identity by trusted host inspection, **not** accept a model-supplied boolean or selector as proof. At physical approval it must atomically re-probe the exact target, original active bot/chat and non-secret actual-route fingerprint (see #426 history route binding), reject changed/unknown target, and enforce real hard operation deadlines and process-tree cancellation. No arbitrary target credential access, no user profile browser, no stdout/screenshot in a model prompt without explicit source-sharing authorization. Typed commands/patches are a separate #373 bounded approval pathway, not a generic computer action.

The host persists only action/target **categories**, opaque salted digest, originating bot/chat IDs, permission revision, state/decision timestamp and fixed redacted reason. Exact proposal payload is ephemeral process memory, not audit text or model context. A new process or restored workspace path interrupts pending/claimed old rows without deleting audit/history. The active claim cannot be retried automatically; uncertain execution outcome is not reported as completed.

## Validation and limitations

Native synthetic tests exercise OFF/per-bot opt-in/revoke, real Notch Accept/Reject, queued/typed assent does not authorize, changed target/route and protected target refusal, Stop/expiry, separate bots, restart/fork and one-use receipt, no raw prohibited payload, and Store gating. Actual installed Windows UI can verify enable/revoke and Stop visibility; without #312 no real OS control, screen risk detection, overlay behavior, user mouse/keyboard takeover, or process-tree timing can be certified. #345 browser remains separately held. No external account, user's desktop, or real sensitive data is used for this QA.
