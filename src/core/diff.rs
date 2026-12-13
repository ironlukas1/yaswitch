//! Minimal unified diff for `--diff`, so a dry run can show exactly what a
//! real apply would change without pulling in a diff crate.

/// Unified diff between `before` and `after`, or `None` when identical.
///
/// Common head and tail lines are trimmed before the LCS runs, which keeps the
/// quadratic table tiny for the usual case: a managed block appended to a large
/// config that is otherwise untouched.
#[must_use]
pub fn unified_diff(label: &str, before: &str, after: &str) -> Option<String> {
    if before == after {
        return None;
    }

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();

    let prefix = common_prefix_len(&before_lines, &after_lines);
    let suffix = common_suffix_len(&before_lines[prefix..], &after_lines[prefix..]);

    let before_mid = &before_lines[prefix..before_lines.len() - suffix];
    let after_mid = &after_lines[prefix..after_lines.len() - suffix];

    let mut body = Vec::new();
    body.push(format!("--- {label}"));
    body.push(format!("+++ {label} (yaswitch)"));
    body.push(format!(
        "@@ -{},{} +{},{} @@",
        prefix + 1,
        before_mid.len(),
        prefix + 1,
        after_mid.len()
    ));

    for line in diff_lines(before_mid, after_mid) {
        body.push(line);
    }

    Some(body.join("\n"))
}

fn common_prefix_len(before: &[&str], after: &[&str]) -> usize {
    before
        .iter()
        .zip(after.iter())
        .take_while(|(a, b)| a == b)
        .count()
}

fn common_suffix_len(before: &[&str], after: &[&str]) -> usize {
    before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

/// Line-level LCS. Falls back to a plain replace block when either side is
/// large enough that the table would be wasteful.
fn diff_lines(before: &[&str], after: &[&str]) -> Vec<String> {
    const MAX_TABLE_SIDE: usize = 2000;

    if before.len() > MAX_TABLE_SIDE || after.len() > MAX_TABLE_SIDE {
        let mut lines = Vec::with_capacity(before.len() + after.len());
        lines.extend(before.iter().map(|line| format!("-{line}")));
        lines.extend(after.iter().map(|line| format!("+{line}")));
        return lines;
    }

    let rows = before.len() + 1;
    let cols = after.len() + 1;
    let mut table = vec![0usize; rows * cols];

    for i in (0..before.len()).rev() {
        for j in (0..after.len()).rev() {
            table[i * cols + j] = if before[i] == after[j] {
                table[(i + 1) * cols + j + 1] + 1
            } else {
                table[(i + 1) * cols + j].max(table[i * cols + j + 1])
            };
        }
    }

    let mut lines = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < before.len() && j < after.len() {
        if before[i] == after[j] {
            lines.push(format!(" {}", before[i]));
            i += 1;
            j += 1;
        } else if table[(i + 1) * cols + j] >= table[i * cols + j + 1] {
            lines.push(format!("-{}", before[i]));
            i += 1;
        } else {
            lines.push(format!("+{}", after[j]));
            j += 1;
        }
    }
    while i < before.len() {
        lines.push(format!("-{}", before[i]));
        i += 1;
    }
    while j < after.len() {
        lines.push(format!("+{}", after[j]));
        j += 1;
    }

    lines
}
