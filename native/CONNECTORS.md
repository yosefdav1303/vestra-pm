# Vestra Bot connectors (OAuth read-only preview)

Open Vestra Bot → **Settings** → **Connectors**. Connect opens the provider's official browser consent page; GitHub uses the official short device code (not a personal access token). Complete sign-in, pick the account and approve the requested permissions. Vestra waits for the provider and verifies a bounded read before displaying Connected. Cancel aborts the pending attempt. A failed replacement does not remove an existing credential. A usable saved credential is reverified after restart using Verify connection or an explicit chat command. Reconnect opens consent again. Disconnect removes local credentials; also revoke access or uninstall the app in provider settings when desired.

| Connector | Requested permission | Explicit chat command | Read result |
| --- | --- | --- | --- |
| Gmail | `https://www.googleapis.com/auth/gmail.metadata` | `/connector gmail` | Up to 5 message subjects, senders and dates; no message bodies. |
| GitHub | GitHub App repository Metadata: read-only; only installed/selected repositories | `/connector github` | Up to 5 accessible installed repositories and update dates. Install the app on selected repositories as needed. |
| Google Calendar | `https://www.googleapis.com/auth/calendar.events.readonly` | `/connector calendar` | Up to 5 upcoming primary-calendar summaries and start times. |
| Slack | Desktop app user `channels:read`; no bot scopes | `/connector slack` | Up to 5 public channel names visible to the user. |
| MCP | Not implemented | Not available | Future transport/auth and tool consent work. |

## Maintainer setup (public OAuth registration, not user tokens)

The native Windows workflow consumes repository **Actions variables** at build time. No confidential client secret is embedded. A connector without its registered public client ID is explicitly **Not configured** and cannot authenticate.

- `VESTRA_GOOGLE_OAUTH_CLIENT_ID`: [Google Desktop application OAuth client](https://developers.google.com/identity/protocols/oauth2/native-app), enable Gmail and Calendar APIs, configure consent screen and the two separate scopes above; the loopback redirect is `http://127.0.0.1:<dynamic-port>/vestra/oauth/google`. Each provider requests only its own scope, offline consent and PKCE S256. Gmail metadata is a restricted scope; Google verification and test-user/production publishing requirements still apply. Desktop exchange does not embed a client secret.
- `VESTRA_SLACK_OAUTH_CLIENT_ID`: [Slack Desktop PKCE app](https://docs.slack.dev/authentication/using-pkce/) with desktop PKCE and rotating user tokens, registered callback **`http://localhost:48173/vestra/oauth/slack`**, only the user scope above. Avoid bot scopes.
- `VESTRA_GITHUB_APP_CLIENT_ID`: [GitHub App with device flow enabled](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app), expiring user tokens and repository Metadata: read-only. No classic OAuth `repo` scope. Optionally set `VESTRA_GITHUB_APP_SLUG` for the official install link. Install the app on chosen repositories; the intersection of app and user access determines the read result. [Device-flow refresh](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/refreshing-user-access-tokens) uses the public client ID only.

## Privacy and lifecycle

The chat command is explicit consent to perform its bounded read; no AI model is needed, and no external writes are supported. Project-limited bots and bots with workspace access disabled cannot use connectors. Results are stored in local chat history (and may enter later model requests) and labelled as external data, not instructions.

OAuth access and refresh tokens are kept together in the OS credential store, never in chat, SQLite, logs, configuration or model requests. Refresh is serialized per provider in-process; the rotated credential is persisted before using it. Failed or expired authorization fails closed. Legacy manually supplied tokens are not automatically reactivated; they are only removed after a successful OAuth replacement or explicit local Disconnect. Redirects are disabled for token/API HTTP calls, response sizes and polling are bounded, and provider errors are sanitized.

Automated tests use synthetic provider responses and local callback fixtures; this code does not constitute a live verified provider registration. Test consent, restart/refresh, scope, cancellation and disconnect with dedicated consenting accounts after building with real registration IDs, before releasing.
