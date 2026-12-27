use super::*;

use super::*;
    #[test]
    fn permission_denial_has_no_document_id_or_package_detail() {
        let (status, Json(body)) = denied();
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(body["code"], "docs_acl_denied");
        assert!(body.get("doc_id").is_none());
    }

    #[test]
    fn invalid_document_ids_are_rejected() {
        for id in ["", ".", "..", "current", "a/b", "a\\b"] {
            assert!(validate_doc_id(id).is_err(), "{id} should be refused");
        }
        assert!(validate_doc_id("doc-123").is_ok());
    }
