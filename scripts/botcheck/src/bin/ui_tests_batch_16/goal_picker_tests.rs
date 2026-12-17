//! Tests for the 3218 goal picker port.

use serde_json::{json, Value};

use super::goal_picker_component::{Picker, RecordedCall, ScenarioOptions};
use super::goal_picker_model::{attach_request, detach_request, filter_objectives, parse_subject};

fn goal_a() -> Value {
    json!({
        "id": "11111111-1111-4111-8111-111111111111",
        "title": "Grow ARR to 5M",
        "visibility": "team"
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn goal_b() -> Value {
        json!({
            "id": "22222222-2222-4222-8222-222222222222",
            "title": "Hire two engineers",
            "visibility": "organization"
        })
    }

    fn nodes_with(picker: &Picker, root: usize, attribute: &str) -> Vec<usize> {
        picker
            .dom
            .all(root)
            .into_iter()
            .filter(|node| picker.dom.has_attr(*node, attribute))
            .collect()
    }

    fn by_class(picker: &Picker, root: usize, class_name: &str) -> Vec<usize> {
        picker
            .dom
            .all(root)
            .into_iter()
            .filter(|node| {
                picker
                    .dom
                    .nodes
                    .get(*node)
                    .map(|n| n.class_name == class_name)
                    .unwrap_or(false)
            })
            .collect()
    }

    #[test]
    fn picker_lists_only_visible_goals() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: vec![goal_a(), goal_b()],
            attached: Vec::new(),
        });
        let container = run.dom.create_element("div");
        let root = match run.mount(container, "ticket:T-1") {
            Some(root) => root,
            None => panic!("mount returns a picker"),
        };
        let add = match run.add_button(root) {
            Some(add) => add,
            None => panic!("picker exposes the add button"),
        };
        run.click(add);
        let options = nodes_with(&run, root, "data-gb-goal-option");
        assert_eq!(options.len(), 2, "both visible goals are offered");
        let ids: Vec<String> = options
            .iter()
            .filter_map(|node| run.dom.get_attr(*node, "data-gb-goal-option"))
            .collect();
        let expected = vec![
            "11111111-1111-4111-8111-111111111111".to_string(),
            "22222222-2222-4222-8222-222222222222".to_string(),
        ];
        assert_eq!(ids, expected, "the picker offers exactly the API result");
        assert!(options
            .iter()
            .all(|node| !run.dom.text_content(*node).contains("Private")));
        assert_eq!(
            run.dom.get_attr(root, "data-subject"),
            Some("ticket:T-1".to_string())
        );
    }

    #[test]
    fn search_filters_objectives() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: vec![goal_a(), goal_b()],
            attached: Vec::new(),
        });
        let container = run.dom.create_element("div");
        let root = match run.mount(container, "ticket:T-1") {
            Some(root) => root,
            None => panic!("mount"),
        };
        let add = match run.add_button(root) {
            Some(add) => add,
            None => panic!("add"),
        };
        run.click(add);
        let input = match by_class(&run, root, "gb-goal-search").into_iter().next() {
            Some(input) => input,
            None => panic!("combobox input exists"),
        };
        run.dom.set_value(input, "hire");
        run.fire(input, "input");
        let options = nodes_with(&run, root, "data-gb-goal-option");
        assert_eq!(options.len(), 1, "search narrows the list");
        assert_eq!(
            run.dom.get_attr(options[0], "data-gb-goal-option"),
            Some("22222222-2222-4222-8222-222222222222".to_string())
        );
        let all = vec![goal_a(), goal_b()];
        assert_eq!(filter_objectives(&all, "arr").len(), 1);
        assert_eq!(filter_objectives(&all, "zzz").len(), 0);
    }

    #[test]
    fn attach_then_detach_round_trip() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: vec![goal_a()],
            attached: Vec::new(),
        });
        let container = run.dom.create_element("div");
        let root = match run.mount(container, "ticket:T-1") {
            Some(root) => root,
            None => panic!("mount"),
        };
        let add = match run.add_button(root) {
            Some(add) => add,
            None => panic!("add"),
        };
        run.click(add);
        let option = match nodes_with(&run, root, "data-gb-goal-option").into_iter().next() {
            Some(option) => option,
            None => panic!("the objective is offered before attaching"),
        };
        run.fire(option, "mousedown");
        let post = run.calls.iter().find(|call| call.method == "POST");
        let post = match post {
            Some(post) => post,
            None => panic!("choosing an objective performs the attach POST"),
        };
        assert_eq!(post.url, "/api/goals/links");
        let body = post.body.clone().unwrap_or(Value::Null);
        assert_eq!(
            body.get("subject").and_then(Value::as_str),
            Some("ticket:T-1")
        );
        assert_eq!(
            body.get("objective_id").and_then(Value::as_str),
            Some("11111111-1111-4111-8111-111111111111")
        );
        let chips = nodes_with(&run, root, "data-gb-link");
        assert_eq!(chips.len(), 1, "the attached objective renders as one chip");
        assert_eq!(
            run.dom.get_attr(chips[0], "data-gb-link"),
            Some("gb://goal/11111111-1111-4111-8111-111111111111".to_string())
        );
        assert!(run.dom.text_content(chips[0]).contains("Grow ARR to 5M"));
        let popover = match by_class(&run, root, "gb-goal-popover").into_iter().next() {
            Some(node) => node,
            None => panic!("popover exists"),
        };
        assert!(run.dom.nodes[popover].hidden, "the combobox closes after attaching");
        let detach = match nodes_with(&run, root, "data-gb-goal-detach").into_iter().next() {
            Some(node) => node,
            None => panic!("the chip offers a detach control"),
        };
        run.click(detach);
        let delete = run.calls.iter().find(|call| call.method == "DELETE");
        let delete = match delete {
            Some(delete) => delete,
            None => panic!("detach performs the DELETE"),
        };
        assert!(delete.url.contains("subject=ticket%3AT-1"));
        assert!(delete
            .url
            .contains("objective_id=11111111-1111-4111-8111-111111111111"));
        assert_eq!(nodes_with(&run, root, "data-gb-link").len(), 0);
        let store: Vec<&RecordedCall> = run
            .calls
            .iter()
            .filter(|call| call.url.starts_with("/api/goals/links"))
            .collect();
        assert_eq!(store.len(), 3, "GET, POST and DELETE all use the one link store");
    }

    #[test]
    fn empty_state_offers_create() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: Vec::new(),
            attached: Vec::new(),
        });
        let container = run.dom.create_element("div");
        let root = match run.mount(container, "ticket:T-1") {
            Some(root) => root,
            None => panic!("mount"),
        };
        let add = match run.add_button(root) {
            Some(add) => add,
            None => panic!("add"),
        };
        run.click(add);
        let empty = match by_class(&run, root, "gb-goal-empty").into_iter().next() {
            Some(node) => node,
            None => panic!("empty state is part of the picker"),
        };
        assert!(!run.dom.nodes[empty].hidden);
        assert!(run.dom.text_content(empty).contains("No objectives yet."));
        let create = match by_class(&run, root, "gb-goal-create").into_iter().next() {
            Some(node) => node,
            None => panic!("the empty state links to creating an objective"),
        };
        assert!(!run.dom.nodes[create].hidden);
        assert_eq!(nodes_with(&run, root, "data-gb-goal-option").len(), 0);
    }

    #[test]
    fn attached_chip_loads_from_the_store() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: vec![goal_a()],
            attached: vec![json!({
                "id": "22222222-2222-4222-8222-222222222222",
                "title": "Hire two engineers"
            })],
        });
        let container = run.dom.create_element("div");
        let root = match run.mount(container, "ticket:T-1") {
            Some(root) => root,
            None => panic!("mount"),
        };
        let chips = nodes_with(&run, root, "data-gb-link");
        assert_eq!(chips.len(), 1, "a stored link is a chip on first paint");
        assert_eq!(
            run.dom.get_attr(chips[0], "data-gb-link"),
            Some("gb://goal/22222222-2222-4222-8222-222222222222".to_string())
        );
        assert!(run.dom.text_content(chips[0]).contains("Hire two engineers"));
    }

    #[test]
    fn subject_validation_and_request_shapes() {
        let mut run = Picker::scenario(ScenarioOptions {
            objectives: Vec::new(),
            attached: Vec::new(),
        });
        let container = run.dom.create_element("div");
        assert!(run.mount(container, "goal:abc").is_none());
        assert!(run.mount(container, "http://example.test/x").is_none());
        assert_eq!(parse_subject("gb://ticket/T-1"), parse_subject("ticket:T-1"));
        let attach = attach_request("ticket:T-1", "11111111-1111-4111-8111-111111111111");
        assert_eq!(
            attach
                .body
                .and_then(|body| body.get("subject").cloned())
                .and_then(|value| value.as_str().map(str::to_string)),
            Some("ticket:T-1".to_string())
        );
        assert_eq!(detach_request("ticket:T-1", "x").method, "DELETE");
    }
}
