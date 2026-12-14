"use strict";

/*
 * #3614 — confirmation card for a template edit that still reaches scheduled
 * messages. The editor fetches the impact list first; this module groups it by
 * delivery state and pinned content version, shows the content each version
 * sends today next to the proposed edit, and resolves only when the person
 * explicitly confirms the re-pin.
 *
 * Preview only: nothing here sends, schedules or enqueues a message.
 */
(function (window) {
    if (window.GBTemplatesImpact) return;

    var modal = null;
    var resolver = null;

    function el(tag, className, text) {
        var node = document.createElement(tag);
        if (className) node.className = className;
        if (text != null) node.textContent = text;
        return node;
    }

    function close(result) {
        if (modal) modal.style.display = "none";
        var resolve = resolver;
        resolver = null;
        if (typeof resolve === "function") resolve(result);
    }

    function build(root, t, esc) {
        modal = el("div", "xrm-modal tpl-impact-modal");
        modal.style.display = "none";
        modal.innerHTML =
            '<div class="xrm-modal-overlay"></div>' +
            '<div class="xrm-modal-content">' +
            '<div class="xrm-modal-header">' +
            '<h2>' + esc(t("templates-impact-title", "Scheduled messages affected")) + "</h2>" +
            '<button type="button" class="xrm-modal-close" aria-label="' + esc(t("action-close", "Close")) + '">' +
            '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">' +
            '<line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg></button>' +
            "</div>" +
            '<div class="tpl-impact-body">' +
            '<p class="tpl-impact-summary" role="status" aria-live="polite" aria-atomic="true"></p>' +
            '<p class="tpl-impact-note"></p>' +
            '<div class="tpl-impact-groups"></div>' +
            "</div>" +
            '<div class="xrm-form-actions">' +
            '<button type="button" class="btn-secondary" data-role="cancel">' + esc(t("templates-impact-cancel", "Keep editing")) + "</button>" +
            '<button type="button" class="btn-primary" data-role="confirm"></button>' +
            "</div></div>";
        root.appendChild(modal);

        modal.querySelector(".xrm-modal-overlay").addEventListener("click", function () { close(false); });
        modal.querySelector(".xrm-modal-close").addEventListener("click", function () { close(false); });
        modal.querySelector('[data-role="cancel"]').addEventListener("click", function () { close(false); });
        modal.querySelector('[data-role="confirm"]').addEventListener("click", function () { close(true); });
        modal.addEventListener("keydown", function (event) {
            if (event.key === "Escape") {
                event.stopPropagation();
                close(false);
            }
        });
    }

    function formatDate(value, t) {
        if (!value) return t("templates-impact-unscheduled", "No send date set");
        var date = new Date(value);
        if (Number.isNaN(date.getTime())) return String(value);
        return date.toLocaleString();
    }

    function tokens(text) {
        var api = window.GBTemplatesPreview;
        if (api && typeof api.tokens === "function") return api.tokens(text);
        var names = [];
        String(text || "").replace(/\{\{\s*([\w.]+)\s*\}\}/g, function (match, name) {
            if (names.indexOf(name) < 0) names.push(name);
            return match;
        });
        return names;
    }

    function render(text, variables, esc) {
        var api = window.GBTemplatesPreview;
        if (api && typeof api.render === "function") return api.render(text, variables);
        return {
            html: esc(text || "").replace(/\n/g, "<br>"),
            missing: [],
        };
    }

    /* The campaign snapshot is the pin. Only a campaign that never stored one
       falls back to the live template content. */
    function contentFor(row, template) {
        var source = template || {};
        var pinned = !!(row && (row.pinned_subject != null || row.pinned_body != null));
        return {
            subject: pinned && row.pinned_subject != null ? row.pinned_subject : (source.subject || ""),
            body: pinned && row.pinned_body != null ? row.pinned_body : (source.body || ""),
            version: row && row.pinned_version ? row.pinned_version : null,
        };
    }

    function stateLabel(state) {
        var text = String(state || "scheduled");
        return text.charAt(0).toUpperCase() + text.slice(1);
    }

    function groupRows(rows) {
        var states = [];
        var byState = {};
        rows.forEach(function (row) {
            var state = String(row.status || "scheduled").toLowerCase();
            if (!byState[state]) {
                byState[state] = { state: state, count: 0, versions: [], byVersion: {} };
                states.push(byState[state]);
            }
            var stateGroup = byState[state];
            var key = row.pinned_version || "__untracked__";
            if (!stateGroup.byVersion[key]) {
                stateGroup.byVersion[key] = { version: row.pinned_version || null, rows: [] };
                stateGroup.versions.push(stateGroup.byVersion[key]);
            }
            stateGroup.byVersion[key].rows.push(row);
            stateGroup.count += 1;
        });
        var order = ["scheduled", "running", "draft"];
        states.sort(function (left, right) {
            var a = order.indexOf(left.state);
            var b = order.indexOf(right.state);
            if (a < 0) a = order.length;
            if (b < 0) b = order.length;
            return a - b || left.state.localeCompare(right.state);
        });
        return states;
    }

    function versionLabel(version, t) {
        return version
            ? t("templates-impact-pinned", "Pinned content {version}", { version: version })
            : t("templates-impact-untracked", "No pinned content");
    }

    function changedVariables(oldText, newText) {
        var before = tokens(oldText);
        var after = tokens(newText);
        var changed = [];
        before.forEach(function (name) {
            if (after.indexOf(name) < 0) changed.push(name);
        });
        after.forEach(function (name) {
            if (before.indexOf(name) < 0 && changed.indexOf(name) < 0) changed.push(name);
        });
        return changed;
    }

    function unmappedVariables(text, variables) {
        if (!Array.isArray(variables)) return [];
        var missing = [];
        tokens(text).forEach(function (name) {
            if (variables.indexOf(name) < 0 && missing.indexOf(name) < 0) missing.push(name);
        });
        return missing;
    }

    function flagsFor(group, oldContent, proposed, variables, template, t) {
        var oldText = [oldContent.subject, oldContent.body].join("\n");
        var newText = [proposed.subject, proposed.body].join("\n");
        var flags = [];
        var changed = changedVariables(oldText, newText);
        if (changed.length) {
            flags.push({
                kind: "changed",
                text: t("templates-impact-changed", "Changed variables: {vars}", { vars: changed.join(", ") }),
            });
        }
        var unmapped = unmappedVariables(newText, variables);
        if (unmapped.length) {
            flags.push({
                kind: "missing",
                text: t("templates-impact-missing", "Unmapped variables: {vars}", { vars: unmapped.join(", ") }),
            });
        }
        var approvedCampaign = group.rows.some(function (row) { return row.approval === "approved"; });
        if ((template && template.approved === true) || approvedCampaign) {
            flags.push({
                kind: "approval",
                text: t("templates-impact-approval", "Approval is not renewed: the proposed content is not covered by the existing approval."),
            });
        }
        return flags;
    }

    function column(title, content, variables, esc, t) {
        var col = el("div", "tpl-impact-version-col");
        col.appendChild(el("h4", "tpl-impact-version-title", title));
        var isEmail = String(content.channel || "email") === "email";
        var missing = [];
        if (isEmail && String(content.subject || "")) {
            var subject = el("p", "tpl-impact-subject");
            var subjectRender = render(content.subject, variables, esc);
            subject.innerHTML = subjectRender.html;
            missing = missing.concat(subjectRender.missing);
            col.appendChild(subject);
        }
        var body = el("div", "tpl-impact-render");
        var bodyRender = render(content.body || "", variables, esc);
        body.innerHTML = bodyRender.html || esc(t("templates-preview-empty", "Nothing to preview yet."));
        missing = missing.concat(bodyRender.missing);
        col.appendChild(body);
        var unresolved = missing.filter(function (name, index, all) {
            return all.indexOf(name) === index;
        });
        if (unresolved.length) {
            col.appendChild(el(
                "p",
                "tpl-impact-unresolved",
                t("templates-unresolved", "Unresolved fields: {fields}", { fields: unresolved.join(", ") })
            ));
        }
        return col;
    }

    function diffBlock(row, oldContent, proposed, variables, esc, t) {
        oldContent.channel = row.channel;
        var wrap = el("div", "tpl-impact-diff");
        wrap.appendChild(column(
            t("templates-impact-old", "Currently sends"),
            oldContent,
            variables,
            esc,
            t
        ));
        wrap.appendChild(column(
            t("templates-impact-proposed", "Proposed"),
            { subject: proposed.subject, body: proposed.body, channel: proposed.channel || row.channel },
            variables,
            esc,
            t
        ));
        return wrap;
    }

    function rowNode(row, t, onBack) {
        var channel = String(row.channel || "email");
        var item = el("li", "tpl-impact-row");
        item.appendChild(el("strong", "tpl-impact-name", row.name || t("templates-unnamed", "Unnamed")));
        var meta = el("span", "tpl-impact-meta");
        meta.appendChild(el("span", "tpl-impact-tag", t("templates-channel-" + channel, channel)));
        meta.appendChild(el("span", "tpl-impact-tag", String(row.status || "scheduled")));
        meta.appendChild(el("span", "tpl-impact-date", formatDate(row.scheduled_at, t)));
        if (row.approval === "approved") {
            meta.appendChild(el("span", "tpl-impact-tag tpl-impact-approved", t("campaigns-approval-approved", "Approved")));
        }
        item.appendChild(meta);
        // #3614 — a return link that keeps the editor draft and points back at
        // this campaign and the pinned template revision it still sends.
        if (typeof onBack === "function") {
            var back = el("button", "btn-secondary tpl-impact-back",
                t("templates-impact-back-to-campaign", "Back to campaign"));
            back.type = "button";
            back.setAttribute("data-role", "back-to-campaign");
            back.setAttribute("data-campaign-id", String(row.campaign_id || row.id || ""));
            if (row.pinned_version) back.setAttribute("data-pinned-version", row.pinned_version);
            back.addEventListener("click", function () {
                close(false);
                onBack(row);
            });
            item.appendChild(back);
        }
        return item;
    }

    function groupNode(group, proposed, variables, template, esc, t, onBack) {
        var section = el("section", "tpl-impact-group");
        var head = el("h3", "tpl-impact-group-title", stateLabel(group.state));
        head.appendChild(el("span", "tpl-impact-count", String(group.count)));
        section.appendChild(head);
        group.versions.forEach(function (versionGroup) {
            var block = el("div", "tpl-impact-version");
            var versionHead = el("div", "tpl-impact-version-head");
            versionHead.appendChild(el("h4", "tpl-impact-version-title", versionLabel(versionGroup.version, t)));
            block.appendChild(versionHead);
            var oldContent = contentFor(versionGroup.rows[0], template);
            block.appendChild(diffBlock(versionGroup.rows[0], oldContent, proposed, variables, esc, t));
            var flags = flagsFor(versionGroup, oldContent, proposed, variables, template, t);
            if (flags.length) {
                var flagList = el("ul", "tpl-impact-flags");
                flags.forEach(function (flag) {
                    flagList.appendChild(el("li", "tpl-impact-flag tpl-impact-flag--" + flag.kind, flag.text));
                });
                block.appendChild(flagList);
            }
            var list = el("ul", "tpl-impact-list");
            versionGroup.rows.forEach(function (row) { list.appendChild(rowNode(row, t, onBack)); });
            block.appendChild(list);
            section.appendChild(block);
        });
        return section;
    }

    function open(options) {
        var opts = options || {};
        var root = opts.root;
        if (!root) return Promise.resolve(false);
        var t = opts.t;
        var esc = opts.esc;
        var template = opts.template || {};
        var proposed = opts.proposed || {
            subject: template.subject || "",
            body: template.body || "",
            channel: template.channel || "email",
        };
        var variables = Array.isArray(opts.variables) ? opts.variables : null;
        var affected = Array.isArray(opts.affected) ? opts.affected : [];
        var onBack = typeof opts.onBackToCampaign === "function" ? opts.onBackToCampaign : null;
        if (!modal) build(root, t, esc);

        var summary = modal.querySelector(".tpl-impact-summary");
        summary.textContent = t(
            "templates-impact-summary",
            "{count} scheduled message(s) still reference this template. They keep their pinned content unless you re-pin them.",
            { count: affected.length }
        );
        modal.querySelector(".tpl-impact-note").textContent = t(
            "templates-impact-preview-note",
            "Preview only — nothing is sent or enqueued."
        );

        var host = modal.querySelector(".tpl-impact-groups");
        host.textContent = "";
        groupRows(affected).forEach(function (group) {
            host.appendChild(groupNode(group, proposed, variables, template, esc, t, onBack));
        });

        modal.querySelector('[data-role="confirm"]').textContent = t(
            "templates-impact-confirm",
            "Save and re-pin {count} message(s)",
            { count: affected.length }
        );
        modal.style.display = "flex";
        modal.querySelector('[data-role="cancel"]').focus();
        return new Promise(function (resolve) { resolver = resolve; });
    }

    window.GBTemplatesImpact = { open: open };
})(window);
