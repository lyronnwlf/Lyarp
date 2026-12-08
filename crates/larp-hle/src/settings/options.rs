//! The launcher's `options.ini`, beside the package's `data` folder: what
//! `launch.ps1` starts the game with, read at each launch. The larp menu
//! changes its two keys, one line each, keeping every other line; the script
//! refuses a key or a value it does not know, so none is added to those it
//! has.

use std::path::Path;

pub(super) struct Key {
    pub key: &'static str,
    pub label: &'static str,
    pub about: &'static str,
    pub default: &'static str,
    pub values: &'static [&'static str],
}

/// The keys `launch.ps1` takes, with the values it takes of each.
pub(super) const KEYS: [Key; 2] = [
    Key {
        key: "frame_rate",
        label: "Frame rate",
        about: "Frames a second the game aims for. It wins over the frame-rate cap under Graphics.",
        default: "60",
        values: &["30", "40", "60"],
    },
    Key {
        key: "stream_budget",
        label: "Stream budget (MB)",
        about: "The game's budget for streamed textures and geometry. Lower it for a card whose memory fills; too low and textures load and drop in turn.",
        default: "default",
        values: &["default", "1500", "2000", "2500", "3000", "3500", "4000", "5000", "6000"],
    },
];

pub(super) fn key(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.key == name)
}

pub(super) struct Options(String);

/// A line's key and value, if it sets one (`;` and `#` begin comments).
fn entry(line: &str) -> Option<(&str, &str)> {
    let text = line.split([';', '#']).next().unwrap_or("");
    let (key, value) = text.split_once('=')?;
    Some((key.trim(), value.trim()))
}

impl Options {
    pub(super) fn read(path: &Path) -> Option<Options> {
        std::fs::read_to_string(path).ok().map(Options)
    }

    /// The value of `key`'s last line.
    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.0.lines().filter_map(entry).filter(|e| e.0.eq_ignore_ascii_case(key)).map(|e| e.1).next_back()
    }

    /// The text with `key`'s last line set to `value` (a line added at the
    /// end if it has none), every other line and the line endings as they
    /// were.
    fn with(&self, key: &str, value: &str) -> String {
        let end = if self.0.contains("\r\n") { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = self.0.lines().map(str::to_owned).collect();
        let line = format!("{key} = {value}");
        match lines.iter().rposition(|l| entry(l).is_some_and(|e| e.0.eq_ignore_ascii_case(key))) {
            Some(i) => {
                // A comment after the value stays.
                let comment = lines[i].find([';', '#']).map(|at| format!(" {}", &lines[i][at..]));
                lines[i] = line + &comment.unwrap_or_default();
            }
            None => lines.push(line),
        }
        lines.join(end) + end
    }
}

/// Writes `value` for `key` into the file at `path`, which has to be there.
pub(super) fn write(path: &Path, key: &str, value: &str) -> std::io::Result<()> {
    let file = Options(std::fs::read_to_string(path)?);
    super::save(path, &file.with(key, value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_line_changes_and_the_rest_stays() {
        let file = Options("; start\r\n\r\nframe_rate = 60 ; keep\r\n; stream_budget = 1\r\nstream_budget = default\r\n".to_owned());
        assert_eq!(file.get("frame_rate"), Some("60"));
        assert_eq!(file.get("stream_budget"), Some("default"));
        assert_eq!(
            file.with("frame_rate", "30"),
            "; start\r\n\r\nframe_rate = 30 ; keep\r\n; stream_budget = 1\r\nstream_budget = default\r\n"
        );
        assert_eq!(Options("a = 1\n".to_owned()).with("frame_rate", "40"), "a = 1\nframe_rate = 40\n");
    }

    #[test]
    fn every_default_is_a_value() {
        for key in &KEYS {
            assert!(key.values.contains(&key.default), "{}", key.key);
        }
    }
}
