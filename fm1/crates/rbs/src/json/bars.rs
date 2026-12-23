//! The Song Editor's clipboard document (task-387, docs/song_json.md section 7,
//! `schema/bars-v1.json`): bars of the pattern tracks, each a pattern or none.

use super::{
    DEVICES, JsonError, Refused, SCHEMA_BASE, bad, bank_index, bank_name, join, object,
    parse_strict, shown,
};

/// The `"$schema"` of the bars document.
pub const BARS_SCHEMA: &str = "https://pingw33n.github.io/OpenRB-338/schema/bars-v1.json";
/// The most bars of a document, a song's.
pub const MAX_BARS: usize = 999;
/// A bar without a pattern.
const NONE: &str = "-";

/// Bars of the pattern tracks (303-1, 303-2, 808, 909): per track the pattern (0..=31) of each
/// bar, `None` where the section is off, or `None` for a track that is not in it. Every track
/// in it has the same number of bars, 1 to [`MAX_BARS`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bars(pub [Option<Vec<Option<u8>>>; 4]);

impl Bars {
    /// The number of bars.
    pub fn len(&self) -> usize {
        self.0.iter().flatten().next().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The clipboard text of `bars`.
pub fn bars_text(bars: &Bars) -> String {
    let tracks: Vec<String> = DEVICES
        .iter()
        .zip(&bars.0)
        .filter_map(|(name, t)| {
            let names: Vec<String> = t
                .as_ref()?
                .iter()
                .map(|p| p.map_or(NONE.into(), bank_name))
                .collect();
            Some(format!("    \"{name}\": \"{}\"", names.join(" ")))
        })
        .collect();
    format!(
        "{{\n  \"$schema\": \"{BARS_SCHEMA}\",\n  \"tracks\": {{\n{}\n  }}\n}}\n",
        tracks.join(",\n")
    )
}

/// Whether `text` says it is a bars document of any version.
pub fn is_bars(text: &str) -> bool {
    let v: Option<serde_json::Value> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok();
    v.as_ref()
        .and_then(|v| v.get("$schema")?.as_str())
        .is_some_and(|s| s.starts_with(&format!("{SCHEMA_BASE}bars-v")))
}

/// Reads a bars document; [`Refused::NotPattern`] for any other text.
pub fn read_bars(text: &str) -> Result<Bars, Refused> {
    if !is_bars(text) {
        return Err(Refused::NotPattern);
    }
    read(text).map_err(|e| Refused::Invalid(e.to_string()))
}

fn read(text: &str) -> Result<Bars, JsonError> {
    let v = parse_strict(text)?;
    let m = object(&v, "", &["$schema", "tracks"])?;
    if m["$schema"] != BARS_SCHEMA {
        let s = m["$schema"].as_str().unwrap_or_default();
        return bad(
            "",
            format!(
                "{} is not supported (this program reads bars-v1)",
                s.trim_start_matches(SCHEMA_BASE).trim_end_matches(".json")
            ),
        );
    }
    let Some(tracks) = m.get("tracks") else {
        return bad("", "no \"tracks\"");
    };
    let tracks = object(tracks, "/tracks", &DEVICES)?;
    let mut bars = Bars::default();
    let mut len = None;
    for (i, name) in DEVICES.iter().enumerate() {
        let Some(t) = tracks.get(*name) else {
            continue;
        };
        let path = join("/tracks", name);
        let Some(s) = t.as_str() else {
            return bad(
                &path,
                format!("must be a string such as \"A1 A1 - B2\", not {}", shown(t)),
            );
        };
        let mut cells = Vec::new();
        for w in s.split_ascii_whitespace() {
            cells.push(match bank_index(w) {
                None if w != NONE => {
                    let w: String = w.chars().take(40).collect();
                    let n = cells.len() + 1;
                    return bad(&path, format!("bar {n} must be A1 to D8 or -, not \"{w}\""));
                }
                p => p,
            });
        }
        if cells.is_empty() || cells.len() > MAX_BARS {
            return bad(
                &path,
                format!("must have 1 to {MAX_BARS} bars, not {}", cells.len()),
            );
        }
        if *len.get_or_insert(cells.len()) != cells.len() {
            return bad(&path, "every track must have the same number of bars");
        }
        bars.0[i] = Some(cells);
    }
    if len.is_none() {
        return bad("/tracks", "must have a track");
    }
    Ok(bars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(tracks: &str) -> String {
        format!("{{\"$schema\": \"{BARS_SCHEMA}\", \"tracks\": {{{tracks}}}}}")
    }

    #[test]
    fn the_text_reads_back() {
        let bars = Bars([
            Some(vec![Some(0), Some(0), None, Some(31)]),
            None,
            Some(vec![None; 4]),
            None,
        ]);
        let text = bars_text(&bars);
        assert_eq!(
            text,
            format!(
                "{{\n  \"$schema\": \"{BARS_SCHEMA}\",\n  \"tracks\": {{\n    \
                 \"303-1\": \"A1 A1 - D8\",\n    \"808\": \"- - - -\"\n  }}\n}}\n"
            )
        );
        assert_eq!(read_bars(&text), Ok(bars));
    }

    #[test]
    fn other_texts_are_refused() {
        for t in ["", "x", "{}", "[]", "{\"$schema\": 1}", "{\"steps\": []}"] {
            assert_eq!(read_bars(t), Err(Refused::NotPattern), "{t}");
        }
        let long = format!("\"909\": \"{}\"", "A1 ".repeat(1000));
        for (t, why) in [
            (doc(""), "/tracks: must have a track"),
            (doc("\"x\": \"A1\""), "/tracks: unknown key \"x\""),
            (doc("\"808\": 1"), "/tracks/808: must be a string"),
            (doc("\"808\": \"\""), "/tracks/808: must have 1 to 999 bars"),
            (doc("\"808\": \"A1 E1\""), "/tracks/808: bar 2 must be"),
            (doc(&long), "/tracks/909: must have 1 to 999 bars, not 1000"),
            (
                doc("\"808\": \"A1\", \"909\": \"A1 A2\""),
                "/tracks/909: every",
            ),
            (doc("\"808\": \"A1\", \"808\": \"A1\""), "not valid JSON"),
            (doc("\"808\": \"A1\"").replace("v1", "v2"), "bars-v2 is not"),
        ] {
            match read_bars(&t) {
                Err(Refused::Invalid(e)) => assert!(e.contains(why), "{e}: {why}"),
                r => panic!("{t}: {r:?}"),
            }
        }
    }
}
