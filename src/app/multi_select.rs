//! Picking several objects in the Objects list: Shift+click picks a range,
//! Ctrl+click adds or removes one, Ctrl+A picks every listed object.

use super::Sel;

/// How a click in the object list changes the selection.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    /// Plain click: only this object.
    Only,
    /// Ctrl+click: add or remove this object.
    Toggle,
    /// Shift+click: every object from the anchor to this one.
    Range,
}

impl Pick {
    pub fn from_keys(shift: bool, ctrl: bool) -> Pick {
        if shift {
            Pick::Range
        } else if ctrl {
            Pick::Toggle
        } else {
            Pick::Only
        }
    }
}

impl Sel {
    /// True when `name` is one of the selected objects.
    pub fn holds(&self, name: &str) -> bool {
        if self.picked.is_empty() {
            self.obj.as_deref() == Some(name)
        } else {
            self.picked.iter().any(|p| p == name)
        }
    }

    /// Every selected object: the picked ones, or the single selected one.
    pub fn picked_names(&self) -> Vec<String> {
        if self.picked.is_empty() {
            self.obj.iter().cloned().collect()
        } else {
            self.picked.clone()
        }
    }

    /// The selection after clicking `names[i]` in a list shown in the order of `names`.
    /// `obj` is the anchor Shift+click ranges from.
    pub fn click(&self, names: &[String], i: usize, pick: Pick) -> Sel {
        let Some(name) = names.get(i) else { return self.clone() };
        match pick {
            Pick::Only => self.with(Some(name.clone()), Vec::new()),
            Pick::Toggle => {
                let mut picked = self.picked_names();
                match picked.iter().position(|p| p == name) {
                    Some(at) => {
                        picked.remove(at);
                    }
                    None => picked.push(name.clone()),
                }
                let obj = if picked.contains(name) { Some(name.clone()) } else { picked.last().cloned() };
                self.with(obj, picked)
            }
            Pick::Range => {
                let Some(anchor) = self.obj.as_ref().and_then(|o| names.iter().position(|n| n == o)) else {
                    return self.with(Some(name.clone()), Vec::new());
                };
                let picked = names[anchor.min(i)..=anchor.max(i)].to_vec();
                self.with(self.obj.clone(), picked)
            }
        }
    }

    /// Objects `names[from..=to]` picked, as a drag from empty space covers them;
    /// `from` becomes the anchor.
    pub fn pick_span(&self, names: &[String], from: usize, to: usize) -> Sel {
        let Some(span) = names.get(from.min(to)..=from.max(to)) else { return self.clone() };
        self.with(names.get(from).cloned(), span.to_vec())
    }

    /// Nothing selected: a click on the list's empty space.
    pub fn unpick(&self) -> Sel {
        Sel { obj: None, picked: Vec::new(), ..self.clone() }
    }

    /// Every object of `names` selected (Ctrl+A).
    pub fn pick_all(&self, names: &[String]) -> Sel {
        let obj = self.obj.clone().filter(|o| names.contains(o)).or_else(|| names.first().cloned());
        self.with(obj, names.to_vec())
    }

    /// The selection without picked objects that are no longer listed (filtered out,
    /// another schema, deleted), so an action never reaches an object the user can't see.
    /// None when nothing changes.
    pub fn keep_listed(&self, names: &[String]) -> Option<Sel> {
        if self.picked.iter().all(|p| names.contains(p)) {
            return None;
        }
        let picked: Vec<String> = self.picked.iter().filter(|p| names.contains(p)).cloned().collect();
        let obj = match picked.as_slice() {
            [] => self.obj.clone(),
            _ => self.obj.clone().filter(|o| picked.contains(o)).or_else(|| picked.first().cloned()),
        };
        Some(self.with(obj, picked))
    }

    /// `obj` and `picked`, where one picked object is just `obj`.
    fn with(&self, obj: Option<String>, picked: Vec<String>) -> Sel {
        let (obj, picked) = match picked.len() {
            0 => (obj, picked),
            1 => (picked.into_iter().next(), Vec::new()),
            _ => (obj, picked),
        };
        Sel { obj, picked, ..self.clone() }
    }
}

#[cfg(test)]
mod tests {
    use super::{Pick, Sel};

    fn names() -> Vec<String> {
        ["a", "b", "c", "d", "e"].iter().map(|s| s.to_string()).collect()
    }

    fn on(obj: &str) -> Sel {
        Sel { obj: Some(obj.into()), ..Sel::db(1, "shop") }
    }

    #[test]
    fn shift_click_picks_from_the_anchor_either_way() {
        let down = on("b").click(&names(), 3, Pick::Range);
        assert_eq!(down.picked, ["b", "c", "d"]);
        assert_eq!(down.obj.as_deref(), Some("b"));
        let up = down.click(&names(), 0, Pick::Range);
        assert_eq!(up.picked, ["a", "b"]);
    }

    #[test]
    fn shift_click_without_anchor_picks_one() {
        let s = Sel::db(1, "shop").click(&names(), 2, Pick::Range);
        assert_eq!((s.obj.as_deref(), s.picked.len()), (Some("c"), 0));
    }

    #[test]
    fn ctrl_click_adds_and_removes() {
        let s = on("a").click(&names(), 2, Pick::Toggle);
        assert_eq!(s.picked, ["a", "c"]);
        let back = s.click(&names(), 2, Pick::Toggle);
        assert_eq!((back.obj.as_deref(), back.picked.len()), (Some("a"), 0));
        let none = back.click(&names(), 0, Pick::Toggle);
        assert_eq!((none.obj, none.picked.len()), (None, 0));
    }

    #[test]
    fn plain_click_drops_the_picked_set() {
        let s = on("a").pick_all(&names()).click(&names(), 4, Pick::Only);
        assert_eq!((s.obj.as_deref(), s.picked.len()), (Some("e"), 0));
        assert!(s.holds("e") && !s.holds("a"));
    }

    #[test]
    fn select_all_keeps_the_anchor_and_holds_everything() {
        let s = on("c").pick_all(&names());
        assert_eq!(s.obj.as_deref(), Some("c"));
        assert!(names().iter().all(|n| s.holds(n)));
        assert_eq!(s.picked_names().len(), 5);
        assert_eq!(Sel::db(1, "shop").pick_all(&names()).obj.as_deref(), Some("a"));
    }

    #[test]
    fn a_band_picks_its_span_and_blank_clicks_clear() {
        let s = on("a").pick_span(&names(), 1, 3);
        assert_eq!((s.obj.as_deref(), s.picked.clone()), (Some("b"), vec!["b".to_string(), "c".to_string(), "d".to_string()]));
        assert_eq!(s.pick_span(&names(), 2, 9), s);
        let none = s.unpick();
        assert_eq!((none.obj, none.picked.len(), none.db.as_deref()), (None, 0, Some("shop")));
    }

    #[test]
    fn hidden_objects_leave_the_picked_set() {
        let s = on("a").pick_all(&names());
        assert_eq!(s.keep_listed(&names()), None);
        let kept = s.keep_listed(&["c".to_string(), "d".to_string()]).expect("changed");
        assert_eq!((kept.obj.as_deref(), kept.picked.clone()), (Some("c"), vec!["c".to_string(), "d".to_string()]));
        let one = s.keep_listed(&["d".to_string()]).expect("changed");
        assert_eq!((one.obj.as_deref(), one.picked.len()), (Some("d"), 0));
    }
}
