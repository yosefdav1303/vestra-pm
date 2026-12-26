Vestra 0.9.1 fixes task titles in List view and several problems with workspace data and Vestra Bot.

- Task titles keep at least 280 pixels of space. Scroll sideways to see the remaining properties in a narrow window.
- Switching workspaces clears Canvas undo history and task selections. Clearing a saved untitled note keeps the note and its version history.
- Restore now copies database snapshots directly from disk, including snapshots larger than 100 MiB.
- Stop releases attachments held for retry and prevents a follow-up request after the first answer returns. A provider may still finish a request already underway.
- Regenerate preserves the current draft and its files. Excel edits use the newly attached workbook first.
- Vestra Bot loads older report details on demand. Additional schedules stay separate, edited intervals restart correctly, and completed one-time checks no longer offer Resume.
- Changing a task's priority no longer reports a removed deadline when it leaves the monitored group.
