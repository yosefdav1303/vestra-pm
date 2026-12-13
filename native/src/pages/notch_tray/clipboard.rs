//! Read Windows' text history only on an explicit visit or refresh.
use super::*;

#[derive(Default)]
pub(super) enum History {
    #[default]
    Empty,
    Loading(mpsc::Receiver<History>),
    Text(Vec<String>),
    Disabled,
    Denied,
    Unsupported,
}

impl History {
    pub(super) fn poll(&mut self, tx: &mut Tx) -> bool {
        let Self::Loading(inbox) = self else {
            return false;
        };
        match inbox.try_recv() {
            Ok(value) => *self = value,
            Err(mpsc::TryRecvError::Disconnected) => *self = Self::Denied,
            Err(mpsc::TryRecvError::Empty) => {
                tx.wake_after(Duration::from_millis(90));
                return false;
            }
        }
        true
    }
}

#[cfg(windows)]
fn history() -> windows::core::Result<History> {
    use windows::ApplicationModel::DataTransfer::{
        Clipboard, ClipboardHistoryItemsResultStatus as Status, StandardDataFormats,
    };
    use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: balances RoInitialize on this worker after releasing the WinRT objects.
            unsafe {
                RoUninitialize();
            }
        }
    }
    // SAFETY: a new dedicated thread owns the apartment and all history objects.
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let _apartment = Apartment;
    if !Clipboard::IsHistoryEnabled()? {
        return Ok(History::Disabled);
    }
    let result = Clipboard::GetHistoryItemsAsync()?.get()?;
    match result.Status()? {
        Status::ClipboardHistoryDisabled => return Ok(History::Disabled),
        Status::Success => {}
        _ => return Ok(History::Denied),
    }
    let items = result.Items()?;
    let format = StandardDataFormats::Text()?;
    let mut lines = Vec::new();
    for i in 0..items.Size()? {
        let content = items.GetAt(i)?.Content()?;
        if content.Contains(&format)? {
            let text = content.GetTextAsync()?.get()?.to_string();
            if !text.is_empty() {
                lines.push(text);
            }
        }
    }
    Ok(History::Text(lines))
}

pub(super) fn refresh(s: &mut App, tx: &mut Tx) {
    let tray = &mut s.island.tray;
    if matches!(tray.clipboard, History::Loading(_)) {
        return;
    }
    if tray.page != Page::Clipboard {
        tray.show(Page::Clipboard);
    }
    #[cfg(windows)]
    {
        let (sender, receiver) = mpsc::channel();
        tray.clipboard = History::Loading(receiver);
        std::thread::spawn(move || {
            let _ = sender.send(history().unwrap_or(History::Denied));
            crate::pages::wake_windows();
        });
    }
    #[cfg(not(windows))]
    {
        tray.clipboard = History::Unsupported;
    }
    tx.request_poll();
}

fn matches_query(value: &str, query: &str) -> bool {
    query.is_empty() || value.to_lowercase().contains(query)
}

fn draft_empty(text: &str, time: &str, selected: bool) -> bool {
    text.is_empty() && time.is_empty() && !selected
}

fn choose(s: &mut App, i: usize, capture: bool, tx: &mut Tx) {
    let tray = &mut s.island.tray;
    let History::Text(items) = &tray.clipboard else {
        return;
    };
    let Some(value) = items.get(i) else { return };
    if !capture {
        tx.copy_then(value.clone(), |s: &mut App, result, tx| {
            if s.island.detail == Some(Detail::Tray) && s.island.tray.page == Page::Clipboard {
                s.island.tray.say(if result.is_ok() {
                    "Copied"
                } else {
                    "Could not copy text. Try again."
                });
                tx.request_poll();
            }
        });
        return;
    }
    if !draft_empty(
        &s.new_task.text,
        &s.remind_time.text,
        s.island.capture_day.is_some(),
    ) {
        tray.say("Finish your Capture draft first.");
        return;
    }
    s.new_task = TextEdit::new(value);
    s.island.kind = usize::from(value.contains('\n'));
    tray.show(Page::Files);
    s.island.detail = None;
    s.island.tab = 1;
    tx.focus("notch-capture", false);
}

pub(super) fn view(tray: &Tray) -> El {
    let items = match &tray.clipboard {
        History::Unsupported => return hint(t("Clipboard history requires Windows.")),
        History::Disabled => return hint(t("Press Win + V to turn on clipboard history.")).wrap(),
        History::Denied => {
            return hint(t("Clipboard access denied. Check Windows permissions.")).wrap();
        }
        History::Loading(_) => return hint(t("Loading clipboard…")),
        History::Text(items) if !items.is_empty() => items,
        _ => return hint(t("Copy some text, then refresh.")),
    };
    let query = tray.field.text.trim().to_lowercase();
    let mut list = col().w_full();
    let mut found = false;
    for (index, line) in items
        .iter()
        .enumerate()
        .filter(|(_, line)| matches_query(line, &query))
    {
        found = true;
        let preview = line
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(140)
            .collect::<String>();
        list = list.child(
            row()
                .w_full()
                .h(40.0)
                .center_y()
                .gap(7.0)
                .child(icon(&ui::CLIPBOARD, 16.0).color(ink(0.72)))
                .child(title_of(&preview))
                .child(
                    super::view::quiet("Copy")
                        .on_press_tx(move |s: &mut App, tx| choose(s, index, false, tx))
                        .key(format!("tray-copy-{index}")),
                )
                .child(
                    action(t("Capture"))
                        .on_press_tx(move |s: &mut App, tx| choose(s, index, true, tx))
                        .key(format!("tray-capture-{index}")),
                ),
        );
    }
    if !found {
        return hint(t("No matching text"));
    }
    scroll(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_matches_unicode_across_lines_and_drafts_are_protected() {
        let text = "Selamat pagi\r\nMÉET.google/東京";
        assert!(matches_query(text, "méet.google"));
        assert!(matches_query(text, "東京"));
        assert!(!draft_empty("note", "", false));
        assert!(!draft_empty("", "14:30", false));
        assert!(!draft_empty("", "", true));
        assert!(draft_empty("", "", false));
    }
}
