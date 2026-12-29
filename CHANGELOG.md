# Changelog

## 0.10.1

- A routine's report joins the conversation you have with that bot. Until now it opened a chat of its own, so the conversation seemed to be gone. It was still saved, and it comes back in front after this update. (#332)
- Saving a chat can never drop an earlier conversation. (#332)
- Messages to the AI carry about 7,300 characters of instructions instead of 126,000, so they use fewer tokens. Writing guides go along only with the work they were made for, and Indonesian messages get a guide to everyday Indonesian. (#299)
- Vestra asks before it deletes a task, template, picture, reminder, planning session or saved view. (#323)
- Vestra Bot is stricter with web addresses, folders and Excel formulas. (#329, #330)
- A bot's colour is picked from the palette. The field for a colour code is gone. (#328)

## 0.10.0

Everything below landed after v0.9.2. v0.9.3 and v0.9.4 were never released, so 0.10.0 also carries what was written up for 0.9.3.

### Since the 0.9.3 notes
- Notes asks for confirmation before a note is deleted. (#321)
- The Notch starts at sign-in, and task reminders stay out of Vestra Bot. (#322)
- The canvas menu stays above the tools, cells copied from Excel paste as a table, and the user's chat bubble takes the colour of the bot. (#324)
- Tests that close the gaps QA found in #295 and #297. No change in behaviour. (#318)
- The Notch pill shows when a bot is thinking and when it is done. (#295)
- A flow shows whole in a narrow chat, and the switcher menu has room for the count and the tick. (#297)
- Custom bot colours. (#319)

### Written up for 0.9.3, never released
- Vestra Bot chat: wide tables scroll sideways, with a Copy button on each table. (#277)
- Reminders can be created directly from chat without a model. (#280)
- Tray routines run with the AI chosen after start. (#282)
- Any message in Vestra Bot can be copied. (#283)
- Five chat problems are fixed. (#284)
- The sidebar speaks of saving only when saving fails. (#285)
- Edits that were not saved yet are kept. (#286)
- Buttons and timers that did nothing or stopped early work again. (#287)
- Only the update that was checked is run. (#288)
- Routines panel beside the chat, with the history of every run. (#289)
- Readable light theme, and a window that fits at 960 px. (#290)
- Flows in the chat, better answers, and projects that never go missing. (#291)
- Every control can be reached from the keyboard, and the words are finished. (#292)
- Start with Windows shows as on only for this copy of Vestra. (#293)
- Notch Today wiring tests. (#271)
- Single-row Vestra Bot composer. (#274)

## Planned

Not in 0.10.1.

- Thinking-only motion for the bot avatar in the Notch. (#317)
- New bot type mascots, and a type and colour picker in Add bot and the bot profile. (#325)
- Make and change routines in plain words, seen on a card first. (#296)
- Job research that speaks only when something changed. (#298)
- Right-click Copy on Vestra Bot chat messages. (#272)
