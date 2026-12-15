//! Open orders and the day's tally (docs/design/first-service.md section 2
//! Orders, reconciliation notes 3 and 4).
//!
//! Orders belong to the anchorage the raft is at, keyed by level id in an
//! ordered map so the world hash and replays are stable. `served` and
//! `asked` are the day's tally across anchorages: what `day_ended` reports.
//! Nothing here reads the clock or the wall; the caller draws on the service
//! edge with its own RNG stream.

use std::collections::BTreeMap;

use crate::orders_config::{OrderEntry, OrdersConfig};
use crate::replay::Fnv;
use crate::rng::Rng;

/// One open order: the name of what was asked for (an item in Phase A).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Order {
    pub item: String,
}

/// A finished day's tally: orders served out of orders asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DayResult {
    pub served: u32,
    pub asked: u32,
}

/// The open orders per anchorage and the day's counts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Orders {
    open: BTreeMap<String, Vec<Order>>,
    served: u32,
    asked: u32,
    last: Option<DayResult>,
}

impl Orders {
    pub fn new() -> Orders {
        Orders::default()
    }

    /// The open orders at `anchorage`, oldest first.
    pub fn open(&self, anchorage: &str) -> &[Order] {
        self.open.get(anchorage).map_or(&[], Vec::as_slice)
    }

    pub fn served(&self) -> u32 {
        self.served
    }

    pub fn asked(&self) -> u32 {
        self.asked
    }

    /// The last finished day's result; None before the first `end_day`.
    pub fn last_result(&self) -> Option<DayResult> {
        self.last
    }

    /// End the day: report its tally, drop every open order (those still
    /// open were already counted as asked; none carry over), zero the
    /// counts and remember the result.
    pub fn end_day(&mut self) -> DayResult {
        let result = DayResult {
            served: self.served,
            asked: self.asked,
        };
        self.open.clear();
        self.served = 0;
        self.asked = 0;
        self.last = Some(result);
        result
    }

    /// Draw `n` orders by weight from `config` with `rng`, append them as
    /// open at `anchorage` and count them as asked. Returns the drawn orders
    /// in draw order, for the `order_opened` events.
    pub fn draw(
        &mut self,
        anchorage: &str,
        config: &OrdersConfig,
        n: u32,
        rng: &mut Rng,
    ) -> Vec<Order> {
        let drawn: Vec<Order> = (0..n)
            .map(|_| Order {
                item: draw_entry(config, rng).item.clone(),
            })
            .collect();
        self.open
            .entry(anchorage.to_string())
            .or_default()
            .extend(drawn.iter().cloned());
        self.asked += n;
        drawn
    }

    /// Close the first open order at `anchorage` for `item`. Returns whether
    /// one matched; when none does nothing changes.
    pub fn serve(&mut self, anchorage: &str, item: &str) -> bool {
        let Some(list) = self.open.get_mut(anchorage) else {
            return false;
        };
        let Some(i) = list.iter().position(|o| o.item == item) else {
            return false;
        };
        list.remove(i);
        self.served += 1;
        true
    }

    /// FNV-1a 64 of the whole state (counts, the last day's result, then
    /// each anchorage's open list in map order), for folding into the world hash.
    pub fn state_hash(&self) -> u64 {
        let mut h = Fnv::new();
        h.u64(u64::from(self.served));
        h.u64(u64::from(self.asked));
        match self.last {
            None => h.u64(0),
            Some(r) => {
                h.u64(1);
                h.u64(u64::from(r.served));
                h.u64(u64::from(r.asked));
            }
        }
        for (anchorage, list) in &self.open {
            h.str(anchorage);
            h.u64(list.len() as u64);
            for o in list {
                h.str(&o.item);
            }
        }
        h.finish()
    }
}

/// One weighted pick from `config.entries`, walked in table order so the
/// result for a given roll is stable. Weights are at least 1 (the loader
/// checks), so the total is positive; totals past `i32::MAX` are clamped.
pub fn draw_entry<'a>(config: &'a OrdersConfig, rng: &mut Rng) -> &'a OrderEntry {
    let total: u64 = config.entries.iter().map(|e| u64::from(e.weight)).sum();
    let top = i32::try_from(total.saturating_sub(1)).unwrap_or(i32::MAX);
    let mut roll = u64::try_from(rng.range(0, top)).unwrap_or(0);
    for e in &config.entries {
        if roll < u64::from(e.weight) {
            return e;
        }
        roll -= u64::from(e.weight);
    }
    config.entries.last().expect("orders.toml has an entry")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::Items;

    const V0: &str = "v0";

    fn config() -> OrdersConfig {
        OrdersConfig::default_orders().unwrap()
    }

    fn weighted(text: &str) -> OrdersConfig {
        OrdersConfig::from_toml(text, &Items::default_items()).unwrap()
    }

    fn names(orders: &[Order]) -> Vec<&str> {
        orders.iter().map(|o| o.item.as_str()).collect()
    }

    #[test]
    fn a_draw_of_n_opens_n_orders_and_counts_them_asked() {
        let mut o = Orders::new();
        assert_eq!((o.open(V0), o.asked(), o.served()), (&[][..], 0, 0));
        let drawn = o.draw(V0, &config(), 3, &mut Rng::new(1));
        assert_eq!(drawn.len(), 3);
        assert_eq!(o.open(V0), drawn.as_slice());
        assert_eq!((o.asked(), o.served()), (3, 0));
        // A second draw appends, in order.
        let more = o.draw(V0, &config(), 2, &mut Rng::new(2));
        assert_eq!(o.open(V0).len(), 5);
        assert_eq!(&o.open(V0)[3..], more.as_slice());
        assert_eq!(o.asked(), 5);
        // Every order names a configured item.
        let c = config();
        let allowed: Vec<&str> = c.entries.iter().map(|e| e.item.as_str()).collect();
        assert!(o
            .open(V0)
            .iter()
            .all(|d| allowed.contains(&d.item.as_str())));
    }

    #[test]
    fn same_seed_gives_identical_orders_and_seeds_can_differ() {
        let c = config();
        let run = |seed: u64| {
            let mut o = Orders::new();
            o.draw(V0, &c, 6, &mut Rng::new(seed));
            o
        };
        assert_eq!(run(7), run(7));
        assert!((0..20u64).any(|s| run(s).open(V0) != run(s + 1).open(V0)));
    }

    #[test]
    fn draws_follow_the_weights_in_table_order() {
        let c = weighted(
            "count = 1\nresult_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = 3\n\
             [[order]]\nitem = \"raw_salmon\"\nweight = 1\n",
        );
        let mut rng = Rng::new(3);
        let n = 40_000;
        let wheat = (0..n)
            .filter(|_| draw_entry(&c, &mut rng).item == "wheat")
            .count();
        let expect = n * 3 / 4;
        assert!(
            wheat > expect * 97 / 100 && wheat < expect * 103 / 100,
            "{wheat}"
        );
        // A single entry is always drawn.
        let one =
            weighted("count = 1\nresult_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = 5\n");
        assert!((0..100).all(|_| draw_entry(&one, &mut rng).item == "wheat"));
    }

    #[test]
    fn serve_closes_the_first_match_only() {
        let c = weighted(
            "count = 1\nresult_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = 1\n\
             [[order]]\nitem = \"raw_salmon\"\nweight = 1\n",
        );
        let mut o = Orders::new();
        let mut rng = Rng::new(11);
        while names(o.open(V0)) != ["wheat", "raw_salmon", "wheat"] {
            o = Orders::new();
            o.draw(V0, &c, 3, &mut rng);
        }
        assert!(o.serve(V0, "wheat"));
        assert_eq!(names(o.open(V0)), ["raw_salmon", "wheat"]);
        assert_eq!((o.served(), o.asked()), (1, 3));
        assert!(o.serve(V0, "wheat"));
        assert_eq!(names(o.open(V0)), ["raw_salmon"]);
        assert!(o.serve(V0, "raw_salmon"));
        assert!(o.open(V0).is_empty());
        assert_eq!((o.served(), o.asked()), (3, 3));
        assert!(!o.serve(V0, "raw_salmon"));
    }

    #[test]
    fn a_miss_changes_nothing() {
        let mut o = Orders::new();
        o.draw(V0, &config(), 3, &mut Rng::new(5));
        let before = o.clone();
        assert!(!o.serve(V0, "raw_beef"));
        // Another anchorage has no orders, even for an item ordered at v0.
        let ordered = o.open(V0)[0].item.clone();
        assert!(!o.serve("v1", &ordered));
        assert_eq!(o, before);
        assert!(o.open("v1").is_empty());
    }

    fn hash(o: &Orders) -> u64 {
        o.state_hash()
    }

    #[test]
    fn the_hash_follows_the_open_list_and_the_counts() {
        let c = config();
        let mut o = Orders::new();
        let empty = hash(&o);
        assert_eq!(hash(&Orders::new()), empty);
        o.draw(V0, &c, 3, &mut Rng::new(9));
        let drawn = hash(&o);
        assert_ne!(drawn, empty);
        let mut again = Orders::new();
        again.draw(V0, &c, 3, &mut Rng::new(9));
        assert_eq!(hash(&again), drawn);
        let item = o.open(V0)[0].item.clone();
        assert!(o.serve(V0, &item));
        assert_ne!(hash(&o), drawn);
        // Serving every order leaves a state unlike the fresh one: the
        // counts are in the hash too.
        while let Some(first) = o.open(V0).first().cloned() {
            o.serve(V0, &first.item);
        }
        assert_ne!(hash(&o), empty);
    }

    #[test]
    fn end_day_reports_drops_open_orders_and_resets() {
        let mut o = Orders::new();
        assert_eq!(o.last_result(), None);
        o.draw(V0, &config(), 3, &mut Rng::new(4));
        let item = o.open(V0)[0].item.clone();
        assert!(o.serve(V0, &item));
        let r = o.end_day();
        assert_eq!(
            r,
            DayResult {
                served: 1,
                asked: 3
            }
        );
        assert!(o.open(V0).is_empty());
        assert_eq!((o.served(), o.asked()), (0, 0));
        assert_eq!(o.last_result(), Some(r));
        // The next day starts clean and replaces the remembered result.
        assert_eq!(
            o.end_day(),
            DayResult {
                served: 0,
                asked: 0
            }
        );
        assert_eq!(
            o.last_result(),
            Some(DayResult {
                served: 0,
                asked: 0
            })
        );
    }

    #[test]
    fn the_hash_follows_the_remembered_result() {
        let c = config();
        let day = |serve: bool| {
            let mut o = Orders::new();
            o.draw(V0, &c, 2, &mut Rng::new(6));
            if serve {
                let item = o.open(V0)[0].item.clone();
                o.serve(V0, &item);
            }
            o.end_day();
            o
        };
        let (a, b) = (day(false), day(true));
        assert_ne!(hash(&a), hash(&b));
        assert_ne!(hash(&a), hash(&Orders::new()));
        assert_eq!(hash(&a), hash(&day(false)));
    }
}
