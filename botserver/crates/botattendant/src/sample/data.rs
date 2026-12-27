//! Static, synthetic Attendant sample rows (#4727).
//!
//! Everything is deterministic and synthetic: sample customer names end in
//! "Sample", sample addresses use `@sample.com`, and no message or note contains
//! credentials, payment data or real personal information.

pub(super) struct QueueSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub priority: i32,
    pub max_wait_minutes: i32,
}

pub(super) const SUPPORT_QUEUE: QueueSpec = QueueSpec {
    key: "queue-support",
    name: "Support",
    description: "Sample customer support queue",
    priority: 1,
    max_wait_minutes: 10,
};

pub(super) struct AgentSpec {
    pub key: &'static str,
    pub status: &'static str,
    pub status_message: &'static str,
}

pub(super) const AGENTS: [AgentSpec; 2] = [
    AgentSpec {
        key: "agent-alice",
        status: "online",
        status_message: "available",
    },
    AgentSpec {
        key: "agent-bob",
        status: "online",
        status_message: "available",
    },
];

pub(super) struct TagSpec {
    pub key: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub(super) const TAGS: [TagSpec; 3] = [
    TagSpec {
        key: "tag-billing",
        name: "Billing",
        description: "Payment or invoice question",
    },
    TagSpec {
        key: "tag-technical",
        name: "Technical",
        description: "Product or integration issue",
    },
    TagSpec {
        key: "tag-priority",
        name: "Priority",
        description: "Needs a quick follow-up",
    },
];

pub(super) struct CannedSpec {
    pub key: &'static str,
    pub title: &'static str,
    pub content: &'static str,
    pub shortcut: &'static str,
}

pub(super) const CANNED_RESPONSES: [CannedSpec; 3] = [
    CannedSpec {
        key: "canned-greeting",
        title: "Greeting",
        content: "Hello! How can I help you today?",
        shortcut: "/hello",
    },
    CannedSpec {
        key: "canned-checking",
        title: "Checking",
        content: "Let me check that for you and I will follow up shortly.",
        shortcut: "/checking",
    },
    CannedSpec {
        key: "canned-follow-up",
        title: "Follow-up",
        content: "Thank you for your patience. Your request has been updated.",
        shortcut: "/followup",
    },
];

pub(super) struct WrapUpSpec {
    pub key: &'static str,
    pub code: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub requires_notes: bool,
}

pub(super) const WRAP_UP_CODES: [WrapUpSpec; 2] = [
    WrapUpSpec {
        key: "wrap-up-resolved",
        code: "resolved",
        name: "Resolved",
        description: "The customer's request was answered",
        requires_notes: false,
    },
    WrapUpSpec {
        key: "wrap-up-follow-up",
        code: "follow_up",
        name: "Follow-up required",
        description: "The request needs a later follow-up",
        requires_notes: true,
    },
];

pub(super) struct SessionSpec {
    pub key: &'static str,
    pub session_number: &'static str,
    pub channel: &'static str,
    pub customer_name: &'static str,
    pub customer_email: &'static str,
    pub customer_phone: &'static str,
    pub status: &'static str,
    pub priority: i32,
    pub subject: &'static str,
    pub initial_message: &'static str,
    pub agent_key: Option<&'static str>,
    pub started_minutes_ago: i64,
    pub assigned_minutes_ago: Option<i64>,
    pub ended_minutes_ago: Option<i64>,
    pub tags: &'static [&'static str],
    pub notes: Option<&'static str>,
    pub transfer_count: i32,
}

pub(super) const SESSIONS: [SessionSpec; 3] = [
    SessionSpec {
        key: "waiting-billing",
        session_number: "SES-000101",
        channel: "web",
        customer_name: "Sample Customer One",
        customer_email: "customer.one@sample.com",
        customer_phone: "+10000000101",
        status: "waiting",
        priority: 2,
        subject: "Question about a recent invoice",
        initial_message: "Hello, I need help understanding a charge on my last invoice.",
        agent_key: None,
        started_minutes_ago: 12,
        assigned_minutes_ago: None,
        ended_minutes_ago: None,
        tags: &[],
        notes: None,
        transfer_count: 0,
    },
    SessionSpec {
        key: "active-billing",
        session_number: "SES-000102",
        channel: "whatsapp",
        customer_name: "Sample Customer Two",
        customer_email: "customer.two@sample.com",
        customer_phone: "+10000000102",
        status: "active",
        priority: 1,
        subject: "Update a billing address",
        initial_message: "I would like to update the billing address on my account.",
        agent_key: Some("agent-bob"),
        started_minutes_ago: 25,
        assigned_minutes_ago: Some(20),
        ended_minutes_ago: None,
        tags: &["Billing"],
        notes: Some("Sample active conversation handled by the billing specialist."),
        transfer_count: 1,
    },
    SessionSpec {
        key: "ended-technical",
        session_number: "SES-000100",
        channel: "email",
        customer_name: "Sample Customer Three",
        customer_email: "customer.three@sample.com",
        customer_phone: "+10000000103",
        status: "ended",
        priority: 0,
        subject: "Integration setup question",
        initial_message: "Could you confirm the steps to connect our test workspace?",
        agent_key: Some("agent-alice"),
        started_minutes_ago: 180,
        assigned_minutes_ago: Some(175),
        ended_minutes_ago: Some(150),
        tags: &["Technical"],
        notes: Some("Sample resolved conversation."),
        transfer_count: 0,
    },
];

pub(super) struct MessageSpec {
    pub session_key: &'static str,
    pub key: &'static str,
    pub sender_type: &'static str,
    pub sender_name: Option<&'static str>,
    pub content: &'static str,
    pub minutes_ago: i64,
    pub is_internal: bool,
    pub with_attachment: bool,
}

pub(super) const MESSAGES: [MessageSpec; 7] = [
    MessageSpec {
        session_key: "waiting-billing",
        key: "waiting-customer",
        sender_type: "customer",
        sender_name: Some("Sample Customer One"),
        content: "Hello, I need help understanding a charge on my last invoice.",
        minutes_ago: 12,
        is_internal: false,
        with_attachment: false,
    },
    MessageSpec {
        session_key: "active-billing",
        key: "active-customer-one",
        sender_type: "customer",
        sender_name: Some("Sample Customer Two"),
        content: "I would like to update the billing address on my account.",
        minutes_ago: 24,
        is_internal: false,
        with_attachment: false,
    },
    MessageSpec {
        session_key: "active-billing",
        key: "active-agent-one",
        sender_type: "agent",
        sender_name: Some("Attendant Bob"),
        content: "Of course. Please send the new address details and I will update the record.",
        minutes_ago: 21,
        is_internal: false,
        with_attachment: false,
    },
    MessageSpec {
        session_key: "active-billing",
        key: "active-customer-two",
        sender_type: "customer",
        sender_name: Some("Sample Customer Two"),
        content: "Here is the sample address note for the update.",
        minutes_ago: 18,
        is_internal: false,
        with_attachment: true,
    },
    MessageSpec {
        session_key: "active-billing",
        key: "active-internal-note",
        sender_type: "agent",
        sender_name: Some("Attendant Bob"),
        content: "Internal sample note: verify the billing queue before closing.",
        minutes_ago: 16,
        is_internal: true,
        with_attachment: false,
    },
    MessageSpec {
        session_key: "ended-technical",
        key: "ended-customer",
        sender_type: "customer",
        sender_name: Some("Sample Customer Three"),
        content: "Could you confirm the steps to connect our test workspace?",
        minutes_ago: 178,
        is_internal: false,
        with_attachment: false,
    },
    MessageSpec {
        session_key: "ended-technical",
        key: "ended-agent",
        sender_type: "agent",
        sender_name: Some("Attendant Alice"),
        content: "Yes. I sent the setup steps and confirmed the test connection works.",
        minutes_ago: 152,
        is_internal: false,
        with_attachment: false,
    },
];

pub(super) struct AttachmentSpec {
    pub key: &'static str,
    pub session_key: &'static str,
    pub message_key: &'static str,
    pub name: &'static str,
    pub content_type: &'static str,
    pub data: &'static [u8],
    pub minutes_ago: i64,
}

pub(super) const ATTACHMENT: AttachmentSpec = AttachmentSpec {
    key: "attachment-address-note",
    session_key: "active-billing",
    message_key: "active-customer-two",
    name: "sample-address-note.txt",
    content_type: "text/plain",
    data: b"Sample billing address note for the attendant fixture.\n",
    minutes_ago: 18,
};

pub(super) struct TransferSpec {
    pub key: &'static str,
    pub session_key: &'static str,
    pub from_agent_key: &'static str,
    pub to_agent_key: &'static str,
    pub reason: &'static str,
    pub notes: &'static str,
    pub minutes_ago: i64,
}

pub(super) const TRANSFER: TransferSpec = TransferSpec {
    key: "transfer-active-billing",
    session_key: "active-billing",
    from_agent_key: "agent-alice",
    to_agent_key: "agent-bob",
    reason: "Billing specialist follow-up",
    notes: "Sample transfer history row.",
    minutes_ago: 20,
};

pub(super) struct WrapUpRecordSpec {
    pub key: &'static str,
    pub session_key: &'static str,
    pub wrap_up_key: &'static str,
    pub notes: &'static str,
    pub minutes_ago: i64,
}

pub(super) const WRAP_UP_RECORD: WrapUpRecordSpec = WrapUpRecordSpec {
    key: "wrap-up-ended-technical",
    session_key: "ended-technical",
    wrap_up_key: "wrap-up-resolved",
    notes: "Sample resolved conversation note.",
    minutes_ago: 150,
};

pub(super) fn session_spec(key: &str) -> Option<&'static SessionSpec> {
    SESSIONS.iter().find(|spec| spec.key == key)
}
