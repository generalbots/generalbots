//! Group-chat routing rules (#3089): order, attribution, refusals.

use uuid::Uuid;

use super::agent::NamedAgent;
use super::error::RosterError;
use super::frames::RosterOp;
use super::routing::{parse_handles, plan, GroupTranscript};
use super::store::Roster;

fn agent(owner: Uuid, name: &str, role: &str, enabled: bool, created_ms: i64) -> NamedAgent {
    NamedAgent {
        id: Uuid::new_v4(),
        user_id: owner,
        name: name.to_string(),
        role: role.to_string(),
        instructions: String::new(),
        enabled,
        created_ms,
        updated_ms: created_ms,
    }
}

fn roster(owner: Uuid, agents: Vec<NamedAgent>) -> Roster {
    let mut roster = Roster::new(owner);
    for agent in agents {
        assert!(
            roster.apply(RosterOp::Upsert, agent).is_ok(),
            "agent should fold into the roster"
        );
    }
    roster
}

fn two_agents(owner: Uuid) -> (NamedAgent, NamedAgent) {
    (
        agent(owner, "ana", "Analyst", true, 10),
        agent(owner, "bob", "Reviewer", true, 20),
    )
}

#[test]
fn handles_are_parsed_in_reading_order() {
    assert_eq!(parse_handles("@ana @bob: please check"), vec!["ana", "bob"]);
    assert_eq!(parse_handles("@Ana then @ANA"), vec!["ana"]);
    assert_eq!(parse_handles("mail ana@example.com"), Vec::<String>::new());
    assert_eq!(parse_handles("no mention here"), Vec::<String>::new());
    assert_eq!(parse_handles("@user @ana"), vec!["ana"]);
}

#[test]
fn unknown_handle_is_a_typed_refusal() {
    let owner = Uuid::new_v4();
    let (ana, bob) = two_agents(owner);
    let roster = roster(owner, vec![ana, bob]);
    assert_eq!(
        plan(&roster, "@ana @carol can you look?"),
        Err(RosterError::UnknownAgent {
            handle: "carol".to_string()
        })
    );
}

#[test]
fn disabled_agent_is_a_typed_refusal() {
    let owner = Uuid::new_v4();
    let ana = agent(owner, "ana", "Analyst", false, 10);
    let roster = roster(owner, vec![ana]);
    assert_eq!(
        plan(&roster, "@ana are you there?"),
        Err(RosterError::AgentDisabled {
            handle: "ana".to_string()
        })
    );
}

#[test]
fn turn_order_is_the_roster_order_not_the_mention_order() {
    let owner = Uuid::new_v4();
    let (ana, bob) = two_agents(owner);
    let roster = roster(owner, vec![bob.clone(), ana.clone()]);

    let route = match plan(&roster, "@ana @bob review the sheet") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    let names: Vec<&str> = route
        .turns
        .iter()
        .map(|turn| turn.agent_name.as_str())
        .collect();
    assert_eq!(names, vec!["ana", "bob"]);
    assert_eq!(
        route.turns.iter().map(|t| t.order).collect::<Vec<_>>(),
        vec![1, 2]
    );

    let reversed = match plan(&roster, "@bob @ana review the sheet") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    let reversed_names: Vec<&str> = reversed
        .turns
        .iter()
        .map(|turn| turn.agent_name.as_str())
        .collect();
    assert_eq!(reversed_names, names);
}

#[test]
fn duplicate_mentions_answer_once() {
    let owner = Uuid::new_v4();
    let (ana, _) = two_agents(owner);
    let roster = roster(owner, vec![ana]);
    let route = match plan(&roster, "@ana @ana @ana") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    assert_eq!(route.turns.len(), 1);
    assert_eq!(route.addressees, vec!["ana"]);
    assert!(!route.is_group());
}

#[test]
fn unaddressed_message_broadcasts_to_enabled_agents() {
    let owner = Uuid::new_v4();
    let ana = agent(owner, "ana", "Analyst", true, 10);
    let bob = agent(owner, "bob", "Reviewer", true, 20);
    let off = agent(owner, "cy", "Archivist", false, 30);
    let roster = roster(owner, vec![ana, bob, off]);
    let route = match plan(&roster, "status of the sheet?") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    assert!(route.broadcast);
    assert_eq!(
        route
            .turns
            .iter()
            .map(|turn| turn.agent_name.as_str())
            .collect::<Vec<_>>(),
        vec!["ana", "bob"]
    );
}

#[test]
fn each_reply_is_attributed_to_its_agent() {
    let owner = Uuid::new_v4();
    let (ana, bob) = two_agents(owner);
    let roster = roster(owner, vec![ana.clone(), bob.clone()]);
    let route = match plan(&roster, "@ana @bob") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    let first = route.turns[0].attribute("numbers look right");
    let second = route.turns[1].attribute("two rows are duplicated");
    assert_eq!(first.attribution.agent_name, "ana");
    assert_eq!(first.attribution.role, "Analyst");
    assert_eq!(first.attribution.agent_id, ana.id);
    assert_eq!(second.attribution.agent_name, "bob");
    assert_eq!(second.attribution.order, 2);
}

#[test]
fn transcript_refuses_out_of_order_replies() {
    let owner = Uuid::new_v4();
    let (ana, bob) = two_agents(owner);
    let roster = roster(owner, vec![ana, bob]);
    let route = match plan(&roster, "@ana @bob") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    let mut transcript = GroupTranscript::new("@ana @bob", &route);
    let late = match transcript.turns.get(1) {
        Some(turn) => turn.attribute("second"),
        None => panic!("plan has two turns"),
    };
    assert_eq!(
        transcript.push(late),
        Err(RosterError::OutOfOrder {
            expected: 1,
            got: 2
        })
    );
    let first = match transcript.turns.first() {
        Some(turn) => turn.attribute("first"),
        None => panic!("plan has a first turn"),
    };
    assert!(transcript.push(first).is_ok());
    assert_eq!(transcript.replies().len(), 1);
    let second = match transcript.turns.get(1) {
        Some(turn) => turn.attribute("second"),
        None => panic!("plan has a second turn"),
    };
    assert!(transcript.push(second).is_ok());
    assert_eq!(transcript.next(), None);
    assert_eq!(transcript.replies()[1].content, "second");
}

#[test]
fn human_only_mention_is_not_an_agent_route() {
    let owner = Uuid::new_v4();
    let (ana, _) = two_agents(owner);
    let roster = roster(owner, vec![ana]);
    let route = match plan(&roster, "@user what do you think?") {
        Ok(route) => route,
        Err(error) => panic!("plan should succeed: {error}"),
    };
    // `@user` is the human, so the message is not addressed to an agent: it is
    // the normal chat path, delivered to the room.
    assert!(route.addressees.is_empty());
    assert!(route.broadcast);
}
