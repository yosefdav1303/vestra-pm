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

## Local MCP read fixture beta (dependent foundation, #392 not complete)

This default-OFF development beta is **only** for a synthetic loopback fixture.
Enable per bot in Settings, enter the local numeric TCP port (1024–65535)
and ephemeral test key (32–128 ASCII alphanumeric, dash or underscore characters).
The key is never written to storage, never exposed to a model, and the port and
key must be re-entered after a bot switch or restart. Only the root-bound per-bot
enable setting is persisted. No network request occurs merely by enabling.
Verify explicitly. Then type `/connector mcp search <query>` (max 256 characters
and 512 bytes) in that bot's chat. The model does not choose any endpoint, tool,
credential or argument. Disabling, root changes, bot switching and Stop invalidate
pending work (an already sent request cannot be recalled).

The only host-curated callable tool is `vestra_fixture_search` with a closed,
exact query-string schema. Verification discovers the server and bounded catalog;
every explicit call re-discovers and compares the exact catalog digest before
dispatch. Server descriptions and read-only annotations are not permissions.
Unknown, changed, write, resource, media and interactive tools are rejected.
Results are plaintext, Markdown-escaped, protected external connector data;
they are retained locally and excluded from background remote history folding.
There are no automatic writes; a future write path must use a fresh physical
Accept/Reject bound to exact current bot, root, account, tool, arguments and
effect. No user-configurable shell, stdio executable, command or arbitrary URL.

The actual local transport uses the current [2026-07-28 MCP Streamable HTTP
revision](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http),
[discovery](https://modelcontextprotocol.io/specification/2026-07-28/server/discover)
and [tools](https://modelcontextprotocol.io/specification/2026-07-28/server/tools).
It performs only stateless POST to literal `127.0.0.1:<port>/mcp`, with exact
protocol/method/name headers and request metadata. It supports bounded
Content-Length JSON or a finite SSE response containing one correlated terminal
JSON-RPC result. No redirects, DNS lookup, proxy, alternate path, session or
legacy fallback; other encodings, chunked/infinite streams, notifications,
server requests, pagination and multi-round input are unsupported.
This is not general MCP conformance, provider account OAuth or verified provider
identity. The local fixture key means only a synthetic fixture secret; do not
paste a production API token. The self-described server identity is a
compatibility fingerprint, not a verified OAuth account.

Still pending: general external Streamable HTTP and stdio, OAuth/DCR/PKCE
registration & live authorization, provider-specific integrations and identities,
marketplace, ACP/model tool bridge, scheduled access and fresh exact write
approval UX. This does not accept #392/#372/#365 in full.
## GitHub App public device OAuth beta (provider-breadth prerequisite)

This default-OFF beta is separate from Google Workspace and the existing legacy
manual GitHub connector. Enable it physically in Settings. While enabled, no
manual token fallback is possible. The build needs only the public registered
GitHub App client ID `VESTRA_GITHUB_APP_CLIENT_ID`; no ID means visibly
unconfigured and no sign-in button. The app owner must enable device flow,
expiring user tokens, and install the app on explicitly authorized repositories
with **only** Metadata, Issues and Pull requests read permissions. No app
registration, owner installation, real account consent or live provider access
is part of the synthetic acceptance.

After explicit **Start GitHub device sign-in**, the desktop requests a device
code; only a temporary user code appears in Settings. The fixed GitHub device
page opens only on a separate physical button. The worker follows the provider
poll interval and slow-down increments; all device/authorization tokens have
bounded expiry. Device codes and user OAuth credentials never enter model
context, DB, logs or downloads. The host verifies numeric user identity and
installation permissions before atomically storing the expiring `ghu_` and
`ghr_` pair in the OS credential vault, bound to the canonical root and public
client ID. No non-expiring or broad OAuth token is accepted. On startup there
is no background provider traffic; use explicit **Verify or refresh saved
authorization**. Device-generated refresh tokens may be rotated without a client
secret under GitHub's documented exception; the new pair must be committed to
the vault before use. Changed account, missing/malformed grant, invalid or
expired token, failed storage or cancellation fail closed. Actual local removal
invalidates permits; remote DELETE grant/token requires an app secret and is
not implemented in the desktop. Revoke the authorization separately at GitHub's
account Settings. No automatic provider write or remote revoke.

Only these host-known explicit commands are accepted (no model-selected route):

- `/connector github repos` (or `/connector github` when OAuth is enabled)
- `/connector github repo owner/name`
- `/connector github issue owner/name number`
- `/connector github pr owner/name number`
- `/connector github diff owner/name number`
- `/connector github prs <installation-id> <owner/name> <open|closed|all> <page 1-3>`
- `/connector github issues <installation-id> <owner/name> <open|closed|all> <page 1-3>`

Every read verifies the same numeric user ID/login and app installation
permissions; checks repository membership via the GitHub App user/installation
intersection, including the user's explicit read permission; then performs only
the fixed official GET. Scope is deliberately bounded: first five installations,
first ten repositories per installation, list first ten total; a requested
repository outside those bounds is refused rather than using anonymous/public
fallback. The repository list shows the installation ID; list commands require that exact ID and repository name. Each list reads one explicitly requested page (10 API rows, pages 1–3 only), sorted by creation descending. No Link header or remote pagination URL is followed. Pull request rows require the numeric authorized base repository ID; issue rows require the canonical repository URL and pull request entries are excluded (a page can show fewer than 10 issues). Only number, state and bounded escaped title appear in the local result; closed PRs may include merged PRs. The host rechecks the same numeric account, exact read-only installation grant and same numeric repository membership after the list and before landing (seven fixed GETs maximum). A change or missing membership discards the result. GitHub App token-shaped `ghu_`/`ghr_` text in an explicit connector command is refused and replaced before history persistence, including malformed or ungranted commands; this is not a general secret detector. A PR diff first verifies exact PR number and base repository ID; the
diff response is size-bounded, plaintext escaped, and protected untrusted local
history, never folded or replayed automatically to a model. No search of broad
private history, no comments/write/merge, no arbitrary URL or model tools. A
stale root, bot route, expiry, account, cancellation or changed connection
invalidates work; an already dispatched network request cannot be recalled,
but no subsequent request/result may use an invalid permit.

Official docs: [GitHub App device flow](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app),
[device-generated refresh exception](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/refreshing-user-access-tokens),
[installation intersection](https://docs.github.com/en/rest/apps/installations),
[app token/grant revoke requires secret](https://docs.github.com/en/rest/apps/oauth-applications),
[PR read/list/diff](https://docs.github.com/en/rest/pulls/pulls#list-pull-requests),
[repository issue list](https://docs.github.com/en/rest/issues/issues#list-repository-issues).
Old #343 was not merged wholesale: its generic token record omitted root,
account and installation permissions; revocation and read scope cannot be
established solely from empty OAuth scope.
Slack desktop PKCE is now GA, but requires owner app registration/public-client
opt-in (one-way without support), user scopes only for desktop redirects, team
and user identity verification and 30-day refresh expiry. See
[Slack PKCE docs](https://docs.slack.dev/authentication/using-pkce/).
Slack OAuth, Notion, Drive, M365, CRM, marketplace, MCP general interop, routine
polling, outbound writes and exact fresh Accept remain separate gates.
This does not accept #372/#365 in full.

## Local CRM CSV (isolated #372 draft slice)

In Bot Settings → Local CRM CSV, choose a single local regular UTF-8 CSV file using the native picker. The host reads at most 2 MiB, up to 5,000 data records, 64 columns and 4,096 bytes per cell; quoting, CRLF and BOM are supported. Invalid encoding/quoting/column widths/duplicate names are rejected. Map three distinct contact, deal and status fields, inspect the first five matching rows and physically confirm mapping. The optional status filter is an exact case-insensitive trimmed match. Show contacts or deals in chat (or type the matching explicit /connector crm command). Results include exact source SHA-256, mapping, filter and count; the first 25 matching rows are in source order, no implicit deduplication, no formula execution. Long cells are visibly shortened for display.

This is an in-memory immutable snapshot per bot/workspace; select again to refresh. Source is never edited or persisted by CRM, and a restart/bot/workspace change clears the snapshot. The existing M1 protected connector-history policy covers result text; local chat results persist locally, never enter model history replay/fold. File selection, mapping/confirmation and results need no provider or credential. No remote CRM/Google Sheets, OAuth, writes, background reads, lead export, sending, model tools, or complete #372 acceptance is claimed.
