//! Line diffs with the Myers algorithm, printed as unified hunks.
//!
//! Myers looks for the shortest edit script by trying "at most d edits" for
//! d = 0, 1, 2... and remembering, for each diagonal k = x - y, the furthest x it
//! can reach. Matching lines are free moves along a diagonal ("snakes").

const CONTEXT: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Equal,
    Delete,
    Insert,
}

/// The edit script that turns `a` into `b`, as one op per line.
pub fn myers<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Op> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = n + m;
    if max == 0 {
        return Vec::new();
    }
    let offset = max;
    let mut v = vec![0isize; 2 * max as usize + 2];
    let mut trace: Vec<Vec<isize>> = Vec::new();

    'search: for d in 0..=max {
        trace.push(v.clone());
        let mut k = -d;
        while k <= d {
            let idx = (k + offset) as usize;
            // Step down (insert) from k+1, or right (delete) from k-1.
            let mut x = if k == -d || (k != d && v[idx - 1] < v[idx + 1]) {
                v[idx + 1]
            } else {
                v[idx - 1] + 1
            };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[idx] = x;
            if x >= n && y >= m {
                break 'search;
            }
            k += 2;
        }
    }

    // Walk back through the saved rounds to recover the path.
    let mut ops = Vec::new();
    let (mut x, mut y) = (n, m);
    for d in (0..trace.len() as isize).rev() {
        let v = &trace[d as usize];
        let k = x - y;
        let idx = (k + offset) as usize;
        let prev_k = if k == -d || (k != d && v[idx - 1] < v[idx + 1]) {
            k + 1
        } else {
            k - 1
        };
        let prev_x = v[(prev_k + offset) as usize];
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            ops.push(Op::Equal);
            x -= 1;
            y -= 1;
        }
        if d > 0 {
            ops.push(if x == prev_x { Op::Insert } else { Op::Delete });
        }
        x = prev_x;
        y = prev_y;
    }
    ops.reverse();
    ops
}

/// Splits into lines, keeping each `\n` so a missing final newline shows up.
pub fn split_lines(data: &[u8]) -> Vec<&[u8]> {
    data.split_inclusive(|&b| b == b'\n').collect()
}

/// Unified hunks (`@@` headers and `' '`/`-`/`+` lines), without the `---`/`+++` header.
pub fn unified(old: &[u8], new: &[u8]) -> Vec<String> {
    let a = split_lines(old);
    let b = split_lines(new);
    let ops = myers(&a, &b);

    // Where each op sits in the old and new files.
    let mut pos = Vec::with_capacity(ops.len());
    let (mut i, mut j) = (0, 0);
    for op in &ops {
        pos.push((i, j));
        match op {
            Op::Equal => {
                i += 1;
                j += 1;
            }
            Op::Delete => i += 1,
            Op::Insert => j += 1,
        }
    }

    // Group changes that are close enough to share context.
    let changes: Vec<usize> = (0..ops.len()).filter(|&i| ops[i] != Op::Equal).collect();
    let mut groups: Vec<(usize, usize)> = Vec::new();
    for &c in &changes {
        match groups.last_mut() {
            Some((_, last)) if c - *last <= 2 * CONTEXT + 1 => *last = c,
            _ => groups.push((c, c)),
        }
    }

    let mut out = Vec::new();
    for (first, last) in groups {
        let lo = first.saturating_sub(CONTEXT);
        let hi = (last + CONTEXT).min(ops.len() - 1);
        let range = &ops[lo..=hi];
        let old_count = range.iter().filter(|o| **o != Op::Insert).count();
        let new_count = range.iter().filter(|o| **o != Op::Delete).count();
        let (oi, nj) = pos[lo];
        out.push(format!(
            "@@ -{} +{} @@",
            span(oi, old_count),
            span(nj, new_count)
        ));

        for (op, &(i, j)) in range.iter().zip(&pos[lo..=hi]) {
            let (sign, line) = match op {
                Op::Equal => (' ', a[i]),
                Op::Delete => ('-', a[i]),
                Op::Insert => ('+', b[j]),
            };
            let text = String::from_utf8_lossy(line);
            match text.strip_suffix('\n') {
                Some(t) => out.push(format!("{sign}{t}")),
                None => {
                    out.push(format!("{sign}{text}"));
                    out.push("\\ No newline at end of file".into());
                }
            }
        }
    }
    out
}

/// `start,count` the way unified diffs write it: 1-based, and an empty range
/// names the line before it.
fn span(start: usize, count: usize) -> String {
    match count {
        0 => format!("{start},0"),
        1 => format!("{}", start + 1),
        _ => format!("{},{count}", start + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(old: &[&str], new: &[&str]) -> Vec<String> {
        let ops = myers(old, new);
        let (mut i, mut j) = (0, 0);
        let mut out = Vec::new();
        for op in ops {
            match op {
                Op::Equal => {
                    assert_eq!(old[i], new[j]);
                    out.push(old[i].to_string());
                    i += 1;
                    j += 1;
                }
                Op::Delete => i += 1,
                Op::Insert => {
                    out.push(new[j].to_string());
                    j += 1;
                }
            }
        }
        assert_eq!((i, j), (old.len(), new.len()));
        out
    }

    fn edits(old: &[&str], new: &[&str]) -> usize {
        myers(old, new).iter().filter(|o| **o != Op::Equal).count()
    }

    #[test]
    fn script_rebuilds_the_new_side() {
        let cases: [(&[&str], &[&str]); 5] = [
            (&[], &["a", "b"]),
            (&["a", "b"], &[]),
            (&["a", "b", "c"], &["a", "x", "c"]),
            (&["a", "b", "c"], &["x", "y", "z"]),
            (
                &["a", "b", "c", "a", "b", "b", "a"],
                &["c", "b", "a", "b", "a", "c"],
            ),
        ];
        for (old, new) in cases {
            assert_eq!(
                apply(old, new),
                new.iter().map(|s| s.to_string()).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn finds_the_shortest_script() {
        // The classic example from Myers' paper has distance 5.
        assert_eq!(
            edits(
                &["a", "b", "c", "a", "b", "b", "a"],
                &["c", "b", "a", "b", "a", "c"]
            ),
            5
        );
        assert_eq!(edits(&["a", "b", "c"], &["a", "x", "c"]), 2);
        assert_eq!(edits(&[], &[]), 0);
    }

    #[test]
    fn empty_to_something() {
        assert_eq!(unified(b"", b"a\nb\n"), ["@@ -0,0 +1,2 @@", "+a", "+b"]);
    }

    #[test]
    fn something_to_empty() {
        assert_eq!(unified(b"a\n", b""), ["@@ -1 +0,0 @@", "-a"]);
    }

    #[test]
    fn one_line_in_the_middle() {
        let old = b"1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let new = b"1\n2\n3\n4\nfive\n6\n7\n8\n9\n";
        assert_eq!(
            unified(old, new),
            [
                "@@ -2,7 +2,7 @@",
                " 2",
                " 3",
                " 4",
                "-5",
                "+five",
                " 6",
                " 7",
                " 8"
            ]
        );
    }

    #[test]
    fn everything_changed() {
        assert_eq!(
            unified(b"a\nb\n", b"c\nd\n"),
            ["@@ -1,2 +1,2 @@", "-a", "-b", "+c", "+d"]
        );
    }

    #[test]
    fn no_newline_at_end() {
        assert_eq!(
            unified(b"a\nb", b"a\nb\n"),
            [
                "@@ -1,2 +1,2 @@",
                " a",
                "-b",
                "\\ No newline at end of file",
                "+b"
            ]
        );
    }

    #[test]
    fn far_apart_changes_get_separate_hunks() {
        let old: String = (1..=20).map(|i| format!("{i}\n")).collect();
        let new = old
            .replace("\n2\n", "\ntwo\n")
            .replace("\n19\n", "\nnineteen\n");
        let hunks = unified(old.as_bytes(), new.as_bytes());
        assert_eq!(hunks.iter().filter(|l| l.starts_with("@@")).count(), 2);
    }

    #[test]
    fn identical_files_have_no_hunks() {
        assert!(unified(b"same\n", b"same\n").is_empty());
    }
}
