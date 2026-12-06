# Vestra design system

Vestra is a dark-first, local-first productivity workspace. The interface should feel calm, fast, keyboard-driven, and trustworthy: one continuous dark shell, clear surface hierarchy, sparse accent color, and product content as the protagonist.

This file is the implementation contract for agents and humans. It adapts patterns analyzed from `VoltAgent/awesome-design-md` without copying any single brand wholesale.

## Principles

1. **The canvas is the whitespace.** Use uninterrupted dark surfaces; separate sections by tonal lift and hairlines, not heavy shadows or bright dividers. Inspired by Linear and Raycast.
2. **One primary action per view.** Primary actions are quiet white pills/buttons. Accent color is not decoration. Inspired by Raycast, monday, and Linear.
3. **Color belongs to meaning.** Saturated colors are reserved for task status, reminders, warnings, AI context, and content artifacts—not random chrome. Inspired by monday.
4. **Keyboard is a first-class input.** Command surfaces show small keycaps, visible focus, fast navigation, and no blocking toast when inline feedback is enough. Inspired by Raycast and Superhuman.
5. **AI should feel calm and transparent.** Prompt input is the visual anchor; sources, context usage, memory, plans, and approvals are visible but not noisy. Inspired by Gemini, Perplexity, and Troupe.
6. **Content artifacts may be warmer than chrome.** Notes, sticky notes, diagrams, and generated documents can use pastel tints because they are user content. Inspired by Notion and Miro.

## Tokens

### Dark surfaces

Use the ladder in order; do not skip levels for adjacent nested panels.

| Token | Value | Use |
|---|---:|---|
| `canvas` | `#08090b` | App background |
| `surface-0` | `#0c0e11` | Sidebar, sunken areas |
| `surface-1` | `#11141a` | Standard cards/panels |
| `surface-2` | `#171b23` | Raised cards, composer, selected rows |
| `surface-3` | `#202635` | Popovers, hover/active elevated surfaces |
| `hairline` | `#2a303d` | Default border |
| `hairline-strong` | `#394153` | Focused or important border |

Current CSS variables map to this ladder: `--bg`, `--side`, `--card`, `--sec`, `--pop`, `--bd`, and `--bd2`.

### Text

| Token | Use |
|---|---|
| `ink` | Primary text, near-white |
| `muted` | Secondary copy |
| `dim` | Metadata, placeholders, inactive labels |

Body text should use the existing Manrope/system stack. Display headings use weight 650–800 with negative tracking; avoid thin oversized marketing type inside the product.

### Accent and semantic color

| Role | Color | Rule |
|---|---|---|
| Primary action | near-white | One per view where possible |
| AI/context | sky blue `#7cc7ff` | Prompt focus, AI affordances, context usage |
| Product accent | lavender `#7c83ff` | Brand mark, active intelligence states, focus support |
| Success/done | mint | Status only |
| Warning/live | amber/yellow | Status and attention only |
| Error/stuck | rose/red | Status and destructive meaning only |
| Work-in-progress | orange | Status cells only |

Do not use lavender or blue as large page backgrounds. Do not introduce additional chromatic CTA colors.

### Shape and elevation

- Buttons/inputs: 8–10px radius in dense product UI.
- Composer/cards: 14–18px radius.
- Pills are allowed for compact command surfaces and status chips; dense forms stay rectangular.
- Use tonal separation first, hairlines second, shadows last. Glow is reserved for the AI composer and transient attention states.

### Focus and keyboard

- Every interactive element needs a visible `:focus-visible` state using sky blue or lavender.
- Keyboard hints use small keycap chips: 20px high, hairline border, slightly deeper bottom border.
- Command rows should be full-width hit targets at least 32px tall.

## Page rules

### AI Assistant

Reference: Gemini calm prompt, Perplexity answer/source clarity, Troupe context transparency.

- Composer is the hero: raised dark surface, sky/lavender focus glow, rounded 16–20px, generous padding.
- Empty state is quiet and centered; do not overload it with marketing cards.
- Sources appear as compact chips/cards with truncation, never raw long URLs disrupting layout.
- Context usage appears as a small ring. Use exact provider data when available; local estimates must be labeled with `~`.
- The right panel appears only when a plan/document/memory inspector is relevant. Do not reserve a blank column.
- Folders and chat titles are organizational metadata: compact, truncated, secondary.
- Permission/approval cards must be explicit and keyboard reachable.

### Notch and command palette

Reference: Raycast command palette and Superhuman speed.

- Notch is always dark, even when the main app is light.
- Use one continuous near-black surface, hairline border, and no celebratory toast for routine actions.
- Quick capture rows are full-width and keyboard navigable.
- Keycaps are visible for Enter, Escape, arrows, and command shortcuts.
- AI thinking state is transient and disappears when the final answer arrives.
- Media/focus/reminder states use compact inline feedback, not large banners.

### Today and Home

Reference: Todoist quiet room.

- Lead with the user's next meaningful work, not a dense dashboard.
- Copy should be short and calm.
- Quick add accepts natural language and keeps one obvious submit action.
- Task rows are low-density, with enough whitespace and clear checkbox hit areas.
- Only current/overdue work gets attention color.

### Tasks and Scrum

Reference: monday status cells + Linear surface discipline.

- Status colors live inside status chips/cells and small lane metadata only.
- Lanes use surface-1 with hairline borders; cards use surface-2.
- Active or dragged cards may lift one surface level, but should not glow.
- Primary CTA stays neutral/white. Do not turn create buttons green, orange, or purple.
- Board density may be higher than Today, but rows/cards must remain aligned and scannable.

### Canvas

Reference: Miro content warmth on a disciplined dark shell.

- The board surface may use a subtle dotted grid.
- Sticky notes and content cards may use pastel yellow, rose, mint, sky, and coral.
- Chrome/toolbars stay dark and monochrome.
- AI arrangement actions use sky/lavender accents only in buttons or active states.
- Use rotation sparingly; readability beats playfulness.

### Notes and pages

Reference: Notion content hierarchy.

- Document content is the protagonist. Use readable measure, calm headings, and compact metadata.
- Database/page chips can use restrained pastel tints.
- Backlinks, properties, and tags should be visually secondary to writing.
- Editing surfaces must not collapse long content into one-line inputs.

### Settings and system pages

Reference: Linear precision.

- Use consistent two-column or stacked cards depending on width; never force text into narrow vertical columns.
- Forms align labels and controls on a predictable grid.
- Advanced/destructive actions are visually separated and collapsed by default when appropriate.
- Backup/restore copy must state whether data is merged, copied, or replaced.

## Motion

- Fast UI transitions: 120–180ms.
- Panel expansion: 200–260ms with easing, no springy overshoot.
- AI thinking may pulse subtly only while active.
- Reminder attention may pulse at most twice, then remain static.
- Respect reduced-motion settings.

## Don'ts

- Do not copy external brand layouts or illustrations directly.
- Do not use bright accent colors as large chrome backgrounds.
- Do not use heavy drop shadows for ordinary cards.
- Do not show success toasts for routine quick capture when inline feedback is sufficient.
- Do not hide keyboard focus or rely on hover-only actions for destructive operations.
- Do not let long filenames, URLs, or chat titles break layout; truncate or wrap deliberately.

## Implementation order

1. P0: AI Assistant and Notch/command palette.
2. P1: Today/Home, Tasks/Scrum, Canvas.
3. P2: Notes/pages and Settings/system polish.
4. Ongoing: screenshot validation at minimum width and large desktop width for every visual change.
