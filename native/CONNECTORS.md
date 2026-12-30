# Vestra Bot connectors (read-only preview)

Open the existing Vestra Bot sidebar → **Settings** → **Connectors**. Choose Connect, read the permissions and paste an access token issued by the provider. This version does not implement an OAuth browser flow, registration, refresh or remote token revocation. Use a short-lived token with only the intended read permissions. Verification makes one bounded read request to a fixed provider-owned HTTPS endpoint. A failed request or unavailable OS keyring does not show Connected. A saved token must be reverified after restart; Disconnect deletes the local credential, and users may revoke it at the provider separately.

| Connector | Minimum permissions / provisioning | Explicit chat command | Read result |
| --- | --- | --- | --- |
| Gmail | Google OAuth access token scoped to `https://www.googleapis.com/auth/gmail.metadata` ([list](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages/list), [get](https://developers.google.com/workspace/gmail/api/reference/rest/v1/users.messages/get)) | `/connector gmail` | Up to 5 message subjects, senders and dates; no message bodies. |
| GitHub | Fine-grained personal access token restricted to selected repositories, Metadata: read-only ([repositories](https://docs.github.com/en/rest/repos/repos#list-repositories-for-the-authenticated-user)) | `/connector github` | Up to 5 recently updated accessible repository names and update dates. |
| Google Calendar | Google OAuth access token scoped to `https://www.googleapis.com/auth/calendar.events.readonly` ([events.list](https://developers.google.com/workspace/calendar/api/v3/reference/events/list)) | `/connector calendar` | Up to 5 upcoming primary-calendar event summaries and start times. |
| Slack | Slack app access token with `channels:read` ([conversations.list](https://docs.slack.dev/reference/methods/conversations.list/)) | `/connector slack` | Up to 5 public channel names visible to the token. |
| MCP server | Not implemented; no arbitrary URL or tool calls | Not available | Future transport/auth and tool consent work. |

The chat command is explicit consent to perform this small read. No AI model is needed for the command and no external writes are supported. Project-limited bots and bots with workspace access disabled cannot use connectors. Metadata results appear in local chat history (and could be used in a later AI request); external content is labelled as untrusted data. Tokens never go into chat, SQLite, configuration files or model requests. Broader scopes on manually supplied tokens are not granted by this software and are not exercised; provider administrators/users must issue least-privilege tokens. Verification confirms access to the specific read endpoint, not the complete scope or OAuth lifecycle. Network responses are size-bounded, redirects disabled and provider errors sanitized; the UI never sends provider error bodies to chat.

No live accounts are needed for tests. Automated tests use fixture response shapes, bounded metadata mocks and the native Rune rail/dialog. Real-token integration testing should be done with dedicated test accounts, not production accounts.

## Google Workspace OAuth foundation (M3 draft)

The existing explicit, read-only manual-token preview remains available. Under
Vestra Bot > Settings, **OAuth beta** is off by default. Enable it in the current
workspace, then the single Google Workspace row represents one Gmail + Calendar
account. A copied workspace does not inherit the original workspace's enablement
or credential. The public desktop client ID can be supplied at build time as
`VESTRA_GOOGLE_OAUTH_CLIENT_ID`. An empty/invalid client ID shows Not configured;
no sign-in button is offered. No real client registration or account is supplied
by this change.

The native flow requests only Gmail read-only and Calendar events read-only in
one explicit system-browser consent, using PKCE S256, unpredictable state, an
ephemeral 127.0.0.1 listener, and exact callback path/host. Both grants are
required; a missing/extra scope is rejected before any connector query. Google's
[desktop OAuth documentation](https://developers.google.com/identity/protocols/oauth2/native-app)
explicitly says incremental authorization is unsupported for installed apps.
Consequently this public-client foundation **does not implement**
`include_granted_scopes=true`, despite the requested AC. Resolving that conflict
requires a product architecture decision; no embedded client secret, server,
or unsupported incremental behavior is claimed.

Access/refresh tokens and verified account identity are serialized as one
root-scoped record in the OS credential store. The workspace database stores only
the opt-in identity. The provider is checked on sign-in and refresh: the Gmail
profile supplies the account identity, the same token checks Calendar events;
a refreshed token must retain the exact account. Rotation is persisted before
further reads. Startup refresh and pre-expiry refresh run only with the beta
enabled and saved grant in the main app. Transient network errors do not clear a
previously verified grant; actual reads remain blocked if expired or unverified.
`invalid_grant` requires reconnection. Explicit Revoke removes local
credentials first, then attempts provider revocation, which may affect other
connections sharing the same Google app grant. Disable pauses OAuth without
deleting the stored grant. A query's late output is discarded when its original
workspace, enabled grant, or account generation changes.

With OAuth enabled, explicit `/connector gmail` or `/connector calendar`
uses only the shared verified Google account: no fallback to manual tokens.
`/connector gmail search <query>` searches beyond the latest-five list via
Gmail's server-side query, returning up to five matching messages with bounded
inline plain text (HTML reduced to text), never downloading attachments or
loading remote content. Tool output is marked as untrusted external connector
data. Query results stay in the originating chat; credentials are not included. Each request checks its exact active query/connection/workspace permit immediately before and after transport; cancellation blocks subsequent requests and late delivery, though an already-initiated remote request cannot be recalled.
Project-limited bots remain denied by the existing connector gate.

This is not a full #365/#372/#392 implementation. Natural-language model tool
registration, MCP stdio/Streamable HTTP/DCR, Notion/Drive/M365/CRM, OAuth for
GitHub/Slack, marketplace, routine polling and all outbound-write/Notch Accept
dispatch remain unimplemented here. No write tool or arbitrary endpoint is
enabled. Existing manual-token mode and exact explicit metadata commands retain
their original behavior. Google verification, beta registration/cap, actual
provider consent, live scopes and real-account performance must be separately
verified; synthetic tests do not prove live provider acceptance.
