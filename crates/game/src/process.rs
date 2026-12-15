//! Station progress (docs/design/cooking-stations.md Phase D, sections 4.2
//! to 4.4).
//!
//! Counts knife presses (work mode) or sim ticks (timed mode) per station
//! cell. Wall time and swell never enter it.

use std::collections::BTreeMap;

use crate::items::ItemInstance;
use crate::recipes::{Mode, Recipes};
use crate::stations::Stations;

/// Where a cell's processing stands after a press or an advance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub done: u32,
    pub total: u32,
    /// The total was reached and the item became its output.
    pub complete: bool,
}

/// Progress of the items being processed, keyed by station cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Processing {
    done: BTreeMap<[i32; 3], u32>,
}

impl Processing {
    pub fn new() -> Processing {
        Processing::default()
    }

    /// One knife press on `cell`. `None` if the item there has no work recipe
    /// on `station` (or the cell is empty).
    pub fn press(
        &mut self,
        stations: &mut Stations,
        cell: [i32; 3],
        station: &str,
        recipes: &Recipes,
    ) -> Option<Step> {
        self.step(stations, cell, station, recipes, false)
    }

    /// One sim tick on `cell`. `None` if the item there has no timed recipe
    /// on `station` (or the cell is empty).
    pub fn advance(
        &mut self,
        stations: &mut Stations,
        cell: [i32; 3],
        station: &str,
        recipes: &Recipes,
    ) -> Option<Step> {
        self.step(stations, cell, station, recipes, true)
    }

    fn step(
        &mut self,
        stations: &mut Stations,
        cell: [i32; 3],
        station: &str,
        recipes: &Recipes,
        timed: bool,
    ) -> Option<Step> {
        let process = recipes.lookup(station, &stations.get(cell)?.item)?;
        let total = match (process.mode, timed) {
            (Mode::Work(n), false) | (Mode::Timed(n), true) => n,
            _ => return None,
        };
        let done = self.done.get(&cell).copied().unwrap_or(0) + 1;
        let complete = done >= total;
        if complete {
            self.done.remove(&cell);
            let output = ItemInstance {
                item: process.output.clone(),
            };
            stations.replace(cell, output);
        } else {
            self.done.insert(cell, done);
        }
        Some(Step {
            done,
            total,
            complete,
        })
    }

    /// (done, total) for `cell` while work is in progress there.
    pub fn progress(
        &self,
        stations: &Stations,
        cell: [i32; 3],
        station: &str,
        recipes: &Recipes,
    ) -> Option<(u32, u32)> {
        let done = *self.done.get(&cell)?;
        let process = recipes.lookup(station, &stations.get(cell)?.item)?;
        let (Mode::Work(total) | Mode::Timed(total)) = process.mode;
        Some((done, total))
    }

    /// Cells with work in progress and their counts, sorted by cell.
    pub fn iter(&self) -> impl Iterator<Item = ([i32; 3], u32)> + '_ {
        self.done.iter().map(|(c, d)| (*c, *d))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(s: &mut Stations, cell: [i32; 3], name: &str) {
        s.put_down(cell, ItemInstance { item: name.into() })
            .unwrap();
    }

    fn name(s: &Stations, cell: [i32; 3]) -> &str {
        &s.get(cell).unwrap().item
    }

    #[test]
    fn slicing_completes_on_the_work_th_press() {
        let r = Recipes::shipped();
        let Mode::Work(work) = r.lookup("butcher_block", "raw_salmon").unwrap().mode else {
            panic!("work recipe");
        };
        let (mut s, mut p) = (Stations::new(), Processing::new());
        put(&mut s, [0, 0, 0], "raw_salmon");
        for n in 1..work {
            let step = p.press(&mut s, [0, 0, 0], "butcher_block", r).unwrap();
            assert_eq!((step.done, step.total, step.complete), (n, work, false));
            assert_eq!(name(&s, [0, 0, 0]), "raw_salmon");
            assert_eq!(
                p.progress(&s, [0, 0, 0], "butcher_block", r),
                Some((n, work))
            );
        }
        let step = p.press(&mut s, [0, 0, 0], "butcher_block", r).unwrap();
        assert!(step.complete);
        assert_eq!(name(&s, [0, 0, 0]), "salmon_slices");
        assert_eq!(p.progress(&s, [0, 0, 0], "butcher_block", r), None);
        assert_eq!(p.iter().count(), 0);
        assert_eq!(p.press(&mut s, [0, 0, 0], "butcher_block", r), None);
    }

    #[test]
    fn timed_item_finishes_once_and_stays() {
        let r = Recipes::shipped();
        let Mode::Timed(ticks) = r.lookup("griddle", "rice_grains").unwrap().mode else {
            panic!("timed recipe");
        };
        let (mut s, mut p) = (Stations::new(), Processing::new());
        put(&mut s, [1, 0, 0], "rice_grains");
        for _ in 1..ticks {
            assert!(!p.advance(&mut s, [1, 0, 0], "griddle", r).unwrap().complete);
            assert_eq!(name(&s, [1, 0, 0]), "rice_grains");
        }
        assert!(p.advance(&mut s, [1, 0, 0], "griddle", r).unwrap().complete);
        for _ in 0..ticks * 2 {
            assert_eq!(p.advance(&mut s, [1, 0, 0], "griddle", r), None);
        }
        assert_eq!(name(&s, [1, 0, 0]), "cooked_rice");
        assert_eq!(p.iter().count(), 0);
    }

    #[test]
    fn modes_do_not_cross() {
        let r = Recipes::shipped();
        let (mut s, mut p) = (Stations::new(), Processing::new());
        put(&mut s, [0, 0, 0], "raw_salmon");
        put(&mut s, [1, 0, 0], "rice_grains");
        assert_eq!(p.advance(&mut s, [0, 0, 0], "butcher_block", r), None);
        assert_eq!(p.press(&mut s, [1, 0, 0], "griddle", r), None);
        assert_eq!(p.press(&mut s, [2, 0, 0], "butcher_block", r), None);
        assert_eq!(p.iter().count(), 0);
    }

    #[test]
    fn progress_is_kept_and_cells_are_independent_and_sorted() {
        let r = Recipes::shipped();
        let (mut s, mut p) = (Stations::new(), Processing::new());
        put(&mut s, [3, 0, 0], "cucumber");
        put(&mut s, [-1, 0, 0], "raw_salmon");
        p.press(&mut s, [3, 0, 0], "butcher_block", r).unwrap();
        p.press(&mut s, [-1, 0, 0], "butcher_block", r).unwrap();
        p.press(&mut s, [-1, 0, 0], "butcher_block", r).unwrap();
        // Other cells' activity does not disturb these.
        assert_eq!(
            p.iter().collect::<Vec<_>>(),
            vec![([-1, 0, 0], 2), ([3, 0, 0], 1)]
        );
    }
}
