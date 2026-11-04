//! Line diffing.
//!
//! A plain longest-common-subsequence diff is used so the UI can show exactly
//! which lines an agent added, removed or changed. Very large inputs fall
//! back to a whole-file replacement rather than allocating a huge table.

use serde::{Deserialize, Serialize};

/// One line in a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DiffLine {
    /// Present in both versions.
    Context { text: String },
    /// Only in the new version.
    Added { text: String },
    /// Only in the old version.
    Removed { text: String },
}

impl DiffLine {
    /// The text of the line.
    pub fn text(&self) -> &str {
        match self {
            DiffLine::Context { text } | DiffLine::Added { text } | DiffLine::Removed { text } => {
                text
            }
        }
    }

    /// The one-character marker used in unified output.
    pub fn marker(&self) -> char {
        match self {
            DiffLine::Context { .. } => ' ',
            DiffLine::Added { .. } => '+',
            DiffLine::Removed { .. } => '-',
        }
    }
}

/// A contiguous block of changed lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffHunk {
    /// Header describing the hunk, e.g. `@@ -1,3 +1,4 @@`.
    pub header: String,
    pub lines: Vec<DiffLine>,
}

/// The full difference between two versions of a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileDiff {
    /// Path relative to the project root.
    pub path: String,
    /// True when the file is binary and no line diff is possible.
    #[serde(default)]
    pub is_binary: bool,
    /// Lines only in the old version.
    #[serde(default)]
    pub removed: usize,
    /// Lines only in the new version.
    #[serde(default)]
    pub added: usize,
    /// The changed blocks.
    #[serde(default)]
    pub hunks: Vec<DiffHunk>,
}

impl FileDiff {
    /// Whether the two versions are identical.
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty() && !self.is_binary
    }

    /// Render the diff in unified format.
    pub fn to_unified(&self) -> String {
        let mut out = String::new();
        for hunk in &self.hunks {
            out.push_str(&hunk.header);
            out.push('\n');
            for line in &hunk.lines {
                out.push(line.marker());
                out.push_str(line.text());
                out.push('\n');
            }
        }
        out
    }
}

/// Maximum number of lines per side before the diff falls back.
const MAX_DIFF_LINES: usize = 4_000;

/// Compute the difference between two texts.
pub fn diff_text(path: &str, before: &str, after: &str) -> FileDiff {
    let old: Vec<&str> = before.lines().collect();
    let new: Vec<&str> = after.lines().collect();

    if old.len() > MAX_DIFF_LINES || new.len() > MAX_DIFF_LINES {
        // Too large for a line diff: report the whole file as replaced.
        let mut lines = Vec::new();
        for line in &old {
            lines.push(DiffLine::Removed {
                text: (*line).to_string(),
            });
        }
        for line in &new {
            lines.push(DiffLine::Added {
                text: (*line).to_string(),
            });
        }
        let hunks = if lines.is_empty() {
            Vec::new()
        } else {
            vec![DiffHunk {
                header: format!("@@ -1,{} +1,{} @@ (whole file)", old.len(), new.len()),
                lines,
            }]
        };
        return FileDiff {
            path: path.to_string(),
            is_binary: false,
            removed: old.len(),
            added: new.len(),
            hunks,
        };
    }

    let ops = diff_ops(&old, &new);
    let hunks = group_hunks(&ops);
    let removed = ops.iter().filter(|op| matches!(op, Op::Remove(_))).count();
    let added = ops.iter().filter(|op| matches!(op, Op::Add(_))).count();

    FileDiff {
        path: path.to_string(),
        is_binary: false,
        removed,
        added,
        hunks,
    }
}

/// A single edit operation.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Keep(String),
    Remove(String),
    Add(String),
}

/// Compute the edit script that turns `old` into `new`.
fn diff_ops(old: &[&str], new: &[&str]) -> Vec<Op> {
    let n = old.len();
    let m = new.len();

    // table[i][j] = LCS length of old[i..] and new[j..]
    let mut table = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i][j] = if old[i] == new[j] {
                table[i + 1][j + 1] + 1
            } else {
                table[i + 1][j].max(table[i][j + 1])
            };
        }
    }

    let mut ops = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if old[i] == new[j] {
            ops.push(Op::Keep(old[i].to_string()));
            i += 1;
            j += 1;
        } else if table[i + 1][j] >= table[i][j + 1] {
            ops.push(Op::Remove(old[i].to_string()));
            i += 1;
        } else {
            ops.push(Op::Add(new[j].to_string()));
            j += 1;
        }
    }
    while i < n {
        ops.push(Op::Remove(old[i].to_string()));
        i += 1;
    }
    while j < m {
        ops.push(Op::Add(new[j].to_string()));
        j += 1;
    }
    ops
}

/// Group the edit script into hunks with surrounding context.
fn group_hunks(ops: &[Op]) -> Vec<DiffHunk> {
    const CONTEXT: usize = 3;

    let changed: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| !matches!(op, Op::Keep(_)))
        .map(|(index, _)| index)
        .collect();
    if changed.is_empty() {
        return Vec::new();
    }

    // Merge nearby changed positions into ranges.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    for &index in &changed {
        match ranges.last_mut() {
            Some(last) if index <= last.1 + 1 => last.1 = index,
            _ => ranges.push((index, index)),
        }
    }

    let mut hunks = Vec::new();
    for (start, end) in ranges {
        let from = start.saturating_sub(CONTEXT);
        let to = (end + CONTEXT + 1).min(ops.len());

        let mut lines = Vec::new();
        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for op in &ops[from..to] {
            match op {
                Op::Keep(text) => {
                    old_count += 1;
                    new_count += 1;
                    lines.push(DiffLine::Context { text: text.clone() });
                }
                Op::Remove(text) => {
                    old_count += 1;
                    lines.push(DiffLine::Removed { text: text.clone() });
                }
                Op::Add(text) => {
                    new_count += 1;
                    lines.push(DiffLine::Added { text: text.clone() });
                }
            }
        }

        hunks.push(DiffHunk {
            header: format!("@@ -{from}+1,{old_count} +{from}+1,{new_count} @@"),
            lines,
        });
    }
    hunks
}

/// Whether a byte slice looks like binary content.
pub fn looks_binary(bytes: &[u8]) -> bool {
    let window = &bytes[..bytes.len().min(8192)];
    window.contains(&0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_text_has_no_hunks() {
        let diff = diff_text("a.txt", "one\ntwo\n", "one\ntwo\n");
        assert!(diff.is_empty());
        assert_eq!(diff.added, 0);
        assert_eq!(diff.removed, 0);
    }

    #[test]
    fn added_line_is_reported() {
        let diff = diff_text("a.txt", "one\ntwo\n", "one\ntwo\nthree\n");
        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 0);
        assert!(diff
            .hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .any(|l| matches!(l, DiffLine::Added { text } if text == "three")));
    }

    #[test]
    fn removed_line_is_reported() {
        let diff = diff_text("a.txt", "one\ntwo\n", "one\n");
        assert_eq!(diff.removed, 1);
        assert!(diff
            .hunks
            .iter()
            .flat_map(|h| h.lines.iter())
            .any(|l| matches!(l, DiffLine::Removed { text } if text == "two")));
    }

    #[test]
    fn changed_line_shows_both_sides() {
        let diff = diff_text("a.txt", "one\ntwo\n", "one\nTWO\n");
        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 1);
    }

    #[test]
    fn unified_output_uses_markers() {
        let diff = diff_text("a.txt", "one\n", "one\ntwo\n");
        let unified = diff.to_unified();
        assert!(unified.contains("+two"));
        assert!(unified.contains(" one"));
    }

    #[test]
    fn binary_content_is_detected() {
        assert!(looks_binary(&[0x00, 0x01, 0x02]));
        assert!(!looks_binary(b"plain text"));
    }

    #[test]
    fn empty_to_content_is_an_addition() {
        let diff = diff_text("new.txt", "", "hello\n");
        assert_eq!(diff.added, 1);
        assert_eq!(diff.removed, 0);
    }

    #[test]
    fn content_to_empty_is_a_removal() {
        let diff = diff_text("gone.txt", "hello\n", "");
        assert_eq!(diff.removed, 1);
        assert_eq!(diff.added, 0);
    }
}
