// SaaS / cloud control-plane tables.
//
// Canonical home (#1497). These tables were declared only inside
// `botcloud/src/schema_ext.rs`; the declarations were moved here verbatim, so
// the column order (and therefore every `#[derive(Queryable)]` mapping in the
// consuming crate) is unchanged. Verified against the database by
// `scripts/schema_db_audit.py` — see `issues/schema/db_audit.md` (#1519).

diesel::table! {
    cloud_workspaces (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        name -> Varchar,
        description -> Nullable<Text>,
        icon -> Nullable<Varchar>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    workspace_resources (id) {
        id -> Uuid,
        workspace_id -> Uuid,
        org_id -> Uuid,
        store_item_id -> Varchar,
        name -> Varchar,
        resource_type -> Varchar,
        status -> Varchar,
        config -> Nullable<Jsonb>,
        provisioned_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    cloud_vouchers (id) {
        id -> Uuid,
        code -> Varchar,
        plan -> Varchar,
        trial_days -> Int4,
        max_uses -> Int4,
        uses_count -> Int4,
        created_by -> Nullable<Uuid>,
        expires_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    cloud_voucher_redemptions (id) {
        id -> Uuid,
        voucher_id -> Uuid,
        contact_id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        subscription_id -> Nullable<Uuid>,
        trial_days -> Int4,
        redeemed_at -> Timestamptz,
    }
}

diesel::table! {
    cloud_audit_log (id) {
        id -> Uuid,
        branch_id -> Uuid,
        actor_email -> Nullable<Varchar>,
        action -> Varchar,
        entity -> Varchar,
        entity_id -> Nullable<Varchar>,
        details -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    billing_customers (id) {
        id -> Uuid,
        branch_id -> Uuid,
        stripe_customer_id -> Varchar,
        email -> Varchar,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    billing_payment_methods (id) {
        id -> Uuid,
        branch_id -> Uuid,
        stripe_customer_id -> Varchar,
        stripe_pm_id -> Varchar,
        brand -> Varchar,
        last4 -> Varchar,
        exp_month -> Int4,
        exp_year -> Int4,
        is_default -> Bool,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    // #4232 — idempotent additional-bot creation and provisioning ledger.
    cloud_bot_provisions (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        subscription_id -> Nullable<Uuid>,
        requested_by -> Nullable<Uuid>,
        bot_id -> Uuid,
        #[max_length = 255]
        bot_name -> Varchar,
        #[max_length = 255]
        bot_slug -> Varchar,
        workspace_id -> Nullable<Uuid>,
        #[max_length = 255]
        template -> Nullable<Varchar>,
        #[max_length = 64]
        fingerprint -> Varchar,
        #[max_length = 24]
        status -> Varchar,
        #[max_length = 64]
        error_code -> Nullable<Varchar>,
        reserved_slot -> Bool,
        attempts -> Int4,
        last_attempt_at -> Nullable<Timestamptz>,
        ready_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    bot_domains (id) {
        id -> Uuid,
        domain -> Varchar,
        bot_id -> Uuid,
        org_id -> Nullable<Uuid>,
        branch_id -> Nullable<Uuid>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

// #4238 / #4239 — provider commercial workspace, timeline outbox and grants.
diesel::table! {
    provider_workspace_settings (provider_org_id) {
        provider_org_id -> Uuid,
        operating_branch_id -> Uuid,
        timezone -> Varchar,
        default_currency -> Varchar,
        lead_policy -> Varchar,
        consent_required -> Bool,
        pipeline_mapping -> Jsonb,
        settlement_configured -> Bool,
        domain_verified -> Bool,
        test_checkout_passed -> Bool,
        first_offer_id -> Nullable<Uuid>,
        offer_share_slug -> Nullable<Varchar>,
        last_sync_at -> Nullable<Timestamptz>,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    provider_workspace_grants (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        user_id -> Nullable<Uuid>,
        user_email -> Varchar,
        role -> Varchar,
        extra_scopes -> Jsonb,
        granted_by -> Nullable<Uuid>,
        granted_by_email -> Nullable<Varchar>,
        granted_at -> Timestamptz,
        revoked_at -> Nullable<Timestamptz>,
        revoked_by -> Nullable<Uuid>,
        revoked_by_email -> Nullable<Varchar>,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    provider_commercial_events (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        provider_branch_id -> Nullable<Uuid>,
        customer_relationship_id -> Uuid,
        customer_org_id -> Uuid,
        customer_branch_id -> Nullable<Uuid>,
        source_event_id -> Varchar,
        source -> Varchar,
        event_kind -> Varchar,
        purchase_intent_key -> Nullable<Varchar>,
        stable_identity -> Nullable<Varchar>,
        customer_name -> Varchar,
        customer_email -> Varchar,
        quote_id -> Nullable<Uuid>,
        invoice_id -> Nullable<Uuid>,
        order_id -> Nullable<Uuid>,
        offer_revision -> Nullable<Varchar>,
        amount -> Nullable<Numeric>,
        currency -> Nullable<Varchar>,
        requirements -> Jsonb,
        consent_email -> Bool,
        consent_whatsapp -> Bool,
        verified_email -> Bool,
        responsible_owner_id -> Nullable<Uuid>,
        payload -> Jsonb,
        occurred_at -> Timestamptz,
        status -> Varchar,
        attempts -> Int4,
        last_error -> Nullable<Text>,
        processed_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    provider_commercial_links (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        provider_branch_id -> Uuid,
        customer_org_id -> Uuid,
        customer_branch_id -> Nullable<Uuid>,
        relationship_key -> Varchar,
        link_kind -> Varchar,
        entity_id -> Nullable<Uuid>,
        external_ref -> Nullable<Varchar>,
        metadata -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    provider_review_items (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        provider_branch_id -> Nullable<Uuid>,
        customer_org_id -> Nullable<Uuid>,
        event_id -> Nullable<Uuid>,
        kind -> Varchar,
        summary -> Text,
        status -> Varchar,
        resolved_by -> Nullable<Uuid>,
        resolved_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    provider_audit_log (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        actor_user_id -> Nullable<Uuid>,
        actor_email -> Nullable<Varchar>,
        action -> Varchar,
        entity -> Varchar,
        entity_id -> Nullable<Varchar>,
        reason -> Nullable<Text>,
        details -> Jsonb,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    provider_offers (id) {
        id -> Uuid,
        provider_org_id -> Uuid,
        provider_branch_id -> Uuid,
        product_id -> Nullable<Uuid>,
        plan -> Varchar,
        name -> Varchar,
        description -> Nullable<Text>,
        amount -> Numeric,
        currency -> Varchar,
        billing_period -> Varchar,
        revision -> Int4,
        is_active -> Bool,
        requirements -> Jsonb,
        created_by -> Nullable<Uuid>,
        created_by_email -> Nullable<Varchar>,
        created_at -> Timestamptz,
    }
}

// #4236 — Private Cloud quote requests are inquiries only: no invoice,
// subscription or compute resource is created from this table.
diesel::table! {
    private_cloud_quote_requests (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        provider -> Varchar,
        seller -> Varchar,
        reference -> Varchar,
        owner -> Varchar,
        status -> Varchar,
        purchase_mode -> Varchar,
        deployment_mode -> Varchar,
        offer_id -> Varchar,
        contact_name -> Varchar,
        contact_email -> Varchar,
        company -> Nullable<Varchar>,
        region -> Varchar,
        capacity -> Nullable<Varchar>,
        data_residency -> Nullable<Varchar>,
        network_requirements -> Nullable<Text>,
        notes -> Nullable<Text>,
        contact_consent -> Bool,
        idempotency_key -> Nullable<Varchar>,
        billing_quote_id -> Nullable<Uuid>,
        xrm_contact_id -> Nullable<Uuid>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

// #4236 — Durable deployment job separating infrastructure readiness from
// workspace readiness, with ownership, operator, data location and billing start.
diesel::table! {
    private_cloud_deployments (id) {
        id -> Uuid,
        org_id -> Uuid,
        branch_id -> Uuid,
        workspace_id -> Nullable<Uuid>,
        quote_request_id -> Nullable<Uuid>,
        provider -> Varchar,
        seller -> Varchar,
        offer_id -> Varchar,
        purchase_mode -> Varchar,
        deployment_mode -> Varchar,
        ownership -> Varchar,
        operator -> Varchar,
        data_location -> Varchar,
        billing_start -> Varchar,
        status -> Varchar,
        sku -> Varchar,
        region -> Varchar,
        cost_cents -> Nullable<Int8>,
        currency -> Varchar,
        approved_by -> Nullable<Uuid>,
        approved_at -> Nullable<Timestamptz>,
        external_resource_id -> Nullable<Varchar>,
        infrastructure_ready -> Bool,
        workspace_ready -> Bool,
        validated_at -> Nullable<Timestamptz>,
        support_trail -> Jsonb,
        config -> Jsonb,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

// #4591 — Cloud login identity-provider metadata. The OAuth client secret is
// stored only in Vault (`secret/gbo/cloud/auth-providers/<provider>`); this
// table stores the non-secret configuration and optimistic-lock version.
diesel::table! {
    cloud_auth_providers (id) {
        id -> Uuid,
        #[max_length = 32]
        provider -> Varchar,
        enabled -> Bool,
        #[max_length = 255]
        client_id -> Varchar,
        #[max_length = 128]
        microsoft_tenant -> Nullable<Varchar>,
        allowed_email_domains -> Jsonb,
        #[max_length = 700]
        redirect_uri -> Varchar,
        version -> Int8,
        secret_version -> Int8,
        #[max_length = 320]
        updated_by -> Nullable<Varchar>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}
