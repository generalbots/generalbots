//! Pure invoice credit-review rules (#4389, #4390).
//!
//! Importing a credit, matching a suggestion or opening the review panel can
//! never settle an invoice. Only an explicit reviewer confirmation mutates
//! the invoice, and every mutation is keyed by an idempotency token with the
//! invoice/credit revisions revalidated first.

use std::collections::BTreeSet;
use std::fmt;

/// Status of an imported bank movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreditStatus {
    Pending,
    Posted,
    Removed,
    Reversed,
}

impl CreditStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Posted => "posted",
            Self::Removed => "removed",
            Self::Reversed => "reversed",
        }
    }
}

/// Posted credit available for invoice review, already masked for UI output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credit {
    pub id: String,
    pub branch_id: String,
    pub account_masked: String,
    pub booking_date: String,
    pub amount_minor: i64,
    pub currency: String,
    pub status: CreditStatus,
    pub allocated_minor: i64,
    pub linked_payment_id: Option<String>,
    pub safe_payer_reference: Option<String>,
    pub source_reference: Option<String>,
    pub revision: u64,
}

/// Invoice balance snapshot used for optimistic concurrency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invoice {
    pub id: String,
    pub invoice_number: Option<String>,
    pub branch_id: String,
    pub currency: String,
    pub total_minor: i64,
    pub paid_minor: i64,
    pub due_minor: i64,
    pub status: String,
    pub reference: Option<String>,
    pub revision: u64,
}

/// Payment already recorded manually or through checkout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingPayment {
    pub id: String,
    pub branch_id: String,
    pub currency: String,
    pub amount_minor: i64,
    pub payment_reference: Option<String>,
}

/// Why a credit was suggested or flagged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchReason {
    AmountAndReference,
    ExistingPaymentEvidence,
    ExactAmountUnique,
    AmbiguousDuplicate,
    AmountAndPayerReference,
}

impl MatchReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AmountAndReference => "amount_and_reference",
            Self::ExistingPaymentEvidence => "existing_payment_evidence",
            Self::ExactAmountUnique => "exact_amount_unique",
            Self::AmbiguousDuplicate => "ambiguous_duplicate",
            Self::AmountAndPayerReference => "amount_and_payer_reference",
        }
    }
}

/// Candidate row displayed in the invoice balance review panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub credit_id: String,
    pub masked_account: String,
    pub booking_date: String,
    pub amount_minor: i64,
    pub currency: String,
    pub safe_payer_reference: Option<String>,
    pub remaining_minor: i64,
    pub reasons: Vec<MatchReason>,
    pub suggested: bool,
    pub existing_payment_id: Option<String>,
}

/// Effect of confirming a credit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmationEffect {
    PostNewPayment {
        amount_minor: i64,
        invoice_new_paid_minor: i64,
        invoice_new_due_minor: i64,
        invoice_new_status: String,
    },
    LinkExistingEvidence {
        payment_id: String,
    },
}

/// Preview shown before the reviewer commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationPreview {
    pub credit_id: String,
    pub invoice_id: String,
    pub amount_minor: i64,
    pub currency: String,
    pub before_due_minor: i64,
    pub after_due_minor: i64,
    pub before_status: String,
    pub after_status: String,
    pub effect: ConfirmationEffect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReviewError {
    BranchMismatch,
    CurrencyMismatch,
    CreditNotPosted,
    InvalidAmount,
    Overpayment,
    OverCredit,
    AlreadyAllocated,
    InvoiceNotOpen,
    InvoiceNotFound,
    CreditNotFound,
    StaleView,
    ExistingPaymentEvidenceMismatch,
    IdempotencyConflict,
}

impl fmt::Display for ReviewError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::BranchMismatch => "credit and invoice belong to different branches",
            Self::CurrencyMismatch => "credit and invoice currencies differ",
            Self::CreditNotPosted => "only posted credits can be allocated",
            Self::InvalidAmount => "allocation amount must be greater than zero",
            Self::Overpayment => "allocation exceeds the invoice open balance",
            Self::OverCredit => "allocation exceeds the available credit",
            Self::AlreadyAllocated => "credit already has an allocation or evidence link",
            Self::InvoiceNotOpen => "invoice is not open for settlement",
            Self::InvoiceNotFound => "invoice not found in this branch",
            Self::CreditNotFound => "credit not found in this branch",
            Self::StaleView => "invoice or credit changed; refresh and decide again",
            Self::ExistingPaymentEvidenceMismatch => {
                "existing payment evidence does not match the invoice or credit"
            }
            Self::IdempotencyConflict => "idempotency key was used for a different decision",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for ReviewError {}

fn same_text(left: &str, right: &str) -> bool {
    left.trim().eq_ignore_ascii_case(right.trim())
}

fn reference_matches(credit: &Credit, invoice: &Invoice) -> bool {
    let Some(reference) = credit
        .source_reference
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return false;
    };
    if same_text(reference, &invoice.id) {
        return true;
    }
    if invoice
        .invoice_number
        .as_deref()
        .is_some_and(|number| same_text(reference, number))
    {
        return true;
    }
    invoice
        .reference
        .as_deref()
        .is_some_and(|value| same_text(reference, value))
}

fn matching_existing_payment<'a>(
    invoice: &Invoice,
    credit: &Credit,
    existing_payments: &'a [ExistingPayment],
) -> Result<Option<&'a ExistingPayment>, ReviewError> {
    let Some(reference) = credit
        .source_reference
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    else {
        return Ok(None);
    };
    let matched: Vec<&ExistingPayment> = existing_payments
        .iter()
        .filter(|payment| {
            payment
                .payment_reference
                .as_deref()
                .is_some_and(|value| same_text(value, reference))
        })
        .collect();
    if matched.len() > 1 {
        return Err(ReviewError::ExistingPaymentEvidenceMismatch);
    }
    let matched = matched.into_iter().next();
    if let Some(payment) = matched {
        if payment.branch_id != invoice.branch_id
            || !same_text(&payment.currency, &invoice.currency)
            || payment.amount_minor != credit.amount_minor
        {
            return Err(ReviewError::ExistingPaymentEvidenceMismatch);
        }
    }
    Ok(matched)
}

/// Suggests posted incoming credits for one invoice. Eligible rows are in the
/// same branch and currency; identical amounts from different payers are
/// surfaced as ambiguous until the reviewer explicitly selects one.
pub fn suggest_credits(
    invoice: &Invoice,
    credits: &[Credit],
    existing_payments: &[ExistingPayment],
) -> Vec<Candidate> {
    let eligible: Vec<&Credit> = credits
        .iter()
        .filter(|credit| {
            credit.branch_id == invoice.branch_id
                && same_text(&credit.currency, &invoice.currency)
                && credit.status == CreditStatus::Posted
                && credit.amount_minor > 0
                && credit.allocated_minor == 0
                && credit.linked_payment_id.is_none()
                && credit.amount_minor - credit.allocated_minor > 0
        })
        .collect();

    let mut amount_counts: Vec<(i64, usize)> = Vec::new();
    for credit in &eligible {
        match amount_counts
            .iter_mut()
            .find(|(amount, _)| *amount == credit.amount_minor)
        {
            Some((_, count)) => *count += 1,
            None => amount_counts.push((credit.amount_minor, 1)),
        }
    }

    eligible
        .into_iter()
        .map(|credit| {
            let mut reasons = Vec::new();
            let mut existing_payment_id = None;
            let existing_match = matching_existing_payment(invoice, credit, existing_payments);
            let suggested = if existing_match.is_err() {
                reasons.push(MatchReason::AmbiguousDuplicate);
                false
            } else if let Ok(Some(payment)) = existing_match {
                existing_payment_id = Some(payment.id.clone());
                reasons.push(MatchReason::ExistingPaymentEvidence);
                true
            } else if reference_matches(credit, invoice) {
                reasons.push(MatchReason::AmountAndReference);
                true
            } else {
                let duplicate = amount_counts
                    .iter()
                    .find(|(amount, _)| *amount == credit.amount_minor)
                    .map(|(_, count)| *count > 1)
                    .unwrap_or(false);
                if duplicate {
                    reasons.push(MatchReason::AmbiguousDuplicate);
                    false
                } else {
                    reasons.push(MatchReason::ExactAmountUnique);
                    if credit.safe_payer_reference.is_some() {
                        reasons.push(MatchReason::AmountAndPayerReference);
                    }
                    true
                }
            };
            Candidate {
                credit_id: credit.id.clone(),
                masked_account: credit.account_masked.clone(),
                booking_date: credit.booking_date.clone(),
                amount_minor: credit.amount_minor,
                currency: credit.currency.clone(),
                safe_payer_reference: credit.safe_payer_reference.clone(),
                remaining_minor: credit.amount_minor - credit.allocated_minor,
                reasons,
                suggested,
                existing_payment_id,
            }
        })
        .collect()
}

fn invoice_status_allows_posting(status: &str) -> bool {
    !matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "void" | "voided" | "cancelled" | "canceled"
    )
}

/// Validates and previews one allocation without mutating anything.
pub fn preview_allocation(
    invoice: &Invoice,
    credit: &Credit,
    amount_minor: i64,
    existing_payments: &[ExistingPayment],
) -> Result<AllocationPreview, ReviewError> {
    if credit.branch_id != invoice.branch_id {
        return Err(ReviewError::BranchMismatch);
    }
    if !same_text(&credit.currency, &invoice.currency) {
        return Err(ReviewError::CurrencyMismatch);
    }
    if credit.status != CreditStatus::Posted {
        return Err(ReviewError::CreditNotPosted);
    }
    if amount_minor <= 0 {
        return Err(ReviewError::InvalidAmount);
    }
    if credit.allocated_minor != 0 || credit.linked_payment_id.is_some() {
        return Err(ReviewError::AlreadyAllocated);
    }
    if amount_minor > credit.amount_minor {
        return Err(ReviewError::OverCredit);
    }
    if !invoice_status_allows_posting(&invoice.status) {
        return Err(ReviewError::InvoiceNotOpen);
    }

    if let Some(payment) = matching_existing_payment(invoice, credit, existing_payments)? {
        if amount_minor != credit.amount_minor || payment.amount_minor != credit.amount_minor {
            return Err(ReviewError::ExistingPaymentEvidenceMismatch);
        }
        return Ok(AllocationPreview {
            credit_id: credit.id.clone(),
            invoice_id: invoice.id.clone(),
            amount_minor,
            currency: invoice.currency.clone(),
            before_due_minor: invoice.due_minor,
            after_due_minor: invoice.due_minor,
            before_status: invoice.status.clone(),
            after_status: invoice.status.clone(),
            effect: ConfirmationEffect::LinkExistingEvidence {
                payment_id: payment.id.clone(),
            },
        });
    }

    if amount_minor > invoice.due_minor {
        return Err(ReviewError::Overpayment);
    }
    let new_paid = invoice.paid_minor + amount_minor;
    let new_due = invoice.due_minor - amount_minor;
    let new_status = if new_due == 0 {
        "paid".to_string()
    } else if new_paid > 0 {
        "partial".to_string()
    } else {
        invoice.status.clone()
    };
    Ok(AllocationPreview {
        credit_id: credit.id.clone(),
        invoice_id: invoice.id.clone(),
        amount_minor,
        currency: invoice.currency.clone(),
        before_due_minor: invoice.due_minor,
        after_due_minor: new_due,
        before_status: invoice.status.clone(),
        after_status: new_status.clone(),
        effect: ConfirmationEffect::PostNewPayment {
            amount_minor,
            invoice_new_paid_minor: new_paid,
            invoice_new_due_minor: new_due,
            invoice_new_status: new_status,
        },
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewAction {
    Confirm,
    Dismiss,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRequest {
    pub credit_id: String,
    pub invoice_id: String,
    pub action: ReviewAction,
    pub reviewer_id: String,
    pub reason: String,
    pub expected_invoice_revision: u64,
    pub expected_credit_revision: u64,
    pub idempotency_key: String,
    pub now: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AllocationKind {
    NewPayment {
        payment_id: String,
    },
    LinkedExistingEvidence {
        payment_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub id: String,
    pub credit_id: String,
    pub invoice_id: String,
    pub branch_id: String,
    pub amount_minor: i64,
    pub currency: String,
    pub payment_id: String,
    pub kind: AllocationKind,
    pub reviewer_id: String,
    pub reason: String,
    pub decided_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRecord {
    pub id: String,
    pub credit_id: String,
    pub invoice_id: String,
    pub action: String,
    pub reviewer_id: String,
    pub reason: String,
    pub decided_at: i64,
    pub before_due_minor: i64,
    pub after_due_minor: i64,
    pub allocation_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscrepancyDecision {
    AcceptCorrection,
    RejectCorrection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Discrepancy {
    pub id: String,
    pub allocation_id: String,
    pub credit_id: String,
    pub invoice_id: String,
    pub reason: String,
    pub original_amount_minor: i64,
    pub corrected_amount_minor: Option<i64>,
    pub corrected_status: Option<CreditStatus>,
    pub raised_at: i64,
    pub resolved: bool,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionOutcome {
    Confirmed {
        allocation: Allocation,
        preview: AllocationPreview,
    },
    Dismissed {
        credit_id: String,
        reviewer_id: String,
    },
    Cancelled {
        credit_id: String,
    },
}

/// Durable review state: append-only decisions and allocations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReviewState {
    pub records: Vec<ReviewRecord>,
    pub allocations: Vec<Allocation>,
    pub discrepancies: Vec<Discrepancy>,
    pub dismissed: BTreeSet<String>,
    idempotency: Vec<(String, DecisionOutcome)>,
}

impl ReviewState {
    pub fn outcome_for(&self, idempotency_key: &str) -> Option<&DecisionOutcome> {
        self.idempotency
            .iter()
            .find(|(key, _)| key == idempotency_key)
            .map(|(_, outcome)| outcome)
    }

    pub fn allocation_for_credit(&self, credit_id: &str) -> Option<&Allocation> {
        self.allocations
            .iter()
            .find(|allocation| allocation.credit_id == credit_id)
    }
}

/// Applies one explicit reviewer decision. Duplicate delivery of the same
/// idempotency key returns the original outcome without a second posting; a
/// stale revision or another reviewer's winning decision is rejected.
pub fn decide(
    state: &mut ReviewState,
    invoice: &mut Invoice,
    credit: &mut Credit,
    existing_payments: &[ExistingPayment],
    request: &ReviewRequest,
) -> Result<DecisionOutcome, ReviewError> {
    if let Some(previous) = state.outcome_for(&request.idempotency_key) {
        return Ok(previous.clone());
    }
    if request.invoice_id != invoice.id || request.credit_id != credit.id {
        return Err(ReviewError::StaleView);
    }
    if request.action == ReviewAction::Cancel {
        let outcome = DecisionOutcome::Cancelled {
            credit_id: credit.id.clone(),
        };
        state
            .idempotency
            .push((request.idempotency_key.clone(), outcome.clone()));
        return Ok(outcome);
    }
    if request.expected_invoice_revision != invoice.revision
        || request.expected_credit_revision != credit.revision
    {
        return Err(ReviewError::StaleView);
    }

    if request.action == ReviewAction::Dismiss {
        if state.allocation_for_credit(&credit.id).is_some() {
            return Err(ReviewError::AlreadyAllocated);
        }
        state.dismissed.insert(credit.id.clone());
        state.records.push(ReviewRecord {
            id: format!("review-{}", request.idempotency_key),
            credit_id: credit.id.clone(),
            invoice_id: invoice.id.clone(),
            action: "dismiss".to_string(),
            reviewer_id: request.reviewer_id.clone(),
            reason: request.reason.clone(),
            decided_at: request.now,
            before_due_minor: invoice.due_minor,
            after_due_minor: invoice.due_minor,
            allocation_id: None,
        });
        let outcome = DecisionOutcome::Dismissed {
            credit_id: credit.id.clone(),
            reviewer_id: request.reviewer_id.clone(),
        };
        state
            .idempotency
            .push((request.idempotency_key.clone(), outcome.clone()));
        return Ok(outcome);
    }

    if state.dismissed.contains(&credit.id) {
        return Err(ReviewError::AlreadyAllocated);
    }
    if state.allocation_for_credit(&credit.id).is_some() {
        return Err(ReviewError::AlreadyAllocated);
    }

    let amount_minor = credit.amount_minor;
    let preview = preview_allocation(invoice, credit, amount_minor, existing_payments)?;
    let allocation_id = format!("alloc-{}", request.idempotency_key);
    let payment_id = match &preview.effect {
        ConfirmationEffect::PostNewPayment { .. } => format!("pay-{}", request.idempotency_key),
        ConfirmationEffect::LinkExistingEvidence { payment_id } => payment_id.clone(),
    };
    let kind = match &preview.effect {
        ConfirmationEffect::PostNewPayment { .. } => AllocationKind::NewPayment {
            payment_id: payment_id.clone(),
        },
        ConfirmationEffect::LinkExistingEvidence { .. } => AllocationKind::LinkedExistingEvidence {
            payment_id: payment_id.clone(),
        },
    };

    match &preview.effect {
        ConfirmationEffect::PostNewPayment {
            invoice_new_paid_minor,
            invoice_new_due_minor,
            invoice_new_status,
            ..
        } => {
            invoice.paid_minor = *invoice_new_paid_minor;
            invoice.due_minor = *invoice_new_due_minor;
            invoice.status = invoice_new_status.clone();
            invoice.revision = invoice.revision.saturating_add(1);
            credit.allocated_minor = amount_minor;
            credit.revision = credit.revision.saturating_add(1);
        }
        ConfirmationEffect::LinkExistingEvidence { .. } => {
            credit.linked_payment_id = Some(payment_id.clone());
            credit.revision = credit.revision.saturating_add(1);
        }
    }

    let allocation = Allocation {
        id: allocation_id.clone(),
        credit_id: credit.id.clone(),
        invoice_id: invoice.id.clone(),
        branch_id: invoice.branch_id.clone(),
        amount_minor,
        currency: invoice.currency.clone(),
        payment_id,
        kind,
        reviewer_id: request.reviewer_id.clone(),
        reason: request.reason.clone(),
        decided_at: request.now,
    };
    state.allocations.push(allocation.clone());
    state.records.push(ReviewRecord {
        id: format!("review-{}", request.idempotency_key),
        credit_id: credit.id.clone(),
        invoice_id: invoice.id.clone(),
        action: "confirm".to_string(),
        reviewer_id: request.reviewer_id.clone(),
        reason: request.reason.clone(),
        decided_at: request.now,
        before_due_minor: preview.before_due_minor,
        after_due_minor: preview.after_due_minor,
        allocation_id: Some(allocation_id),
    });
    let outcome = DecisionOutcome::Confirmed {
        allocation,
        preview,
    };
    state
        .idempotency
        .push((request.idempotency_key.clone(), outcome.clone()));
    Ok(outcome)
}

/// Records a later bank correction against an already confirmed credit. The
/// allocation and invoice stay intact; a reviewable discrepancy is raised.
pub fn record_credit_correction(
    state: &mut ReviewState,
    credit: &mut Credit,
    corrected_status: CreditStatus,
    corrected_amount_minor: Option<i64>,
    reason: &str,
    now: i64,
) -> Result<Discrepancy, ReviewError> {
    let allocation = state
        .allocation_for_credit(&credit.id)
        .cloned()
        .ok_or(ReviewError::CreditNotFound)?;
    let original_amount = allocation.amount_minor;
    let discrepancy = Discrepancy {
        id: format!("disc-{}-{}", credit.id, state.discrepancies.len() + 1),
        allocation_id: allocation.id.clone(),
        credit_id: credit.id.clone(),
        invoice_id: invoice_id_for(&allocation),
        reason: reason.to_string(),
        original_amount_minor: original_amount,
        corrected_amount_minor,
        corrected_status: Some(corrected_status),
        raised_at: now,
        resolved: false,
        resolution: None,
    };
    state.discrepancies.push(discrepancy.clone());
    if let Some(amount) = corrected_amount_minor {
        credit.amount_minor = amount;
    }
    if credit.status != corrected_status {
        credit.status = corrected_status;
    }
    credit.revision = credit.revision.saturating_add(1);
    Ok(discrepancy)
}

fn invoice_id_for(allocation: &Allocation) -> String {
    allocation.invoice_id.clone()
}

/// Resolves a discrepancy through an explicit authorized decision without
/// rewriting the original invoice or removing the allocation.
pub fn resolve_discrepancy(
    state: &mut ReviewState,
    discrepancy_id: &str,
    reviewer_id: &str,
    decision: DiscrepancyDecision,
    reason: &str,
    now: i64,
) -> Result<ReviewRecord, ReviewError> {
    let Some(discrepancy) = state
        .discrepancies
        .iter_mut()
        .find(|item| item.id == discrepancy_id)
    else {
        return Err(ReviewError::CreditNotFound);
    };
    discrepancy.resolved = true;
    let label = match decision {
        DiscrepancyDecision::AcceptCorrection => "accept_correction",
        DiscrepancyDecision::RejectCorrection => "reject_correction",
    };
    discrepancy.resolution = Some(format!("{label}:{reason}"));
    let record = ReviewRecord {
        id: format!("review-discrepancy-{}", state.records.len() + 1),
        credit_id: discrepancy.credit_id.clone(),
        invoice_id: discrepancy.invoice_id.clone(),
        action: label.to_string(),
        reviewer_id: reviewer_id.to_string(),
        reason: reason.to_string(),
        decided_at: now,
        before_due_minor: 0,
        after_due_minor: 0,
        allocation_id: Some(discrepancy.allocation_id.clone()),
    };
    state.records.push(record.clone());
    Ok(record)
}
