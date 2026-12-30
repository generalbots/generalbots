#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum OpKind {
    Same,
    Del,
    Add,
}

#[derive(Clone, Debug)]
pub(super) struct DiffOp {
    pub(super) kind: OpKind,
    pub(super) text: String,
    pub(super) old_line: usize,
    pub(super) new_line: usize,
}

pub(super) fn line_diff(old_text: &str, new_text: &str) -> Vec<DiffOp> {
    let old_lines: Vec<String> = old_text.split('\n').map(|s| s.to_string()).collect();
    let new_lines: Vec<String> = new_text.split('\n').map(|s| s.to_string()).collect();
    if old_lines.len() * new_lines.len() > 360_000 {
        let mut prefix = 0usize;
        while prefix < old_lines.len()
            && prefix < new_lines.len()
            && old_lines[prefix] == new_lines[prefix]
        {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < old_lines.len() - prefix
            && suffix < new_lines.len() - prefix
            && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
        {
            suffix += 1;
        }
        let mut ops = Vec::new();
        for p in 0..prefix {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[p].clone(),
                old_line: p + 1,
                new_line: p + 1,
            });
        }
        for d in prefix..old_lines.len() - suffix {
            ops.push(DiffOp {
                kind: OpKind::Del,
                text: old_lines[d].clone(),
                old_line: d + 1,
                new_line: prefix + 1,
            });
        }
        for a in prefix..new_lines.len() - suffix {
            ops.push(DiffOp {
                kind: OpKind::Add,
                text: new_lines[a].clone(),
                old_line: old_lines.len() - suffix + 1,
                new_line: a + 1,
            });
        }
        for s in (1..=suffix).rev() {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[old_lines.len() - s].clone(),
                old_line: old_lines.len() - s + 1,
                new_line: new_lines.len() - s + 1,
            });
        }
        return ops;
    }
    let rows = old_lines.len() + 1;
    let cols = new_lines.len() + 1;
    let mut lcs = vec![vec![0usize; cols]; rows];
    for i in (0..old_lines.len()).rev() {
        for j in (0..new_lines.len()).rev() {
            lcs[i][j] = if old_lines[i] == new_lines[j] {
                lcs[i + 1][j + 1] + 1
            } else {
                lcs[i + 1][j].max(lcs[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let mut a = 0usize;
    let mut b = 0usize;
    while a < old_lines.len() && b < new_lines.len() {
        if old_lines[a] == new_lines[b] {
            ops.push(DiffOp {
                kind: OpKind::Same,
                text: old_lines[a].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            a += 1;
            b += 1;
        } else if lcs[a + 1][b] >= lcs[a][b + 1] {
            ops.push(DiffOp {
                kind: OpKind::Del,
                text: old_lines[a].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            a += 1;
        } else {
            ops.push(DiffOp {
                kind: OpKind::Add,
                text: new_lines[b].clone(),
                old_line: a + 1,
                new_line: b + 1,
            });
            b += 1;
        }
    }
    while a < old_lines.len() {
        ops.push(DiffOp {
            kind: OpKind::Del,
            text: old_lines[a].clone(),
            old_line: a + 1,
            new_line: b + 1,
        });
        a += 1;
    }
    while b < new_lines.len() {
        ops.push(DiffOp {
            kind: OpKind::Add,
            text: new_lines[b].clone(),
            old_line: a + 1,
            new_line: b + 1,
        });
        b += 1;
    }
    ops
}

pub(super) struct DiffStats {
    pub(super) added: usize,
    pub(super) removed: usize,
    pub(super) changed: Vec<usize>,
}

pub(super) fn stats(saved: &str, value: &str) -> DiffStats {
    let ops = line_diff(saved, value);
    let mut added = 0usize;
    let mut removed = 0usize;
    let mut changed = Vec::new();
    for op in ops {
        if op.kind == OpKind::Add {
            added += 1;
            changed.push(op.new_line);
        }
        if op.kind == OpKind::Del {
            removed += 1;
            changed.push(op.new_line);
        }
    }
    changed.sort_unstable();
    changed.dedup();
    DiffStats {
        added,
        removed,
        changed,
    }
}

pub(super) fn line_count(value: &str) -> usize {
    value.split('\n').count()
}

pub(super) fn clamp_line(value: &str, line: i64) -> usize {
    let total = line_count(value);
    let mut target = line;
    if target < 1 {
        target = 1;
    }
    if target as usize > total {
        target = total as i64;
    }
    target as usize
}

pub(super) fn line_offset(value: &str, line: i64) -> usize {
    let target = clamp_line(value, line);
    if target == 1 {
        return 0;
    }
    let mut offset = 0usize;
    for _ in 1..target {
        match value[offset..].find('\n') {
            Some(next) => offset += next + 1,
            None => return value.len(),
        }
    }
    offset
}

pub(super) fn line_end_offset(value: &str, line: i64) -> usize {
    let start = line_offset(value, line);
    match value[start..].find('\n') {
        Some(end) => start + end,
        None => value.len(),
    }
}

pub(super) fn line_at_offset(value: &str, offset: i64) -> usize {
    let limit = if offset < 0 { 0 } else { offset as usize };
    let mut line = 1usize;
    for (index, ch) in value.chars().enumerate() {
        if index >= limit {
            break;
        }
        if ch == '\n' {
            line += 1;
        }
    }
    line
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Caret {
    pub(super) start: usize,
    pub(super) end: usize,
}

pub(super) fn normalize_caret(value: &str, caret: Option<(i64, i64)>) -> Caret {
    let maximum = value.len();
    let (mut start, mut end) = match caret {
        Some((start, end)) => (start, end),
        None => (0, 0),
    };
    if start < 0 {
        start = 0;
    }
    if end < 0 {
        end = start;
    }
    if start as usize > maximum {
        start = maximum as i64;
    }
    if end as usize > maximum {
        end = maximum as i64;
    }
    if end < start {
        end = start;
    }
    Caret {
        start: start as usize,
        end: end as usize,
    }
}

pub(super) fn change_index(changes: &[usize], line: usize) -> usize {
    for (index, entry) in changes.iter().enumerate() {
        if *entry == line {
            return index + 1;
        }
    }
    0
}

pub(super) fn next_change_line(changes: &[usize], current: i64, delta: i64) -> usize {
    let mut unique = changes.to_vec();
    unique.sort_unstable();
    unique.dedup();
    if unique.is_empty() {
        return 0;
    }
    let mut line = current;
    if line < 1 {
        line = 1;
    }
    if delta < 0 {
        let before: Vec<usize> = unique
            .iter()
            .copied()
            .filter(|item| (*item as i64) < line)
            .collect();
        match before.last() {
            Some(value) => *value,
            None => *unique.last().unwrap_or(&0),
        }
    } else {
        let after: Vec<usize> = unique
            .iter()
            .copied()
            .filter(|item| (*item as i64) > line)
            .collect();
        match after.first() {
            Some(value) => *value,
            None => unique.first().copied().unwrap_or(0),
        }
    }
}

pub(super) fn scroll_top_for_line(line: i64, line_height: i64, viewport: i64, content_height: i64) -> i64 {
    let target = if line < 1 { 1 } else { line };
    let height = if line_height > 0 { line_height } else { 18 };
    let visible = if viewport > 0 { viewport } else { 0 };
    let content = if content_height > 0 { content_height } else { 0 };
    let centred = (target - 1) * height - (visible - height) / 2;
    let maximum = (content - visible).max(0);
    centred.clamp(0, maximum)
}
