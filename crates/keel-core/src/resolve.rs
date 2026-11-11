//! Matching completion lines to habit definitions. See section 7 of spec/FORMAT.md.
//!
//! A line that matches no habit is an orphan: data whose meaning was lost, not garbage. Orphans
//! are surfaced and never deleted, rewritten, or reinterpreted.

use std::collections::HashMap;

use crate::daily::{Entry, split_note};
use crate::habit::{Habit, habit_keys, normalise_key};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedEntry<'h> {
    pub habit: &'h Habit,
    pub entry: Entry,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Orphan {
    pub entry: Entry,
    /// The name we failed to match, for display.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolution<'h> {
    pub matched: Vec<ResolvedEntry<'h>>,
    pub orphans: Vec<Orphan>,
}

/// First definition wins; duplicates are reported separately by `find_duplicate_keys`.
fn build_habit_index(habits: &[Habit]) -> HashMap<String, &Habit> {
    let mut index = HashMap::new();
    for habit in habits {
        for key in habit_keys(habit) {
            index.entry(key).or_insert(habit);
        }
    }
    index
}

/// Try the entry's full text first, then the text with a trailing note split off. Doing it in
/// that order means a habit whose own name contains a dash or colon still resolves correctly.
pub fn resolve_entries<'h>(entries: &[Entry], habits: &'h [Habit]) -> Resolution<'h> {
    let index = build_habit_index(habits);
    let mut resolution = Resolution {
        matched: Vec::new(),
        orphans: Vec::new(),
    };
    for entry in entries {
        if let Some(&habit) = index.get(&normalise_key(&entry.raw_text)) {
            resolution.matched.push(ResolvedEntry {
                habit,
                entry: entry.clone(),
                note: None,
            });
            continue;
        }
        let (name, note) = split_note(&entry.raw_text);
        match index.get(&normalise_key(&name)) {
            Some(&habit) => {
                resolution.matched.push(ResolvedEntry {
                    habit,
                    entry: entry.clone(),
                    note,
                });
            }
            None => {
                let orphan = Orphan {
                    entry: entry.clone(),
                    name: entry.raw_text.clone(),
                };
                resolution.orphans.push(orphan);
            }
        }
    }
    resolution
}
