use super::revalidate_text_replacement;
use botooxml::bridge::{BridgeError, MAX_DOCUMENT_BYTES};

#[test]
fn bridge_revalidation_accepts_bounded_replacements_and_noops() {
    assert_eq!(
        revalidate_text_replacement("Repeated text", "Edited 😀"),
        Ok(())
    );
    assert_eq!(
        revalidate_text_replacement("Repeated text", "Repeated text"),
        Ok(())
    );
}

#[test]
fn bridge_revalidation_refuses_oversized_text_before_storage() {
    let huge = "x".repeat(MAX_DOCUMENT_BYTES + 1);
    assert_eq!(
        revalidate_text_replacement("Repeated text", &huge),
        Err(BridgeError::TooLarge)
    );
    assert_eq!(
        revalidate_text_replacement(&huge, "Edited"),
        Err(BridgeError::TooLarge)
    );
}
