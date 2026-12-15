//! The order list: how many orders a service phase draws and what can be
//! ordered, with weights. See docs/design/first-service.md section 2.

use crate::data_error::{DataError, DataErrorKind, DataFile};
use crate::items::Items;

const DEFAULT_ORDERS: &str = include_str!("../../../data/orders.toml");

/// One orderable item and its draw weight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrderEntry {
    pub item: String,
    pub weight: u32,
}

/// `data/orders.toml`. `entries` keeps table order so draws are stable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OrdersConfig {
    pub count: u32,
    /// Seconds the result panel stays up over the new day. At least 1.
    pub result_seconds: u32,
    pub entries: Vec<OrderEntry>,
}

fn err(kind: DataErrorKind) -> DataError {
    DataError::new(DataFile::Orders, kind)
}

fn bad(entry: &str, problem: &str) -> DataError {
    err(DataErrorKind::BadEntry {
        entry: entry.into(),
        problem: problem.into(),
    })
}

impl OrdersConfig {
    /// The shipped file, checked against the shipped items.
    pub fn default_orders() -> Result<OrdersConfig, DataError> {
        OrdersConfig::from_toml(DEFAULT_ORDERS, &Items::default_items())
    }

    pub fn from_toml(text: &str, items: &Items) -> Result<OrdersConfig, DataError> {
        let root: toml::Value =
            toml::from_str(text).map_err(|e| err(DataErrorKind::Parse(e.to_string())))?;
        let count = root
            .get("count")
            .ok_or_else(|| err(DataErrorKind::MissingKey("count".into())))?
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
            .ok_or_else(|| bad("count", "must be an integer of at least 1"))?;
        let result_seconds = root
            .get("result_seconds")
            .ok_or_else(|| err(DataErrorKind::MissingKey("result_seconds".into())))?
            .as_integer()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n >= 1)
            .ok_or_else(|| bad("result_seconds", "must be an integer of at least 1"))?;
        let list = root
            .get("order")
            .and_then(|o| o.as_array())
            .filter(|a| !a.is_empty())
            .ok_or_else(|| err(DataErrorKind::MissingKey("order".into())))?;
        let mut entries = Vec::new();
        for (i, o) in list.iter().enumerate() {
            let item = o
                .get("item")
                .and_then(|v| v.as_str())
                .ok_or_else(|| bad(&format!("order {}", i + 1), "missing `item`"))?;
            if !items.has_item(item) {
                return Err(err(DataErrorKind::UnknownItem {
                    entry: format!("order {}", i + 1),
                    item: item.into(),
                }));
            }
            let weight = o
                .get("weight")
                .and_then(|v| v.as_integer())
                .and_then(|w| u32::try_from(w).ok())
                .filter(|&w| w >= 1)
                .ok_or_else(|| bad(item, "`weight` must be a positive integer"))?;
            entries.push(OrderEntry {
                item: item.into(),
                weight,
            });
        }
        Ok(OrdersConfig {
            count,
            result_seconds,
            entries,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_error::test_support::{
        assert_bad_entry, assert_missing_key, assert_parse_error, assert_unknown_item,
    };

    fn load(text: &str) -> Result<OrdersConfig, DataError> {
        OrdersConfig::from_toml(text, &Items::default_items())
    }

    #[test]
    fn shipped_file_loads_in_table_order() {
        let c = OrdersConfig::default_orders().unwrap();
        assert_eq!(c.count, 3);
        assert_eq!(c.result_seconds, 8);
        let names: Vec<_> = c.entries.iter().map(|e| e.item.as_str()).collect();
        assert_eq!(names, ["raw_salmon", "raw_mackerel", "wheat"]);
        assert!(c.entries.iter().all(|e| e.weight >= 1));
    }

    #[test]
    fn unknown_item_is_rejected() {
        let e = load("count = 1\nresult_seconds = 8\n[[order]]\nitem = \"gold\"\nweight = 1\n")
            .unwrap_err();
        assert!(e.to_string().starts_with("orders.toml: "));
        assert_unknown_item(e, DataFile::Orders, "order 1", "gold");
    }

    #[test]
    fn non_positive_weight_is_rejected() {
        for w in ["0", "-2"] {
            let t = format!(
                "count = 1\nresult_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = {w}\n"
            );
            assert_bad_entry(load(&t).unwrap_err(), DataFile::Orders, "wheat", "weight");
        }
    }

    #[test]
    fn count_below_one_is_rejected() {
        let t = "count = 0\nresult_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = 1\n";
        assert_bad_entry(
            load(t).unwrap_err(),
            DataFile::Orders,
            "count",
            "at least 1",
        );
    }

    #[test]
    fn bad_result_seconds_is_rejected() {
        for v in ["0", "-1", "2.5", "\"x\""] {
            let t = format!(
                "count = 1\nresult_seconds = {v}\n[[order]]\nitem = \"wheat\"\nweight = 1\n"
            );
            assert_bad_entry(
                load(&t).unwrap_err(),
                DataFile::Orders,
                "result_seconds",
                "at least 1",
            );
        }
        assert_missing_key(
            load("count = 1\n[[order]]\nitem = \"wheat\"\nweight = 1\n").unwrap_err(),
            DataFile::Orders,
            "result_seconds",
        );
    }

    #[test]
    fn missing_and_malformed_data() {
        assert_missing_key(
            load("result_seconds = 8\n[[order]]\nitem = \"wheat\"\nweight = 1\n").unwrap_err(),
            DataFile::Orders,
            "count",
        );
        assert_missing_key(
            load("count = 1\nresult_seconds = 8\n").unwrap_err(),
            DataFile::Orders,
            "order",
        );
        assert_parse_error(load("[").unwrap_err(), DataFile::Orders);
    }
}
