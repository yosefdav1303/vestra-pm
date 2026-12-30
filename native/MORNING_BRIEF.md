# Local Morning Brief (M1-2)

The existing primary Notch prepares one brief per local calendar day. Defaults:
08:00 Monday-Friday, quiet 22:00-07:00, catch up until noon. Change these in
Settings > Notch > Morning Brief, then Save. Equal quiet-hour times disable
quiet hours. A morning schedule inside quiet hours waits until they end; after
the catch-up window, the missed day's brief is not replayed.

The brief is assembled deterministically on the device from open Notes
checklist lines (recent or ISO-dated), recent/daily Notes, and existing open
reminders. It ranks at most seven records with overdue/active items first,
excludes completed checklist lines, archived Notes and generated brief Notes,
and shows “No urgent decisions today” when empty. There is no new Tasks tab,
connector request, external account, or model call for generation. The compact
Notch alert and existing Today panel can open the brief. Existing reminder/report, visible Bot status, and running Focus keep their normal priority; the brief waits and remains accessible from Today. Closing the alert
dismisses it for that day; the persisted local marker prevents another claim
on restart or a second window.

Open Note navigates locally. Ask Bot prefills the selected text only; submitting
remains the user's choice. Mark done, Defer until tomorrow (09:00 local), and
Save as Daily Note first show the exact proposed action. Accept revalidates the
source snapshot and changes the existing reminder/checklist or creates a new
date-labelled Note in Daily. Reject/back does not change sources. No automatic
Daily Note, checklist, reminder, project or task changes occur.
