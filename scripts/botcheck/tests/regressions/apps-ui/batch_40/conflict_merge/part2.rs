use super::*;

pub fn merge(
    base_html: &str,
    local_html: &str,
    remote_html: &str,
    record: &mut dyn FnMut(&str, &str, &str, &str) -> Conflict,
) -> MergeResult {
    let (base_body, base_setup) = take_page_setup(base_html);
    let (local_body, local_setup) = take_page_setup(local_html);
    let (remote_body, remote_setup) = take_page_setup(remote_html);
    let mut conflicts: Vec<Conflict> = Vec::new();
    let mut setup = base_setup.clone();
    if local_setup == remote_setup {
        setup = local_setup.clone();
    } else if local_setup == base_setup {
        setup = remote_setup.clone();
    } else if remote_setup == base_setup {
        setup = local_setup.clone();
    } else if base_setup.is_empty() {
        setup = if local_setup.is_empty() {
            remote_setup.clone()
        } else {
            local_setup.clone()
        };
    } else {
        let conflict = record(
            "page-setup",
            &base_setup,
            &local_setup,
            &remote_setup,
        );
        conflicts.push(conflict);
        setup = if !local_setup.is_empty() {
            local_setup.clone()
        } else if !remote_setup.is_empty() {
            remote_setup.clone()
        } else {
            base_setup.clone()
        };
    }
    fn with_setup(setup: &str, html: &str) -> String {
        format!("{setup}{html}")
    }
    if local_body == remote_body {
        return MergeResult {
            html: with_setup(&setup, &local_body),
            conflicts,
            merged: false,
        };
    }
    if base_body == local_body {
        return MergeResult {
            html: with_setup(&setup, &remote_body),
            conflicts,
            merged: true,
        };
    }
    if base_body == remote_body {
        return MergeResult {
            html: with_setup(&setup, &local_body),
            conflicts,
            merged: false,
        };
    }
    let base = split_html(&base_body);
    let local = split_html(&local_body);
    let remote = split_html(&remote_body);
    let left = diff(&base, &local);
    let right = diff(&base, &remote);
    let mut out: Vec<String> = Vec::new();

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
        html: with_setup(&setup, &out.join("")),
        conflicts,
        merged: true,
    }
}
