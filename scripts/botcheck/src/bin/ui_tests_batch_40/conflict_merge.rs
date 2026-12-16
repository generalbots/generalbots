use regex::Regex;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub id: String,
    pub kind: String,
    pub base: String,
    pub local: String,
    pub remote: String,
    pub resolved: bool,
}

#[derive(Clone, Debug)]
pub struct MergeResult {
    pub html: String,
    pub conflicts: Vec<Conflict>,
    pub merged: bool,
}

#[derive(Clone, Debug)]
struct DiffEntry {
    kind: &'static str,
    html: String,
}

#[derive(Clone, Debug)]
struct Diff {
    by_base: Vec<DiffEntry>,
    gaps: Vec<Vec<String>>,
}

fn tag_tokens(html: &str) -> Vec<&str> {
    let re = match Regex::new(r"<!--[\s\S]*?-->|</?[a-zA-Z][^>]*>|[^<]+") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    re.find_iter(html).map(|m| m.as_str()).collect()
}

fn is_void(name: &str) -> bool {
    matches!(
        name,
        "br" | "hr" | "img" | "input" | "meta" | "link" | "source" | "wbr"
    )
}

pub fn split_html(html: &str) -> Vec<String> {
    if html.is_empty() {
        return Vec::new();
    }
    let tokens = tag_tokens(html);
    let mut blocks = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let mut cumulative = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        let token_start = cumulative;
        cumulative += token.len();
        if !token.starts_with('<') {
            if depth == 0 && !token.trim().is_empty() {
                blocks.push((*token).to_string());
            }
            continue;
        }
        if token.starts_with("<!--") {
            if depth == 0 {
                blocks.push((*token).to_string());
            }
            continue;
        }
        let closing = token.starts_with("</");
        let name = tag_name(token);
        let self_closing = token.ends_with("/>") || is_void(&name);
        if closing {
            if depth == 0 {
                continue;
            }
            depth -= 1;
            if depth == 0 {
                let end = cumulative;
                if end <= html.len() && start <= end {
                    blocks.push(html[start..end].to_string());
                }
            }
            continue;
        }
        if self_closing {
            if depth == 0 {
                blocks.push((*token).to_string());
            }
            continue;
        }
        if depth == 0 {
            start = token_start;
        }
        depth += 1;
        let _ = i;
    }
    if blocks.is_empty() {
        let trimmed = html.trim();
        if trimmed.is_empty() {
            return Vec::new();
        }
        return vec![html.to_string()];
    }
    blocks
}

fn tag_name(token: &str) -> String {
    let bytes = token.as_bytes();
    let mut at = 1usize;
    if at < bytes.len() && bytes[at] == b'/' {
        at += 1;
    }
    let mut name = String::new();
    while at < bytes.len() {
        let ch = bytes[at] as char;
        if ch.is_ascii_alphanumeric() || ch == '-' {
            name.push(ch.to_ascii_lowercase());
            at += 1;
        } else {
            break;
        }
    }
    name
}

fn diff(base: &[String], changed: &[String]) -> Diff {
    let n = base.len();
    let m = changed.len();
    let mut by_base: Vec<DiffEntry> = base
        .iter()
        .map(|item| DiffEntry {
            kind: "unchanged",
            html: item.clone(),
        })
        .collect();
    let mut gaps: Vec<Vec<String>> = vec![Vec::new(); n + 1];
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    if n * m <= 2_000_000 {
        let mut dp = vec![vec![0i32; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                dp[i][j] = if base[i] == changed[j] {
                    dp[i + 1][j + 1] + 1
                } else {
                    dp[i + 1][j].max(dp[i][j + 1])
                };
            }
        }
        let mut a = 0usize;
        let mut b = 0usize;
        while a < n && b < m {
            if base[a] == changed[b] {
                pairs.push((a, b));
                a += 1;
                b += 1;
            } else if dp[a + 1][b] >= dp[a][b + 1] {
                a += 1;
            } else {
                b += 1;
            }
        }
    } else {
        let limit = n.min(m);
        for i in 0..limit {
            if base[i] == changed[i] {
                pairs.push((i, i));
            }
        }
    }
    let mut base_prev: i32 = -1;
    let mut changed_prev: i32 = -1;
    pairs.push((n, m));
    for (pair_base, pair_changed) in pairs {
        let base_start = (base_prev + 1) as usize;
        let changed_start = (changed_prev + 1) as usize;
        let base_run = &base[base_start..pair_base];
        let changed_run = &changed[changed_start..pair_changed];
        let length = base_run.len().max(changed_run.len());
        for k in 0..length {
            if k < base_run.len() && k < changed_run.len() {
                let same = base_run[k] == changed_run[k];
                by_base[base_start + k] = DiffEntry {
                    kind: if same { "unchanged" } else { "modified" },
                    html: changed_run[k].clone(),
                };
            } else if k < changed_run.len() {
                gaps[base_start].push(changed_run[k].clone());
            } else {
                by_base[base_start + k] = DiffEntry {
                    kind: "deleted",
                    html: base_run[k].clone(),
                };
            }
        }
        base_prev = pair_base as i32;
        changed_prev = pair_changed as i32;
        if pair_base < n {
            by_base[pair_base] = DiffEntry {
                kind: "unchanged",
                html: base[pair_base].clone(),
            };
        }
    }
    Diff { by_base, gaps }
}

fn conflict_block(local: &str, remote: &str, conflict: &Conflict) -> String {
    format!(
        "<div data-gb-conflict=\"both\" data-gb-conflict-id=\"{}\"><div data-gb-conflict-side=\"local\">{}</div><div data-gb-conflict-side=\"remote\">{}</div></div>",
        conflict.id, local, remote
    )
}

struct TableCell {
    open: String,
    close: String,
    inner: String,
}

fn table_cells(html: &str) -> Vec<TableCell> {
    let re = match Regex::new(r"(?i)<t[dh]\b[^>]*>[\s\S]*?</t[dh]>") {
        Ok(re) => re,
        Err(_) => return Vec::new(),
    };
    let mut cells = Vec::new();
    for matched in re.find_iter(html) {
        let full = matched.as_str();
        let open_end = match full.find('>') {
            Some(at) => at + 1,
            None => continue,
        };
        let close_at = match full.rfind("</") {
            Some(at) => at,
            None => continue,
        };
        if open_end > close_at {
            continue;
        }
        cells.push(TableCell {
            open: full[..open_end].to_string(),
            close: full[close_at..].to_string(),
            inner: full[open_end..close_at].to_string(),
        });
    }
    cells
}

fn merge_table(
    base_html: &str,
    local_html: &str,
    remote_html: &str,
    record: &mut dyn FnMut(&str, &str, &str, &str) -> Conflict,
) -> Option<(String, Vec<Conflict>)> {
    if !base_html.starts_with("<table")
        || !local_html.starts_with("<table")
        || !remote_html.starts_with("<table")
    {
        return None;
    }
    let base = table_cells(base_html);
    let local = table_cells(local_html);
    let remote = table_cells(remote_html);
    if base.is_empty() || base.len() != local.len() || base.len() != remote.len() {
        return None;
    }
    let mut conflicts = Vec::new();
    let mut merged: Vec<String> = Vec::new();
    for i in 0..base.len() {
        let base_inner = &base[i].inner;
        let local_inner = &local[i].inner;
        let remote_inner = &remote[i].inner;
        if local_inner == remote_inner {
            merged.push(local_inner.clone());
        } else if local_inner == base_inner {
            merged.push(remote_inner.clone());
        } else if remote_inner == base_inner {
            merged.push(local_inner.clone());
        } else {
            let cell_conflict = record("table-cell", base_inner, local_inner, remote_inner);
            merged.push(format!(
                "<span data-gb-conflict=\"both\" data-gb-conflict-id=\"{}\"><span data-gb-conflict-side=\"local\">{}</span><span data-gb-conflict-side=\"remote\">{}</span></span>",
                cell_conflict.id, local_inner, remote_inner
            ));
            conflicts.push(cell_conflict);
        }
    }
    let re = match Regex::new(r"(?i)<t[dh]\b[^>]*>[\s\S]*?</t[dh]>") {
        Ok(re) => re,
        Err(_) => return None,
    };
    let mut out = String::new();
    let mut last = 0usize;
    let mut index = 0usize;
    for matched in re.find_iter(local_html) {
        if index >= local.len() {
            break;
        }
        out.push_str(&local_html[last..matched.start()]);
        out.push_str(&local[index].open);
        out.push_str(&merged[index]);
        out.push_str(&local[index].close);
        last = matched.end();
        index += 1;
    }
    out.push_str(&local_html[last..]);
    Some((out, conflicts))
}

pub fn merge(
    base_html: &str,
    local_html: &str,
    remote_html: &str,
    record: &mut dyn FnMut(&str, &str, &str, &str) -> Conflict,
) -> MergeResult {
    if local_html == remote_html {
        return MergeResult {
            html: local_html.to_string(),
            conflicts: Vec::new(),
            merged: false,
        };
    }
    if base_html == local_html {
        return MergeResult {
            html: remote_html.to_string(),
            conflicts: Vec::new(),
            merged: true,
        };
    }
    if base_html == remote_html {
        return MergeResult {
            html: local_html.to_string(),
            conflicts: Vec::new(),
            merged: false,
        };
    }
    let base = split_html(base_html);
    let local = split_html(local_html);
    let remote = split_html(remote_html);
    let left = diff(&base, &local);
    let right = diff(&base, &remote);
    let mut out: Vec<String> = Vec::new();
    let mut conflicts: Vec<Conflict> = Vec::new();

    fn push(out: &mut Vec<String>, html: &str) {
        if !html.is_empty() {
            out.push(html.to_string());
        }
    }
    fn push_gap(out: &mut Vec<String>, local_gap: &[String], remote_gap: &[String]) {
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for item in local_gap.iter().chain(remote_gap.iter()) {
            if seen.insert(item.clone()) {
                push(out, item);
            }
        }
    }
    fn add_conflict(
        conflicts: &mut Vec<Conflict>,
        record: &mut dyn FnMut(&str, &str, &str, &str) -> Conflict,
        kind: &str,
        base_block: &str,
        local_block: &str,
        remote_block: &str,
    ) -> Conflict {
        let conflict = record(kind, base_block, local_block, remote_block);
        conflicts.push(conflict.clone());
        conflict
    }

    for i in 0..base.len() {
        push_gap(&mut out, &left.gaps[i], &right.gaps[i]);
        let left_entry = &left.by_base[i];
        let right_entry = &right.by_base[i];
        if left_entry.kind == "deleted" && right_entry.kind == "deleted" {
            continue;
        }
        if left_entry.kind == "deleted" {
            if right_entry.kind == "unchanged" {
                continue;
            }
            push(&mut out, &right_entry.html);
            add_conflict(
                &mut conflicts,
                record,
                "delete-local",
                &base[i],
                "",
                &right_entry.html,
            );
            continue;
        }
        if right_entry.kind == "deleted" {
            if left_entry.kind == "unchanged" {
                continue;
            }
            push(&mut out, &left_entry.html);
            add_conflict(
                &mut conflicts,
                record,
                "delete-remote",
                &base[i],
                &left_entry.html,
                "",
            );
            continue;
        }
        if left_entry.kind == "unchanged" && right_entry.kind == "unchanged" {
            push(&mut out, &base[i]);
            continue;
        }
        if left_entry.kind == "unchanged" {
            push(&mut out, &right_entry.html);
            continue;
        }
        if right_entry.kind == "unchanged" {
            push(&mut out, &left_entry.html);
            continue;
        }
        if left_entry.html == right_entry.html {
            push(&mut out, &left_entry.html);
            continue;
        }
        if let Some((table_html, cell_conflicts)) = merge_table(
            &base[i],
            &left_entry.html,
            &right_entry.html,
            &mut *record,
        ) {
            conflicts.extend(cell_conflicts);
            push(&mut out, &table_html);
            continue;
        }
        let overlap = add_conflict(
            &mut conflicts,
            record,
            "overlap",
            &base[i],
            &left_entry.html,
            &right_entry.html,
        );
        push(
            &mut out,
            &conflict_block(&left_entry.html, &right_entry.html, &overlap),
        );
    }
    push_gap(
        &mut out,
        &left.gaps[base.len()],
        &right.gaps[base.len()],
    );
    MergeResult {
        html: out.join(""),
        conflicts,
        merged: true,
    }
}
