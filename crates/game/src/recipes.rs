//! Processing recipes (docs/design/cooking-stations.md Phase D, section 4.1).
//!
//! `data/recipes.toml` lists `[[process]]` entries: one input item on a
//! surface station becomes one output item, by knife presses (`work`) or by
//! waiting (`timed`). Nothing here applies a recipe.

use std::sync::OnceLock;

use crate::data_error::{DataError, DataErrorKind, DataFile};
use crate::items::Items;
use crate::stations::StationKinds;

const DEFAULT_RECIPES: &str = include_str!("../../../data/recipes.toml");

/// How a recipe is carried out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// This many knife presses.
    Work(u32),
    /// This many game ticks.
    Timed(u32),
}

/// One `[[process]]` entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub station: String,
    pub input: String,
    pub output: String,
    pub mode: Mode,
}

/// The recipe table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipes {
    processes: Vec<Process>,
}

impl Recipes {
    /// The shipped table from `data/recipes.toml`, checked against the
    /// shipped items and stations.
    pub fn default_from_data() -> Result<Recipes, DataError> {
        Recipes::parse(
            DEFAULT_RECIPES,
            &Items::default_items(),
            StationKinds::shipped(),
        )
    }

    /// The shipped table, parsed once.
    pub fn shipped() -> &'static Recipes {
        static RECIPES: OnceLock<Recipes> = OnceLock::new();
        RECIPES
            .get_or_init(|| Recipes::default_from_data().expect("data/recipes.toml must be valid"))
    }

    /// Parse recipe text. A top-level `dish` key belongs to a later phase and
    /// is ignored.
    pub fn parse(text: &str, items: &Items, stations: &StationKinds) -> Result<Recipes, DataError> {
        let err = |kind| DataError::new(DataFile::Recipes, kind);
        let bad = |entry: &str, problem: &str| {
            err(DataErrorKind::BadEntry {
                entry: entry.into(),
                problem: problem.into(),
            })
        };
        let root: toml::Value = text
            .parse()
            .map_err(|e: toml::de::Error| err(DataErrorKind::Parse(e.to_string())))?;
        let tables = root
            .get("process")
            .and_then(|v| v.as_array())
            .ok_or_else(|| err(DataErrorKind::MissingKey("process".into())))?;
        let mut processes: Vec<Process> = Vec::new();
        for (i, t) in tables.iter().enumerate() {
            let label = format!("process {i}");
            let t = t.as_table().ok_or_else(|| bad(&label, "must be a table"))?;
            let text_field = |key: &str, entry: &str| -> Result<String, DataError> {
                match t.get(key) {
                    Some(v) => v
                        .as_str()
                        .map(str::to_string)
                        .ok_or_else(|| bad(entry, &format!("`{key}` must be a string"))),
                    None => Err(bad(entry, &format!("missing `{key}`"))),
                }
            };
            let station = text_field("station", &label)?;
            let input = text_field("input", &label)?;
            let entry = format!("{station} {input}");
            let output = text_field("output", &entry)?;
            let mode_name = text_field("mode", &entry)?;
            if let Some(key) = t.keys().find(|k| {
                !["station", "input", "output", "mode", "work", "ticks"].contains(&k.as_str())
            }) {
                return Err(bad(&entry, &format!("unknown field `{key}`")));
            }
            if !stations.is_station(&station) {
                return Err(bad(&entry, &format!("`{station}` is not a station")));
            }
            if !stations.holds_on_top(&station) {
                return Err(bad(
                    &entry,
                    &format!("`{station}` is not a surface station"),
                ));
            }
            for item in [&input, &output] {
                if !items.has_item(item) {
                    return Err(err(DataErrorKind::UnknownItem {
                        entry: entry.clone(),
                        item: item.clone(),
                    }));
                }
            }
            let count = |key: &str| -> Result<Option<u32>, DataError> {
                match t.get(key) {
                    None => Ok(None),
                    Some(v) => match v.as_integer() {
                        Some(n) if n >= 1 && n <= i64::from(u32::MAX) => Ok(Some(n as u32)),
                        _ => Err(bad(&entry, &format!("`{key}` must be at least 1"))),
                    },
                }
            };
            let (work, ticks) = (count("work")?, count("ticks")?);
            let mode = match (mode_name.as_str(), work, ticks) {
                ("work", Some(w), None) => Mode::Work(w),
                ("work", None, _) => return Err(bad(&entry, "mode work needs `work`")),
                ("work", _, Some(_)) => return Err(bad(&entry, "mode work takes no `ticks`")),
                ("timed", None, Some(n)) => Mode::Timed(n),
                ("timed", _, None) => return Err(bad(&entry, "mode timed needs `ticks`")),
                ("timed", Some(_), _) => return Err(bad(&entry, "mode timed takes no `work`")),
                _ => return Err(bad(&entry, "`mode` must be `work` or `timed`")),
            };
            if processes
                .iter()
                .any(|p| p.station == station && p.input == input)
            {
                return Err(err(DataErrorKind::Duplicate {
                    kind: "process".into(),
                    name: entry,
                }));
            }
            processes.push(Process {
                station,
                input,
                output,
                mode,
            });
        }
        Ok(Recipes { processes })
    }

    /// The recipe for `input` on `station`, if there is one.
    pub fn lookup(&self, station: &str, input: &str) -> Option<&Process> {
        self.processes
            .iter()
            .find(|p| p.station == station && p.input == input)
    }

    /// The recipe on `station` whose output is `output`, if there is one.
    pub fn produced(&self, station: &str, output: &str) -> Option<&Process> {
        self.processes
            .iter()
            .find(|p| p.station == station && p.output == output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_error::test_support::*;

    fn parse(text: &str) -> Result<Recipes, DataError> {
        Recipes::parse(text, &Items::default_items(), StationKinds::shipped())
    }

    fn entry(station: &str, input: &str, output: &str, rest: &str) -> String {
        format!(
            "[[process]]\nstation = \"{station}\"\ninput = \"{input}\"\noutput = \"{output}\"\n{rest}\n"
        )
    }

    fn block(rest: &str) -> String {
        entry("butcher_block", "raw_salmon", "salmon_slices", rest)
    }

    #[test]
    fn shipped_file_loads_and_looks_up() {
        let r = Recipes::shipped();
        let p = r.lookup("butcher_block", "raw_salmon").unwrap();
        assert_eq!(p.output, "salmon_slices");
        assert!(matches!(p.mode, Mode::Work(n) if n >= 1));
        assert!(r.lookup("butcher_block", "cucumber").is_some());
        let rice = r.lookup("griddle", "rice_grains").unwrap();
        assert!(matches!(rice.mode, Mode::Timed(n) if n >= 1));
        assert!(r.lookup("griddle", "raw_salmon").is_none());
        assert!(r.lookup("counter", "cucumber").is_none());
    }

    #[test]
    fn dish_key_is_ignored() {
        let text = format!("dish = []\n{}", block("mode = \"work\"\nwork = 1"));
        assert!(parse(&text).is_ok());
    }

    #[test]
    fn bad_toml_and_missing_table() {
        assert_parse_error(parse("[[process").unwrap_err(), DataFile::Recipes);
        assert_missing_key(parse("x = 1").unwrap_err(), DataFile::Recipes, "process");
    }

    #[test]
    fn unknown_station() {
        let t = entry(
            "sink",
            "raw_salmon",
            "salmon_slices",
            "mode = \"work\"\nwork = 1",
        );
        assert_bad_entry(
            parse(&t).unwrap_err(),
            DataFile::Recipes,
            "sink raw_salmon",
            "not a station",
        );
    }

    #[test]
    fn non_surface_station() {
        let t = entry(
            "chest",
            "raw_salmon",
            "salmon_slices",
            "mode = \"work\"\nwork = 1",
        );
        assert_bad_entry(
            parse(&t).unwrap_err(),
            DataFile::Recipes,
            "chest raw_salmon",
            "surface",
        );
    }

    #[test]
    fn unknown_items() {
        let t = entry(
            "counter",
            "nope",
            "salmon_slices",
            "mode = \"work\"\nwork = 1",
        );
        assert_unknown_item(
            parse(&t).unwrap_err(),
            DataFile::Recipes,
            "counter nope",
            "nope",
        );
        let t = entry("counter", "raw_salmon", "nope", "mode = \"work\"\nwork = 1");
        assert_unknown_item(
            parse(&t).unwrap_err(),
            DataFile::Recipes,
            "counter raw_salmon",
            "nope",
        );
    }

    #[test]
    fn mode_and_amounts() {
        let name = "butcher_block raw_salmon";
        let cases = [
            ("mode = \"work\"", "needs `work`"),
            ("mode = \"work\"\nwork = 0", "at least 1"),
            ("mode = \"work\"\nwork = 1\nticks = 5", "no `ticks`"),
            ("mode = \"work\"\nticks = 5", "needs `work`"),
            ("mode = \"timed\"", "needs `ticks`"),
            ("mode = \"timed\"\nticks = 0", "at least 1"),
            ("mode = \"timed\"\nticks = 5\nwork = 1", "no `work`"),
            ("mode = \"timed\"\nwork = 1", "needs `ticks`"),
            ("mode = \"bake\"\nwork = 1", "`work` or `timed`"),
            ("work = 1", "missing `mode`"),
            ("mode = \"work\"\nwork = 1\nextra = 1", "unknown field"),
        ];
        for (rest, problem) in cases {
            assert_bad_entry(
                parse(&block(rest)).unwrap_err(),
                DataFile::Recipes,
                name,
                problem,
            );
        }
    }

    #[test]
    fn duplicate_station_and_input() {
        let one = block("mode = \"work\"\nwork = 1");
        let t = format!("{one}{one}");
        let e = parse(&t).unwrap_err();
        assert_eq!(
            e.kind,
            DataErrorKind::Duplicate {
                kind: "process".into(),
                name: "butcher_block raw_salmon".into()
            }
        );
        assert!(e.to_string().starts_with("recipes.toml: "));
    }

    #[test]
    fn same_input_on_two_stations_is_fine() {
        let a = block("mode = \"work\"\nwork = 1");
        let b = entry(
            "counter",
            "raw_salmon",
            "salmon_slices",
            "mode = \"work\"\nwork = 1",
        );
        assert!(parse(&format!("{a}{b}")).is_ok());
    }
}
