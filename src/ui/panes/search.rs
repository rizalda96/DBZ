//! Ctrl+F (⌘F on macOS) jumps to a search box. Which one depends on the section the
//! mouse last pressed in (see `app::Section`): the connection tree's, or the work area's:
//! the object list's on the Objects tab, the find bar of an open table's data.

use eframe::egui::{self, Id, Key, KeyboardShortcut, Modifiers};

const SHORTCUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchBox {
    Tree,
    Objects,
    /// The find bar of the data tab with this id.
    Data(u64),
}

impl SearchBox {
    pub fn id(self) -> Id {
        match self {
            SearchBox::Tree => Id::unique("tree_search"),
            SearchBox::Objects => Id::unique("objects_search"),
            SearchBox::Data(tab) => Id::unique(("data_find", tab)),
        }
    }
}

/// Whether Ctrl/⌘+F was pressed this frame (and takes it).
pub fn search_pressed(ctx: &egui::Context) -> bool {
    ctx.input_mut(|i| i.consume_shortcut(&SHORTCUT))
}

/// Focuses `target` with its `text` selected, so typing replaces the old search.
pub fn focus_search(ctx: &egui::Context, target: SearchBox, text: &str) {
    let id = target.id();
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    let all = egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(text.chars().count()));
    state.cursor.set_char_range(Some(all));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// "Search (Ctrl+F)", written the platform's way.
pub fn hint(ctx: &egui::Context, label: &str) -> String {
    format!("{} ({})", label, ctx.format_shortcut(&SHORTCUT))
}
