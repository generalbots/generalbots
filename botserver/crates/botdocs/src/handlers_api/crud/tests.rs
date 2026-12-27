    use super::*;
    use botcore::{CgroupMemory, CgroupSource, MemoryAdmission, MemoryPolicy};

    fn gate() -> MemoryAdmission {
        MemoryAdmission::new(MemoryPolicy::from_ceiling(CgroupMemory {
            limit_bytes: 4096 * 1024 * 1024,
            current_bytes: None,
            source: CgroupSource::V2,
        }))
    }

    #[test]
    fn save_payload_and_typed_cap_refusal() {
        assert_eq!(save_payload_bytes("hello", "budget", Some("append")), 17);
        assert_eq!(save_payload_bytes("hello", "", None), 5);
        let bytes = save_payload_bytes(&"x".repeat(9 * 1024 * 1024), "salary", None);
        let result = gate().try_admit(WorkClass::OfficeJsonSave, bytes);
        assert!(result.is_err());
        if let Err(error) = result {
            assert_eq!(error.status_code(), StatusCode::PAYLOAD_TOO_LARGE);
            assert_eq!(error.code(), "office_payload_too_large");
            assert!(!error.json_body().to_string().contains("salary"));
        }
    }
