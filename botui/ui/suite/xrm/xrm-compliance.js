"use strict";
(function() {
    var t = function(key, fallback) {
        return typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
    };

    var REASON_KEYS = {
        missing_legal_name: "xrm-kyc-reason-missing-legal-name",
        missing_tax_id: "xrm-kyc-reason-missing-tax-id",
        no_documents: "xrm-kyc-reason-no-documents",
        documents_pending_verification: "xrm-kyc-reason-pending-documents",
        case_under_review: "xrm-kyc-reason-under-review",
        previous_rejection: "xrm-kyc-reason-previous-rejection",
        stored_risk_score: "xrm-kyc-reason-stored-score"
    };

    var REASON_FALLBACK = {
        missing_legal_name: "Legal name missing",
        missing_tax_id: "Tax id missing",
        no_documents: "No identity document on file",
        documents_pending_verification: "Documents awaiting verification",
        case_under_review: "Case is under review",
        previous_rejection: "A previous case was rejected",
        stored_risk_score: "Stored assessment raised the score"
    };

    var TERMINAL = { approved: true, rejected: true, expired: true };

    function esc(value) {
        return String(value == null ? "" : value).replace(/[&<>"']/g, function(c) {
            return ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c];
        });
    }

    function storedName(name) {
        var base = String(name || "file").split(/[\\/]/).pop() || "file";
        var cleaned = base
            .replace(/[\u0000-\u001f\u007f"'<>|?*]/g, "")
            .replace(/[^\p{L}\p{N}._\- ]/gu, "_")
            .trim();
        if (!cleaned || /^\.+$/.test(cleaned)) return "file";
        return cleaned.length <= 120 ? cleaned : cleaned.slice(0, 120);
    }

    function headers(json) {
        var base = json ? { "Content-Type": "application/json" } : {};
        return window.authHeaders ? window.authHeaders(base) : base;
    }

    function host() {
        var body = document.querySelector("#record-detail-panel .record-detail-body");
        if (!body) return null;
        var section = body.querySelector(".xrm-kyc");
        if (!section) {
            section = document.createElement("section");
            section.className = "record-related xrm-kyc";
            section.setAttribute("aria-live", "polite");
            var timeline = body.querySelector(".record-timeline");
            if (timeline) body.insertBefore(section, timeline);
            else body.appendChild(section);
        }
        return section;
    }

    function reasonLabel(code) {
        return t(REASON_KEYS[code] || "xrm-kyc-reason-unknown", REASON_FALLBACK[code] || code);
    }

    function levelLabel(level) {
        if (level === "high") return t("xrm-kyc-risk-high", "High");
        if (level === "medium") return t("xrm-kyc-risk-medium", "Medium");
        return t("xrm-kyc-risk-low", "Low");
    }

    function dateLabel(value) {
        if (!value) return "";
        var date = new Date(value);
        if (isNaN(date.getTime())) return String(value);
        return date.toLocaleString();
    }

    function renderFacts(pack) {
        var facts = "";
        facts += '<div class="detail-field"><label>' + esc(t("xrm-kyc-legal-name", "Legal name")) +
            "</label><span>" + esc(pack.legal_name || "—") + "</span></div>";
        facts += '<div class="detail-field"><label>' + esc(t("xrm-kyc-tax-id", "Tax id")) +
            "</label><span>" + esc(pack.tax_id_masked || "—") + "</span></div>";
        return '<div class="record-detail-fields">' + facts + "</div>";
    }

    function renderReasons(pack) {
        if (!pack.reasons || pack.reasons.length === 0) {
            return '<div class="lead-detail-empty-timeline">' + esc(t("xrm-kyc-no-reasons", "No risk signals")) + "</div>";
        }
        var chips = pack.reasons.map(function(code) {
            return '<span class="xrm-kyc-chip">' + esc(reasonLabel(code)) + "</span>";
        }).join("");
        return '<div class="xrm-kyc-reasons">' + chips + "</div>";
    }

    function renderDocuments(pack) {
        if (!pack.documents || pack.documents.length === 0) {
            return '<div class="lead-detail-empty-timeline">' + esc(t("xrm-kyc-no-documents", "No identity document on file")) + "</div>";
        }
        var rows = pack.documents.map(function(doc) {
            var open = doc.image_url
                ? '<button type="button" class="btn-secondary" data-kyc-open="' + esc(doc.image_url) +
                  '" data-kyc-name="' + esc(doc.document_number) + '">' +
                  esc(t("xrm-kyc-open-document", "Open file")) + "</button>"
                : "";
            return '<li class="lead-timeline-item">' +
                '<span class="lead-timeline-type">' + esc(doc.document_type) + "</span>" +
                '<span class="lead-timeline-subject">' + esc(doc.document_number) + "</span>" +
                '<span class="lead-timeline-date">' + esc(doc.status) + "</span>" +
                open +
                "</li>";
        }).join("");
        return '<ul class="lead-timeline-list">' + rows + "</ul>";
    }

    function caseActions(kase) {
        if (TERMINAL[kase.status]) return "";
        return '<div class="xrm-kyc-actions">' +
            '<button type="button" class="btn-primary" data-kyc-decision="approve" data-case="' + esc(kase.id) + '">' +
            esc(t("xrm-kyc-approve", "Approve")) + "</button>" +
            '<button type="button" class="btn-secondary" data-kyc-decision="reject" data-case="' + esc(kase.id) + '">' +
            esc(t("xrm-kyc-reject", "Reject")) + "</button>" +
            "</div>";
    }

    function renderCases(pack) {
        if (!pack.cases || pack.cases.length === 0) {
            return '<div class="lead-detail-empty-timeline">' + esc(t("xrm-kyc-empty", "No KYC case for this contact yet")) + "</div>";
        }
        return pack.cases.map(function(kase) {
            var reviewer = kase.reviewed_by_name || t("xrm-kyc-reviewer-unknown", "Reviewer");
            var decided = kase.decided_at ?
                '<div class="xrm-kyc-meta">' + esc(t("xrm-kyc-decided-by", "Decided by")) + ": " +
                esc(reviewer) + " · " + esc(dateLabel(kase.decided_at)) + "</div>" : "";
            var reason = kase.decision_reason ?
                '<div class="xrm-kyc-meta">' + esc(kase.decision_reason) + "</div>" : "";
            return '<div class="xrm-kyc-case">' +
                '<div class="xrm-kyc-case-head"><strong>' + esc(kase.kind) + "</strong>" +
                '<span class="xrm-kyc-badge">' + esc(kase.status) + "</span></div>" +
                decided + reason + caseActions(kase) +
                "</div>";
        }).join("");
    }

    function renderHistory(pack) {
        if (!pack.decisions || pack.decisions.length === 0) return "";
        var rows = pack.decisions.slice(0, 8).map(function(decision) {
            var actor = decision.actor_name || t("xrm-kyc-reviewer-unknown", "Reviewer");
            return '<li class="lead-timeline-item">' +
                '<span class="lead-timeline-type">' + esc(decision.to_status) + "</span>" +
                '<span class="lead-timeline-subject">' + esc(actor) +
                (decision.reason ? " — " + esc(decision.reason) : "") + "</span>" +
                '<span class="lead-timeline-date">' + esc(dateLabel(decision.decided_at)) + "</span>" +
                "</li>";
        }).join("");
        return '<h4 class="lead-detail-subtitle">' + esc(t("xrm-kyc-decision-history", "Decision history")) +
            '</h4><ul class="lead-timeline-list">' + rows + "</ul>";
    }

    function render(pack) {
        var section = host();
        if (!section) return;
        var score = pack.risk_score == null ? "—" : String(pack.risk_score);
        var level = pack.risk_level || "low";
        section.innerHTML =
            '<h4 class="lead-detail-subtitle">' + esc(t("xrm-kyc-heading", "KYC & compliance")) + "</h4>" +
            '<div class="xrm-kyc-score xrm-kyc-' + esc(level) + '">' +
            '<span class="xrm-kyc-score-value">' + esc(score) + "</span>" +
            '<span class="xrm-kyc-score-label">' + esc(t("xrm-kyc-risk-score", "Risk score")) + " · " +
            esc(levelLabel(level)) + "</span></div>" +
            renderReasons(pack) +
            renderFacts(pack) +
            '<h4 class="lead-detail-subtitle">' + esc(t("xrm-kyc-documents", "Documents")) + "</h4>" +
            renderDocuments(pack) +
            '<h4 class="lead-detail-subtitle">' + esc(t("xrm-kyc-cases", "Checks")) + "</h4>" +
            renderCases(pack) +
            '<div class="xrm-kyc-request">' +
            '<input type="text" class="xrm-form-input" data-kyc-document ' +
            'placeholder="' + esc(t("xrm-kyc-request-document", "Document reference (optional)")) + '">' +
            '<label class="btn-secondary">' + esc(t("xrm-kyc-attach-image", "Attach ID image")) +
            '<input type="file" hidden data-kyc-document-file accept="image/*,application/pdf"></label>' +
            '<button type="button" class="btn-secondary" data-kyc-request>' +
            esc(t("xrm-kyc-request", "Request identity check")) + "</button></div>" +
            '<div class="xrm-kyc-meta">' +
            esc(t("xrm-kyc-upload-hint", "The image is stored in the bot Drive and linked to this contact.")) +
            "</div>" +
            '<div class="xrm-kyc-meta">' +
            esc(t("xrm-kyc-confirmation-note", "A decision requires explicit confirmation and is recorded in the audit trail.")) +
            "</div>" +
            renderHistory(pack) +
            '<div class="xrm-kyc-status" role="status" aria-live="polite"></div>';
    }

    function feedback(section, message, isError) {
        var box = section && section.querySelector(".xrm-kyc-status");
        if (!box) return;
        box.setAttribute("role", isError ? "alert" : "status");
        box.setAttribute("aria-live", isError ? "assertive" : "polite");
        box.textContent = message;
    }

    function load(contactId) {
        var section = host();
        if (section) {
            section.innerHTML = '<div class="lead-detail-empty-timeline">' +
                esc(t("xrm-kyc-loading", "Loading KYC data…")) + "</div>";
        }
        fetch("/api/kyc/contacts/" + encodeURIComponent(contactId), { headers: headers(false) })
            .then(function(resp) {
                if (!resp.ok) throw new Error(String(resp.status));
                return resp.json();
            })
            .then(function(pack) { render(pack); })
            .catch(function() {
                var target = host();
                if (target) {
                    target.innerHTML = '<div class="lead-detail-empty-timeline">' +
                        esc(t("xrm-kyc-unavailable", "KYC data unavailable")) + "</div>";
                }
            });
    }

    function reload(contactId) {
        if (typeof window.openXrmRecordDetail === "function") {
            window.openXrmRecordDetail("contact", contactId);
            return;
        }
        load(contactId);
    }

    function requestCheck(contactId, document, documentPath) {
        fetch("/api/kyc/contacts/" + encodeURIComponent(contactId) + "/request", {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({ document: document || null, document_path: documentPath || null })
        })
            .then(function(resp) {
                if (!resp.ok) throw new Error(String(resp.status));
                reload(contactId);
            })
            .catch(function() {
                feedback(host(), t("xrm-kyc-request-failed", "Could not request the check."), true);
            });
    }

    function uploadImage(contactId, file, reference) {
        return new Promise(function(resolve, reject) {
            var reader = new FileReader();
            reader.onload = function() {
                var dataUrl = String(reader.result || "");
                var content = dataUrl.indexOf(",") >= 0 ? dataUrl.split(",")[1] : "";
                var path = "kyc/" + contactId + "/" + Date.now() + "-" + storedName(file.name);
                fetch("/api/files/write", {
                    method: "POST",
                    headers: headers(true),
                    body: JSON.stringify({ scope: "bot", path: path, content: content })
                })
                    .then(function(resp) {
                        if (!resp.ok) throw new Error(String(resp.status));
                        resolve({ path: path, reference: reference || file.name });
                    })
                    .catch(reject);
            };
            reader.onerror = function() { reject(new Error("read")); };
            reader.readAsDataURL(file);
        });
    }

    function requestWithFile(contactId, section, file, reference) {
        feedback(section, t("xrm-kyc-loading", "Loading KYC data…"), false);
        uploadImage(contactId, file, reference)
            .then(function(result) { requestCheck(contactId, result.reference, result.path); })
            .catch(function() {
                feedback(host(), t("xrm-kyc-upload-failed", "The image could not be uploaded."), true);
            });
    }

    function openDocument(path, name) {
        var target = window.open("about:blank", "_blank");
        if (target) target.opener = null;
        fetch("/api/files/download-inline", {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({ scope: "bot", path: path })
        })
            .then(function(resp) {
                if (!resp.ok) throw new Error(String(resp.status));
                return resp.blob();
            })
            .then(function(blob) {
                var url = URL.createObjectURL(blob);
                if (target && !target.closed) {
                    target.location.replace(url);
                } else {
                    var link = document.createElement("a");
                    link.href = url;
                    link.download = name || "document";
                    link.click();
                }
                setTimeout(function() { URL.revokeObjectURL(url); }, 60000);
            })
            .catch(function() {
                if (target && !target.closed) target.close();
                feedback(host(), t("xrm-kyc-open-failed", "The file could not be opened."), true);
            });
    }

    function decide(contactId, caseId, decision, reason) {
        var path = decision === "approve" ? "verify" : "reject";
        fetch("/api/kyc/verifications/" + encodeURIComponent(caseId) + "/" + path, {
            method: "POST",
            headers: headers(true),
            body: JSON.stringify({ confirmed: true, reason: reason || null })
        })
            .then(function(resp) {
                if (!resp.ok) throw new Error(String(resp.status));
                reload(contactId);
            })
            .catch(function() {
                feedback(host(), t("xrm-kyc-decision-failed", "Could not record the decision."), true);
            });
    }

    function askApproval(contactId, caseId) {
        var message = t("xrm-kyc-confirm-approve", "Approve this KYC case? The decision is recorded on the customer timeline.");
        if (window.GBModal && typeof window.GBModal.confirm === "function") {
            window.GBModal.confirm(message, function() { decide(contactId, caseId, "approve", null); });
            return;
        }
        window.gbLogError ? window.gbLogError(new Error("GBModal unavailable"), "xrm:approve") : null;
    }

    function askRejection(contactId, caseId) {
        var message = t("xrm-kyc-reason-prompt", "Reason for rejecting this KYC case:");
        function submit(reason) {
            var value = String(reason == null ? "" : reason).trim();
            if (!value) {
                feedback(host(), t("xrm-kyc-reason-required", "A rejection needs a reason."), true);
                return;
            }
            decide(contactId, caseId, "reject", value);
        }
        if (window.GBModal && typeof window.GBModal.prompt === "function") {
            window.GBModal.prompt(message, "", function(reason) { submit(reason); });
            return;
        }
        feedback(host(), t("xrm-kyc-reason-required", "A rejection needs a reason."), true);
    }

    document.addEventListener("xrm:record-opened", function(event) {
        var detail = event.detail || {};
        if (detail.entity !== "contact" || !detail.id) return;
        load(detail.id);
    });

    document.addEventListener("click", function(event) {
        var button = event.target.closest("[data-kyc-decision], [data-kyc-request], [data-kyc-open]");
        if (!button) return;
        var section = button.closest(".xrm-kyc");
        var panel = document.querySelector("#record-detail-panel .record-detail");
        var contactId = panel ? panel.getAttribute("data-id") : null;
        if (!section || !contactId) return;
        var opened = button.getAttribute("data-kyc-open");
        if (opened) {
            openDocument(opened, button.getAttribute("data-kyc-name"));
            return;
        }
        var decision = button.getAttribute("data-kyc-decision");
        if (decision === "approve") {
            askApproval(contactId, button.getAttribute("data-case"));
        } else if (decision === "reject") {
            askRejection(contactId, button.getAttribute("data-case"));
        } else {
            var input = section.querySelector("[data-kyc-document]");
            var fileInput = section.querySelector("[data-kyc-document-file]");
            var file = fileInput && fileInput.files ? fileInput.files[0] : null;
            var reference = input ? String(input.value || "").trim() : "";
            if (file) {
                requestWithFile(contactId, section, file, reference);
            } else {
                requestCheck(contactId, reference);
            }
        }
    });

    window.XrmCompliance = { load: load, requestCheck: requestCheck, decide: decide };
})();
