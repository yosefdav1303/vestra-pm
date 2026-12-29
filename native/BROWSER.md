# Vestra browser (interactive command-mode preview)

This draft adds a visible, dedicated Microsoft Edge or Chrome/Chromium window with a temporary, separate profile for the open bot conversation. It is not the user's regular browser, a background scraper, or an autonomous model agent. No browser extension or account access is required. The browser session ends when the conversation is closed, the app exits, or **Close browser** is pressed. Switch tabs in the real browser or with the commands below; only tabs explicitly opened through Vestra are controlled. Login, passwords, OTPs and other sensitive data must be entered directly in the visible browser; the app never sends them to the model.

Open the existing composer **+ (Files and tools) → Browser** menu for help; the idle composer remains one row. Commands can be typed directly even without an AI connected:

- `buka browser https://example.com` / `open browser https://example.com` / `/browser open https://example.com`
- Open another address to create another Vestra tab (maximum eight).
- `/browser navigate https://example.com/page` navigates within the current authorized origin, without another consent prompt.
- `/browser tabs` lists numbered tabs and their original approved origins.
- `/browser switch 2` activates the tab numbered 2.
- `/browser inspect` shows headings and numbered visible controls in a local card. Page content is untrusted; no input values, cookies, session storage, screenshots, or model context are exported.
- `/browser click 1` (or `klik browser 1`) or `/browser fill 2 ordinary text` (or `isi browser 2 dengan teks`) proposes that action. The user must press **Confirm browser action** on the exact request. There is no chat-text approval, no arbitrary selector or script. Cancel discards the proposal. Inspect again after each operation, navigation, or manual scroll.
- `/browser close` ends the session; Stop closes an in-flight browser action but cannot undo a completed external action.

All actions are explicitly initiated by the user, never by a page or model. Click/fill both require confirmation because even editing a form may cause network writes. Cross-origin form submissions are manual only. Browser scripts can perform their normal network activity on the granted origins; do not treat browser controls as a guarantee of site behavior. Local RFC1918 IPv4 origins require an additional confirmation; other private/reserved destinations including loopback, file/internal schemes, userinfo, and IPv6 are not supported. Public IPv4 DNS answers are checked and pinned when each origin is granted. The local HTTP(S) proxy accepts only specifically granted origins, rejects mixed private answers, prevents redirects/subresources from silently opening another origin, and disables downloads, direct DNS fallback, QUIC, non-proxied WebRTC UDP and extensions. Third-party CDN assets and login redirects may be blocked until their specific HTTP(S) origin is explicitly opened through `/browser open <address>`. This narrow preview may not render complex sites; it does not claim compatibility with every website, nor a hardened OS network sandbox. Project-limited or web-disabled bots cannot control it.

No production account was accessed. Synthetic controller tests exercise origin denial/pinning and multi-tab inspection/fill/click, sensitive-page refusal and an unauthorized link. Windows visible installation and live workflow compatibility must be verified before release.
