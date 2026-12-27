//! Static sample records for the Video AI fixture (#4787).

use crate::fixture_drive::{
    DRIVE_LOBBY_SNAPSHOT, DRIVE_PARKING_SNAPSHOT, DRIVE_WAREHOUSE_SNAPSHOT,
};

pub(crate) struct CameraSeed {
    pub(crate) key: &'static str,
    pub(crate) name: &'static str,
    pub(crate) location: &'static str,
    pub(crate) rtsp_url: &'static str,
    pub(crate) status: &'static str,
    pub(crate) online: bool,
}

pub(crate) struct EventSeed {
    pub(crate) key: &'static str,
    pub(crate) camera_key: &'static str,
    pub(crate) event_type: &'static str,
    pub(crate) severity: &'static str,
    pub(crate) confidence: f64,
    pub(crate) description: &'static str,
    pub(crate) minutes_ago: i64,
    pub(crate) ack_minutes_ago: Option<i64>,
}

pub(crate) struct SnapshotSeed {
    pub(crate) key: &'static str,
    pub(crate) camera_key: &'static str,
    pub(crate) event_key: &'static str,
    pub(crate) storage_path: &'static str,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) file_size: i64,
    pub(crate) minutes_ago: i64,
}

pub(crate) const CAMERAS: &[CameraSeed] = &[
    CameraSeed {
        key: "camera-lobby",
        name: "Lobby",
        location: "Building A - Ground Floor",
        rtsp_url: "rtsp://camera.invalid/lobby",
        status: "online",
        online: true,
    },
    CameraSeed {
        key: "camera-parking",
        name: "Parking Lot",
        location: "Building A - Parking",
        rtsp_url: "rtsp://camera.invalid/parking",
        status: "online",
        online: true,
    },
    CameraSeed {
        key: "camera-warehouse",
        name: "Warehouse",
        location: "Building B - Warehouse",
        rtsp_url: "rtsp://camera.invalid/warehouse",
        status: "offline",
        online: false,
    },
];

pub(crate) const EVENTS: &[EventSeed] = &[
    EventSeed {
        key: "event-lobby-person",
        camera_key: "camera-lobby",
        event_type: "person",
        severity: "high",
        confidence: 0.94,
        description: "Person detected near the lobby entrance",
        minutes_ago: 8,
        ack_minutes_ago: None,
    },
    EventSeed {
        key: "event-parking-vehicle",
        camera_key: "camera-parking",
        event_type: "vehicle",
        severity: "medium",
        confidence: 0.88,
        description: "Vehicle detected in the parking lot",
        minutes_ago: 22,
        ack_minutes_ago: None,
    },
    EventSeed {
        key: "event-lobby-motion",
        camera_key: "camera-lobby",
        event_type: "motion",
        severity: "medium",
        confidence: 0.81,
        description: "Motion detected at reception",
        minutes_ago: 60,
        ack_minutes_ago: Some(30),
    },
    EventSeed {
        key: "event-warehouse-motion",
        camera_key: "camera-warehouse",
        event_type: "motion",
        severity: "low",
        confidence: 0.71,
        description: "Motion detected after hours",
        minutes_ago: 180,
        ack_minutes_ago: Some(120),
    },
];

pub(crate) const SNAPSHOTS: &[SnapshotSeed] = &[
    SnapshotSeed {
        key: "snapshot-lobby-person",
        camera_key: "camera-lobby",
        event_key: "event-lobby-person",
        storage_path: DRIVE_LOBBY_SNAPSHOT,
        width: 1280,
        height: 720,
        file_size: 1_824,
        minutes_ago: 8,
    },
    SnapshotSeed {
        key: "snapshot-parking-vehicle",
        camera_key: "camera-parking",
        event_key: "event-parking-vehicle",
        storage_path: DRIVE_PARKING_SNAPSHOT,
        width: 1280,
        height: 720,
        file_size: 1_640,
        minutes_ago: 22,
    },
    SnapshotSeed {
        key: "snapshot-warehouse-motion",
        camera_key: "camera-warehouse",
        event_key: "event-warehouse-motion",
        storage_path: DRIVE_WAREHOUSE_SNAPSHOT,
        width: 1280,
        height: 720,
        file_size: 1_512,
        minutes_ago: 180,
    },
];
