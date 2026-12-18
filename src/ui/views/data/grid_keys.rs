//! The data grid's keyboard, while no cell is being edited: arrows move (Shift stretches
//! the block), typing or Enter / F2 edits, Delete clears, Ctrl+A / C / V work as in a
//! spreadsheet.

use eframe::egui::{Event, EventFilter, Id, Key, Modifiers, Rect, Sense, Ui};

use super::cell_pick::Dir;
use super::DataTab;

const ARROWS: [(Key, Dir); 4] = [(Key::ArrowUp, Dir::Up), (Key::ArrowDown, Dir::Down), (Key::ArrowLeft, Dir::Left), (Key::ArrowRight, Dir::Right)];
/// Tab and the arrows move in the grid instead of to the next button.
const GRID_KEYS: EventFilter = EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: false };

fn focus_id(tab: u64) -> Id {
    Id::unique(("dgrid_keys", tab))
}

/// Takes the presses of `key` with exactly `mods` out of this frame's events.
pub(super) fn take_key(ui: &Ui, mods: Modifiers, key: Key) -> bool {
    ui.input_mut(|i| {
        let before = i.events.len();
        i.events.retain(|e| !matches!(e, Event::Key { key: k, pressed: true, modifiers, .. } if *k == key && modifiers.matches_exact(mods)));
        i.events.len() < before
    })
}

/// Gives the grid the keyboard when a click or a finished edit asked for it.
pub(super) fn take_focus(ui: &Ui, t: &mut DataTab) {
    if std::mem::take(&mut t.take_keys) && t.editing.is_none() {
        ui.memory_mut(|m| m.request_focus(focus_id(t.id)));
    }
}

pub(super) fn handle(ui: &Ui, t: &mut DataTab, area: Rect, editable: bool) {
    let id = focus_id(t.id);
    ui.interact(area, id, Sense::focusable_noninteractive());
    // A press outside gives the keys up right away: a drag there isn't a click, so egui
    // would leave them here, and Ctrl+C would copy cells over text selected elsewhere.
    if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.contains(p))) {
        ui.memory_mut(|m| m.surrender_focus(id));
    }
    let focused = ui.memory(|m| m.focused());
    let mine = focused == Some(id);
    if mine {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, GRID_KEYS));
    }
    // With the keyboard nowhere the arrows, Enter and F2 still work here.
    if t.editing.is_some() || t.rows.is_empty() || !(mine || focused.is_none()) {
        return;
    }
    moves(ui, t);
    if mine {
        selection(ui, t);
    }
    if editable {
        edits(ui, t, mine);
    }
}

fn moves(ui: &Ui, t: &mut DataTab) {
    for (key, dir) in ARROWS {
        if take_key(ui, Modifiers::NONE, key) {
            t.move_sel(dir, false);
        } else if take_key(ui, Modifiers::SHIFT, key) {
            t.move_sel(dir, true);
        }
    }
    if take_key(ui, Modifiers::NONE, Key::Tab) {
        t.move_sel(Dir::Right, false);
    } else if take_key(ui, Modifiers::SHIFT, Key::Tab) {
        t.move_sel(Dir::Left, false);
    }
}

/// Ctrl+A and Ctrl+C.
fn selection(ui: &Ui, t: &mut DataTab) {
    if take_key(ui, Modifiers::COMMAND, Key::A) {
        t.select_all_cells();
    }
    if !ui.input(|i| i.events.iter().any(|e| matches!(e, Event::Copy))) {
        return;
    }
    if let Some(text) = t.selection_text() {
        ui.ctx().copy_text(text);
    }
}

/// Keys that change cells; `mine`: the grid has the keyboard.
fn edits(ui: &Ui, t: &mut DataTab, mine: bool) {
    let Some((r, c)) = t.sel.filter(|(r, _)| *r < t.rows.len()) else { return };
    // Taken, or the editor opened here would see the Enter and close again.
    if take_key(ui, Modifiers::NONE, Key::Enter) || take_key(ui, Modifiers::NONE, Key::F2) {
        t.start_edit(r, c);
        return;
    }
    if !mine {
        return;
    }
    if take_key(ui, Modifiers::NONE, Key::Delete) {
        t.clear_cells();
    }
    if let Some(text) = taken_text(ui, |e| matches!(e, Event::Paste(_))) {
        t.paste(&text);
    } else if let Some(typed) = taken_text(ui, |e| matches!(e, Event::Text(_))) {
        t.type_over((r, c), &typed);
    }
}

/// The text of this frame's `Text` or `Paste` events that `wanted` picks, taken out so
/// the editor opened for it doesn't get it twice.
fn taken_text(ui: &Ui, wanted: impl Fn(&Event) -> bool) -> Option<String> {
    let mut out = String::new();
    ui.input_mut(|i| {
        i.events.retain(|e| {
            let (Event::Text(s) | Event::Paste(s)) = e else { return true };
            if wanted(e) {
                out.push_str(s);
            }
            !wanted(e)
        });
    });
    (!out.is_empty()).then_some(out)
}
