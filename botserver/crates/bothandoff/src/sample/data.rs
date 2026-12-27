//! Static, synthetic Handoff sample rows (#4745).
//!
//! Everything here is deterministic: row ids are derived from the branch and
//! the stable keys below, and all customer/agent labels are synthetic sample
//! names (`@sample.com`). No real PII, credentials or outbound calls exist in
//! the fixture.

pub(super) struct AgentSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub email: &'static str,
    pub status: &'static str,
    pub active_chats: i64,
    pub handled_today: i64,
    pub avg_handling_seconds: i64,
    pub csat: &'static str,
    pub skills: &'static str,
}

pub(super) const AGENTS: &[AgentSpec] = &[
    AgentSpec {
        key: "agent-alice",
        name: "Alice Sample",
        email: "alice@sample.com",
        status: "available",
        active_chats: 1,
        handled_today: 3,
        avg_handling_seconds: 240,
        csat: "4.80",
        skills: "billing, retention",
    },
    AgentSpec {
        key: "agent-bruno",
        name: "Bruno Sample",
        email: "bruno@sample.com",
        status: "busy",
        active_chats: 2,
        handled_today: 1,
        avg_handling_seconds: 300,
        csat: "4.50",
        skills: "technical, escalations",
    },
    AgentSpec {
        key: "agent-carla",
        name: "Carla Sample",
        email: "carla@sample.com",
        status: "offline",
        active_chats: 0,
        handled_today: 4,
        avg_handling_seconds: 210,
        csat: "3.90",
        skills: "vip",
    },
];

pub(super) struct MessageSpec {
    pub role: i32,
    pub content: &'static str,
    pub minutes_ago: i64,
}

pub(super) struct SessionSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub minutes_ago: i64,
    pub messages: &'static [MessageSpec],
}

const BILLING_MESSAGES: &[MessageSpec] = &[
    MessageSpec { role: 1, content: "Hi, I was charged twice on sample invoice #1042.", minutes_ago: 13 },
    MessageSpec { role: 2, content: "I can check that for you. Would you like a human agent?", minutes_ago: 11 },
    MessageSpec { role: 1, content: "Yes, please connect me to a person.", minutes_ago: 10 },
];

const TECH_MESSAGES: &[MessageSpec] = &[
    MessageSpec { role: 1, content: "I cannot reset my two-factor authentication.", minutes_ago: 7 },
    MessageSpec { role: 2, content: "I will transfer you to technical support.", minutes_ago: 5 },
    MessageSpec { role: 1, content: "Thank you, I will wait for the agent.", minutes_ago: 4 },
];

const VIP_MESSAGES: &[MessageSpec] = &[
    MessageSpec { role: 1, content: "My sample VIP order is delayed and I need a human to confirm shipping.", minutes_ago: 24 },
    MessageSpec { role: 2, content: "I am handing this to a human agent now.", minutes_ago: 22 },
    MessageSpec { role: 1, content: "Please keep me posted on the delivery date.", minutes_ago: 20 },
    MessageSpec { role: 2, content: "I am checking the courier with the sample team.", minutes_ago: 14 },
];

const JOAO_MESSAGES: &[MessageSpec] = &[
    MessageSpec { role: 1, content: "I need a refund for sample order #2051.", minutes_ago: 1550 },
    MessageSpec { role: 2, content: "I can help with that. Can you confirm the invoice date?", minutes_ago: 1545 },
    MessageSpec { role: 1, content: "It was issued two days ago in the sample store.", minutes_ago: 1540 },
    MessageSpec { role: 2, content: "The refund is confirmed for sample order #2051.", minutes_ago: 1520 },
];

const PEDRO_MESSAGES: &[MessageSpec] = &[
    MessageSpec { role: 1, content: "My sample delivery estimate disappeared from the order page.", minutes_ago: 3000 },
    MessageSpec { role: 2, content: "I will check the sample courier schedule with the team.", minutes_ago: 2990 },
    MessageSpec { role: 2, content: "The delivery date is confirmed for the sample order.", minutes_ago: 2960 },
];

pub(super) const SESSIONS: &[SessionSpec] = &[
    SessionSpec { key: "session-billing", title: "Sample billing handoff", minutes_ago: 14, messages: BILLING_MESSAGES },
    SessionSpec { key: "session-tech", title: "Sample MFA help", minutes_ago: 8, messages: TECH_MESSAGES },
    SessionSpec { key: "session-vip", title: "Sample VIP delivery", minutes_ago: 28, messages: VIP_MESSAGES },
    SessionSpec { key: "session-transcript-joao", title: "Sample refund conversation", minutes_ago: 1560, messages: JOAO_MESSAGES },
    SessionSpec { key: "session-transcript-pedro", title: "Sample delivery conversation", minutes_ago: 3020, messages: PEDRO_MESSAGES },
];

pub(super) struct QueueSpec {
    pub key: &'static str,
    pub session_key: &'static str,
    pub user_name: &'static str,
    pub channel: &'static str,
    pub priority: &'static str,
    pub status: &'static str,
    pub agent_key: Option<&'static str>,
    pub topic: &'static str,
    pub reason: &'static str,
    pub minutes_ago: i64,
    pub first_response_seconds: Option<i64>,
    pub last_message: &'static str,
}

pub(super) const QUEUE: &[QueueSpec] = &[
    QueueSpec {
        key: "queue-waiting-billing",
        session_key: "session-billing",
        user_name: "Sample Customer Maria",
        channel: "whatsapp",
        priority: "high",
        status: "queued",
        agent_key: None,
        topic: "Duplicate charge on invoice #1042",
        reason: "billing",
        minutes_ago: 12,
        first_response_seconds: None,
        last_message: "I was charged twice this month.",
    },
    QueueSpec {
        key: "queue-waiting-tech",
        session_key: "session-tech",
        user_name: "Sample Customer Joao",
        channel: "webchat",
        priority: "normal",
        status: "requested",
        agent_key: None,
        topic: "Cannot reset two-factor authentication",
        reason: "technical",
        minutes_ago: 6,
        first_response_seconds: None,
        last_message: "The verification code never arrives.",
    },
    QueueSpec {
        key: "queue-active-vip",
        session_key: "session-vip",
        user_name: "Sample Customer Ana",
        channel: "email",
        priority: "urgent",
        status: "accepted",
        agent_key: Some("agent-alice"),
        topic: "VIP order delayed — needs human",
        reason: "vip",
        minutes_ago: 25,
        first_response_seconds: Some(42),
        last_message: "Please confirm when the order ships.",
    },
    QueueSpec {
        key: "queue-completed-joao",
        session_key: "session-transcript-joao",
        user_name: "Sample Customer Joao",
        channel: "whatsapp",
        priority: "normal",
        status: "completed",
        agent_key: Some("agent-alice"),
        topic: "Refund for sample order #2051",
        reason: "billing",
        minutes_ago: 1500,
        first_response_seconds: Some(18),
        last_message: "Refund confirmed.",
    },
    QueueSpec {
        key: "queue-completed-pedro",
        session_key: "session-transcript-pedro",
        user_name: "Sample Customer Pedro",
        channel: "webchat",
        priority: "high",
        status: "completed",
        agent_key: Some("agent-bruno"),
        topic: "Escalated delivery question",
        reason: "escalation",
        minutes_ago: 2900,
        first_response_seconds: Some(55),
        last_message: "Thanks, the delivery date is confirmed.",
    },
];

pub(super) struct TranscriptSpec {
    pub key: &'static str,
    pub handoff_key: &'static str,
    pub session_key: &'static str,
    pub customer: &'static str,
    pub agent: &'static str,
    pub channel: &'static str,
    pub duration_seconds: i64,
    pub first_response_seconds: i64,
    pub outcome: &'static str,
    pub notes: &'static str,
    pub minutes_ago: i64,
    pub rating: i32,
    pub rating_comment: &'static str,
}

pub(super) const TRANSCRIPTS: &[TranscriptSpec] = &[
    TranscriptSpec {
        key: "transcript-joao",
        handoff_key: "queue-completed-joao",
        session_key: "session-transcript-joao",
        customer: "Sample Customer Joao",
        agent: "Alice Sample",
        channel: "whatsapp",
        duration_seconds: 420,
        first_response_seconds: 18,
        outcome: "resolved",
        notes: "Refund confirmed with sample order.",
        minutes_ago: 1500,
        rating: 5,
        rating_comment: "Quick and helpful sample support.",
    },
    TranscriptSpec {
        key: "transcript-pedro",
        handoff_key: "queue-completed-pedro",
        session_key: "session-transcript-pedro",
        customer: "Sample Customer Pedro",
        agent: "Bruno Sample",
        channel: "webchat",
        duration_seconds: 900,
        first_response_seconds: 55,
        outcome: "resolved",
        notes: "Delivery date confirmed with the sample courier.",
        minutes_ago: 2900,
        rating: 4,
        rating_comment: "Resolved my delivery question.",
    },
];

pub(super) struct ChannelSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub kind: &'static str,
    pub status: &'static str,
    pub active_agents: i64,
}

pub(super) const CHANNELS: &[ChannelSpec] = &[
    ChannelSpec { key: "channel-webchat", name: "Webchat", kind: "webchat", status: "active", active_agents: 2 },
    ChannelSpec { key: "channel-whatsapp", name: "WhatsApp", kind: "whatsapp", status: "active", active_agents: 1 },
    ChannelSpec { key: "channel-email", name: "Email", kind: "email", status: "active", active_agents: 1 },
];

pub(super) struct EventSpec {
    pub key: &'static str,
    pub handoff_key: &'static str,
    pub kind: &'static str,
    pub agent_key: Option<&'static str>,
    pub from_agent_key: Option<&'static str>,
    pub reason: Option<&'static str>,
    pub notes: Option<&'static str>,
    pub outcome: Option<&'static str>,
    pub rating: Option<i32>,
    pub minutes_ago: i64,
}

pub(super) const EVENTS: &[EventSpec] = &[
    EventSpec {
        key: "event-vip-claimed",
        handoff_key: "queue-active-vip",
        kind: "claimed",
        agent_key: Some("agent-bruno"),
        from_agent_key: None,
        reason: None,
        notes: None,
        outcome: None,
        rating: None,
        minutes_ago: 23,
    },
    EventSpec {
        key: "event-vip-transferred",
        handoff_key: "queue-active-vip",
        kind: "transferred",
        agent_key: Some("agent-alice"),
        from_agent_key: Some("agent-bruno"),
        reason: Some("Workload balancing"),
        notes: Some("Sample fixture handoff"),
        outcome: None,
        rating: None,
        minutes_ago: 22,
    },
    EventSpec {
        key: "event-joao-claimed",
        handoff_key: "queue-completed-joao",
        kind: "claimed",
        agent_key: Some("agent-alice"),
        from_agent_key: None,
        reason: None,
        notes: None,
        outcome: None,
        rating: None,
        minutes_ago: 1495,
    },
    EventSpec {
        key: "event-joao-completed",
        handoff_key: "queue-completed-joao",
        kind: "completed",
        agent_key: Some("agent-alice"),
        from_agent_key: None,
        reason: None,
        notes: Some("Refund confirmed with sample order."),
        outcome: Some("resolved"),
        rating: Some(5),
        minutes_ago: 1500,
    },
    EventSpec {
        key: "event-pedro-claimed",
        handoff_key: "queue-completed-pedro",
        kind: "claimed",
        agent_key: Some("agent-bruno"),
        from_agent_key: None,
        reason: None,
        notes: None,
        outcome: None,
        rating: None,
        minutes_ago: 2895,
    },
    EventSpec {
        key: "event-pedro-completed",
        handoff_key: "queue-completed-pedro",
        kind: "completed",
        agent_key: Some("agent-bruno"),
        from_agent_key: None,
        reason: None,
        notes: Some("Delivery date confirmed with the sample courier."),
        outcome: Some("resolved"),
        rating: Some(4),
        minutes_ago: 2900,
    },
];

pub(super) fn session_spec(key: &str) -> Option<&'static SessionSpec> {
    SESSIONS.iter().find(|session| session.key == key)
}

pub(super) fn agent_spec(key: &str) -> Option<&'static AgentSpec> {
    AGENTS.iter().find(|agent| agent.key == key)
}
