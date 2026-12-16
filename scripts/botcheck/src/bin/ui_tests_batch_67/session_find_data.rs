//! Fixture sessions and connections for the #3971 VDI model.

use super::session_find_model::{Connection, Session};

pub fn sessions() -> Vec<Session> {
    let mut sessions = Vec::new();
    let fixtures = [
        ("s1", "Design review", "studio-a.example", "ready"),
        ("s2", "Design review", "studio-b.example", "disconnected"),
        ("s3", "Finance weekly", "finance.example", "connecting"),
        ("s4", "Standup", "standup.example", "ready"),
        ("s5", "Design review", "studio-c.example", "ready"),
    ];
    for (id, name, host, state) in fixtures {
        sessions.push(Session {
            id: id.to_string(),
            name: name.to_string(),
            host: host.to_string(),
            port: 5900,
            protocol: "vnc".to_string(),
            state: state.to_string(),
            connected: state == "ready",
        });
    }
    for index in 6..=20 {
        let state = if index % 3 == 0 {
            "ready"
        } else if index % 3 == 1 {
            "reconnecting"
        } else {
            "disconnected"
        };
        sessions.push(Session {
            id: format!("s{index}"),
            name: format!("Desk {index}"),
            host: format!("desk-{index}.example"),
            port: 5900,
            protocol: "vnc".to_string(),
            state: state.to_string(),
            connected: state == "ready",
        });
    }
    sessions
}

pub fn connections() -> Vec<Connection> {
    vec![
        Connection {
            id: "c1".to_string(),
            name: "Design review".to_string(),
            host: "shared.example".to_string(),
            port: 5901,
            protocol: "vnc".to_string(),
            last_used_at: Some("2026-12-10T09:30:00Z".to_string()),
        },
        Connection {
            id: "c2".to_string(),
            name: "Lab".to_string(),
            host: "lab.example".to_string(),
            port: 3389,
            protocol: "rdp".to_string(),
            last_used_at: None,
        },
    ]
}
