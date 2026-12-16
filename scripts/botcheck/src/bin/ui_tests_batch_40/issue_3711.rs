#[derive(Clone, Debug, PartialEq, Eq)]
struct Range {
    start: i64,
    end: i64,
    count: i64,
}

fn js_number(value: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value
    } else {
        fallback
    }
}

fn clamp(value: i64, low: i64, high: i64) -> i64 {
    value.max(low).min(high)
}

fn visible_range(
    scroll_top: f64,
    viewport_height: f64,
    total: i64,
    item_height: f64,
    overscan: i64,
) -> Range {
    let item = js_number(item_height, 96.0).max(1.0);
    let over = overscan.max(0);
    let count = total.max(0);
    if count == 0 {
        return Range {
            start: 0,
            end: 0,
            count: 0,
        };
    }
    let viewport = js_number(viewport_height, item).max(item);
    let top = js_number(scroll_top, 0.0).max(0.0);
    let first = (top / item).floor() as i64;
    let span = (viewport / item).ceil() as i64 + over * 2;
    let start = clamp(first - over, 0, count);
    let end = clamp(start + span, start, count);
    Range {
        start,
        end,
        count: end - start,
    }
}

fn fingerprint(preview: &str) -> String {
    let mut hash: u32 = 5381;
    for ch in preview.chars() {
        hash = ((hash << 5).wrapping_add(hash)) ^ (ch as u32);
    }
    let mut value = hash;
    if value == 0 {
        return "0".to_string();
    }
    let mut digits = Vec::new();
    while value > 0 {
        let digit = value % 36;
        digits.push(if digit < 10 {
            (b'0' + digit as u8) as char
        } else {
            (b'a' + (digit - 10) as u8) as char
        });
        value /= 36;
    }
    digits.iter().rev().copied().collect()
}

#[derive(Clone, Debug)]
struct Node {
    id: usize,
    preview: String,
}

#[derive(Clone, Debug)]
struct Record {
    key: String,
    rev: String,
    node: Node,
}

#[derive(Clone, Debug)]
struct Config {
    selector: String,
    threshold: usize,
    overscan: i64,
    item_height: f64,
    viewport: f64,
}

#[derive(Clone, Debug)]
struct WindowState {
    active: bool,
    config: Config,
    records: Vec<Record>,
    item_height: f64,
    viewport: f64,
    scroll_top: f64,
    start: i64,
    end: i64,
    total_attr: usize,
    before_spacer: bool,
    after_spacer: bool,
}

struct World {
    next_node: usize,
    windows: std::collections::BTreeMap<String, WindowState>,
}

#[derive(Clone, Debug)]
struct ReconcileResult {
    reused: usize,
    replaced: usize,
    added: usize,
    removed: usize,
    start: i64,
    end: i64,
}

impl World {
    fn new() -> Self {
        Self {
            next_node: 1,
            windows: std::collections::BTreeMap::new(),
        }
    }

    fn thumb(&mut self, _index: usize, preview: &str) -> Node {
        let id = self.next_node;
        self.next_node += 1;
        Node {
            id,
            preview: preview.to_string(),
        }
    }

    fn fixture(&mut self, _host: &str, count: usize) -> Vec<Node> {
        (0..count)
            .map(|index| self.thumb(index, &format!("preview-{index}")))
            .collect()
    }

    fn ensure(&mut self, host: &str, config: Config, nodes: Vec<Node>) -> bool {
        if nodes.len() < config.threshold {
            return false;
        }
        let records: Vec<Record> = nodes
            .iter()
            .enumerate()
            .map(|(index, node)| Record {
                key: format!("slide-{index}"),
                rev: fingerprint(&node.preview),
                node: node.clone(),
            })
            .collect();
        let total = records.len();
        let state = WindowState {
            active: true,
            item_height: config.item_height,
            viewport: config.viewport,
            scroll_top: 0.0,
            start: 0,
            end: 0,
            total_attr: total,
            before_spacer: true,
            after_spacer: true,
            config,
            records,
        };
        self.windows.insert(host.to_string(), state);
        self.mount(host);
        true
    }

    fn mount(&mut self, host: &str) {
        let Some(state) = self.windows.get_mut(host) else {
            return;
        };
        let total = state.records.len() as i64;
        let range = visible_range(
            state.scroll_top,
            state.viewport,
            total,
            state.item_height,
            state.config.overscan,
        );
        state.start = range.start;
        state.end = range.end;
        state.before_spacer = true;
        state.after_spacer = true;
        state.total_attr = state.records.len();
    }

    fn active(&self, host: &str) -> bool {
        self.windows
            .get(host)
            .map(|state| state.active)
            .unwrap_or(false)
    }

    fn nodes(&self, host: &str, selector: &str) -> Vec<Node> {
        match self.windows.get(host) {
            Some(state) if state.active && selector == state.config.selector => {
                state.records.iter().map(|record| record.node.clone()).collect()
            }
            _ => Vec::new(),
        }
    }

    fn mounted_count(&self, host: &str) -> usize {
        match self.windows.get(host) {
            Some(state) if state.active => {
                let total = state.records.len() as i64;
                let range = visible_range(
                    state.scroll_top,
                    state.viewport,
                    total,
                    state.item_height,
                    state.config.overscan,
                );
                range.count.max(0) as usize
            }
            _ => 0,
        }
    }

    fn mounted_indexes(&self, host: &str) -> Vec<usize> {
        match self.windows.get(host) {
            Some(state) if state.active => {
                let total = state.records.len() as i64;
                let range = visible_range(
                    state.scroll_top,
                    state.viewport,
                    total,
                    state.item_height,
                    state.config.overscan,
                );
                (range.start..range.end)
                    .filter(|value| *value >= 0)
                    .map(|value| value as usize)
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn scroll_to_index(&mut self, host: &str, index: i64) -> Option<(usize, i64, i64, i64)> {
        let (total, item_height, viewport) = match self.windows.get(host) {
            Some(state) if state.active => {
                (state.records.len() as i64, state.item_height, state.viewport)
            }
            _ => return None,
        };
        let target = clamp(index, 0, total - 1);
        let max = (total as f64 * item_height - viewport).max(0.0);
        let desired = target as f64 * item_height - (viewport - item_height) / 2.0;
        let scroll_top = desired.max(0.0).min(max);
        if let Some(state) = self.windows.get_mut(host) {
            state.scroll_top = scroll_top;
        }
        self.mount(host);
        let state = self.windows.get(host)?;
        Some((
            target as usize,
            scroll_top.round() as i64,
            state.start,
            state.end,
        ))
    }

    fn reconcile(&mut self, host: &str, fresh: Vec<Node>) -> ReconcileResult {
        let Some(state) = self.windows.get(host).cloned() else {
            return ReconcileResult {
                reused: 0,
                replaced: 0,
                added: fresh.len(),
                removed: 0,
                start: 0,
                end: 0,
            };
        };
        if !state.active || fresh.len() <= state.config.threshold {
            return ReconcileResult {
                reused: 0,
                replaced: 0,
                added: fresh.len(),
                removed: state.records.len(),
                start: 0,
                end: 0,
            };
        }
        let mut by_key: std::collections::BTreeMap<String, Record> =
            std::collections::BTreeMap::new();
        for record in &state.records {
            by_key.insert(record.key.clone(), record.clone());
        }
        let mut result = ReconcileResult {
            reused: 0,
            replaced: 0,
            added: 0,
            removed: 0,
            start: 0,
            end: 0,
        };
        let mut records = Vec::new();
        for (index, node) in fresh.into_iter().enumerate() {
            let key = format!("slide-{index}");
            let rev = fingerprint(&node.preview);
            let old = by_key.remove(&key);
            let chosen = match old {
                Some(old_record) if old_record.rev == rev => {
                    result.reused += 1;
                    old_record.node
                }
                Some(_) => {
                    result.replaced += 1;
                    node
                }
                None => {
                    result.added += 1;
                    node
                }
            };
            records.push(Record { key, rev, node: chosen });
        }
        result.removed = by_key.len();
        if let Some(target) = self.windows.get_mut(host) {
            target.records = records;
            target.active = true;
            target.before_spacer = true;
            target.after_spacer = true;
            target.total_attr = target.records.len();
        }
        self.mount(host);
        if let Some(target) = self.windows.get(host) {
            result.start = target.start;
            result.end = target.end;
        }
        result
    }

    fn update(&mut self, host: &str, key_or_index: i64, node: Node) -> (bool, bool) {
        let rev = fingerprint(&node.preview);
        let outcome = {
            let Some(state) = self.windows.get_mut(host) else {
                return (false, false);
            };
            if !state.active {
                return (false, false);
            }
            let index = key_or_index as usize;
            let Some(record) = state.records.get_mut(index) else {
                return (false, false);
            };
            if record.rev == rev {
                (false, true)
            } else {
                record.node = node;
                record.rev = rev;
                (true, false)
            }
        };
        self.mount(host);
        outcome
    }

    fn state_attr(&self, host: &str) -> Option<&WindowState> {
        self.windows.get(host)
    }
}

fn rail_config() -> Config {
    Config {
        selector: ".sl-thumb".to_string(),
        threshold: 100,
        overscan: 2,
        item_height: 96.0,
        viewport: 480.0,
    }
}

#[test]
fn thumb_window_visible_range_and_bounded_rail() {
    let range = visible_range(0.0, 480.0, 120, 96.0, 2);
    assert_eq!((range.start, range.end), (0, 9));
    let deep = visible_range(96.0 * 60.0, 480.0, 120, 96.0, 2);
    assert_eq!((deep.start, deep.end), (58, 67));
    let empty = visible_range(0.0, 480.0, 0, 96.0, 2);
    assert_eq!(empty.count, 0);

    let mut world = World::new();
    let nodes = world.fixture("rail", 120);
    assert!(world.ensure("rail", rail_config(), nodes));
    assert!(world.active("rail"));
    assert!(!world.active("other-host"));
    let mounted = world.mounted_count("rail");
    assert!(mounted > 0 && mounted <= 12, "mounted={mounted}");
    assert_eq!(world.nodes("rail", ".sl-thumb").len(), 120);
    let state = world.state_attr("rail");
    assert_eq!(state.map(|s| s.total_attr), Some(120));
    assert_eq!(state.map(|s| (s.before_spacer, s.after_spacer)), Some((true, true)));
}

#[test]
fn thumb_window_jump_reconcile_update_and_htmx_swap() {
    let mut world = World::new();
    let nodes = world.fixture("rail", 120);
    assert!(world.ensure("rail", rail_config(), nodes));
    let jumped = world.scroll_to_index("rail", 100);
    match jumped {
        Some((index, scroll_top, start, end)) => {
            assert_eq!(index, 100);
            assert_eq!(scroll_top, 9408);
            assert!(start <= 100 && end > 100);
        }
        None => assert!(false, "rail should be scrollable"),
    }
    let indexes = world.mounted_indexes("rail");
    assert!(indexes.contains(&100));
    assert!(world.mounted_count("rail") <= 12);

    // Reconcile after a fresh render with one edited preview.
    let before = world.nodes("rail", ".sl-thumb");
    let fresh: Vec<Node> = (0..120)
        .map(|index| {
            let preview = if index == 55 {
                "edited-preview-55".to_string()
            } else {
                format!("preview-{index}")
            };
            world.thumb(index, &preview)
        })
        .collect();
    let result = world.reconcile("rail", fresh);
    assert!(result.start <= result.end);
    assert_eq!(result.reused, 119);
    assert_eq!(result.replaced, 1);
    assert_eq!(result.added, 0);
    assert_eq!(result.removed, 0);
    let after = world.nodes("rail", ".sl-thumb");
    assert_eq!(after.len(), 120);
    assert_eq!(after[54].id, before[54].id);
    assert_ne!(after[55].id, before[55].id);
    assert_eq!(after[55].preview, "edited-preview-55");
    assert!(world.mounted_count("rail") <= 12);

    // Update of an identical preview does not touch the record node.
    let mut update_world = World::new();
    let update_nodes = update_world.fixture("rail", 120);
    assert!(update_world.ensure("rail", rail_config(), update_nodes));
    let node55 = update_world.nodes("rail", ".sl-thumb")[55].clone();
    let fresh55 = update_world.thumb(55, "preview-55");
    let (changed, reused) = update_world.update("rail", 55, fresh55);
    assert!(!changed);
    assert!(reused);
    assert_eq!(
        update_world.nodes("rail", ".sl-thumb")[55].id,
        node55.id
    );

    // HTMX swap reconciles the fresh render instead of re-mounting old nodes.
    let mut swap_world = World::new();
    let nodes = swap_world.fixture("rail", 120);
    assert!(swap_world.ensure("rail", rail_config(), nodes));
    let before_swap = swap_world.nodes("rail", ".sl-thumb");
    let fresh_swap: Vec<Node> = (0..120)
        .map(|index| {
            let preview = if index == 55 {
                "edited-preview-55".to_string()
            } else {
                format!("preview-{index}")
            };
            swap_world.thumb(index, &preview)
        })
        .collect();
    swap_world.reconcile("rail", fresh_swap);
    let state = swap_world.state_attr("rail");
    assert!(state.map(|s| s.active).unwrap_or(false));
    assert_eq!(state.map(|s| s.records.len()), Some(120));
    let after_swap = swap_world.nodes("rail", ".sl-thumb");
    assert_eq!(after_swap[54].id, before_swap[54].id);
    assert_ne!(after_swap[55].id, before_swap[55].id);
    assert_eq!(after_swap[55].preview, "edited-preview-55");
    assert!(swap_world.mounted_count("rail") <= 12);
}

#[test]
fn thumb_window_sorter_shares_bounded_window() {
    let mut world = World::new();
    let nodes = world.fixture("grid", 120);
    let config = Config {
        selector: ".sl-sorter-item".to_string(),
        threshold: 100,
        overscan: 2,
        item_height: 160.0,
        viewport: 480.0,
    };
    assert!(world.ensure("grid", config, nodes));
    let mounted = world.mounted_count("grid");
    assert!(mounted > 0 && mounted <= 8, "sorter mounted={mounted}");
    assert_eq!(world.nodes("grid", ".sl-sorter-item").len(), 120);
    match world.scroll_to_index("grid", 100) {
        Some((_, _, start, end)) => assert!(start <= 100 && end > 100),
        None => assert!(false, "sorter should scroll to requested slide"),
    }
}
