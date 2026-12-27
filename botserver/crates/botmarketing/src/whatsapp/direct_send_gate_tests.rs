    use super::*;
    use crate::compliance::{SendGateDecision, SuppressionKey, SuppressionStore};

    /// The shared gate is pure with respect to the HTTP layer: a suppressed
    /// address must be refused even when its consent record says opted-in.
    #[test]
    fn suppressed_address_is_refused_even_with_opt_in() {
        let branch = Uuid::new_v4();
        let address = format!("optedin-{}@example.invalid", Uuid::new_v4());
        SuppressionStore::global()
            .add(SuppressionKey::new(branch, MarketingChannel::Email, &address))
            .expect("test suppression store available");

        let decision = evaluate_send_gate(
            branch,
            MarketingChannel::Email,
            &address,
            None,
            Some(true),
            None,
        );
        assert_eq!(decision, SendGateDecision::Suppressed);
        assert!(!decision.is_allowed());
    }

    #[test]
    fn unsubscribed_status_and_opted_out_contact_are_refused() {
        let branch = Uuid::new_v4();
        let address = format!("unsubscribed-{}@example.invalid", Uuid::new_v4());
        let status = evaluate_send_gate(
            branch,
            MarketingChannel::Email,
            &address,
            Some("unsubscribed"),
            Some(true),
            None,
        );
        assert_eq!(status, SendGateDecision::Suppressed);

        let opted_out = evaluate_send_gate(
            branch,
            MarketingChannel::Email,
            &format!("optout-{address}"),
            None,
            Some(false),
            None,
        );
        assert_eq!(opted_out, SendGateDecision::NoConsent);
    }

    #[test]
    fn consented_unsuppressed_address_is_allowed() {
        let branch = Uuid::new_v4();
        let address = format!("allowed-{}@example.invalid", Uuid::new_v4());
        let decision = evaluate_send_gate(
            branch,
            MarketingChannel::Whatsapp,
            &address,
            Some("sent"),
            Some(true),
            None,
        );
        assert_eq!(decision, SendGateDecision::Allow);
        assert!(decision.is_allowed());
    }
