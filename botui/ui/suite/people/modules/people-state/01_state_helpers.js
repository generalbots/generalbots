    (function () {
        if (window.GBAppLifecycle) GBAppLifecycle.begin("people");
        const API_BASE = "/api/xrm/contacts";

        const state = {
            canManagePeople: null,
            currentContact: null,
            contacts: [],
            recentContacts: [],
            filters: {
                name: "",
                email: "",
                company: "",
                title: "",
                tags: "",
                source: "",
                status: "",

            },
            activeLetter: "all",
            importReview: [],
        };

        function snakeToCamel(key) {
            return key.replace(/_([a-z])/g, (_, c) => c.toUpperCase());
        }

        function normalizeContact(c) {
            if (!c || typeof c !== "object") return c;
            const out = {};
            for (const k of Object.keys(c)) {
                out[snakeToCamel(k)] = c[k];
            }
            if (out.jobTitle && !out.title) out.title = out.jobTitle;
            if (out.id != null || out.contactId != null) out.id = String(out.id ?? out.contactId);
            return out;
        }

        function toSnakeBody(c) {
            const map = {
                firstName: "first_name",
                lastName: "last_name",
                jobTitle: "job_title",
                organizationId: "organization_id",
                ownerId: "owner_id",
                firstName: "first_name",
                lastName: "last_name",
                mobile: "mobile",
                phone: "phone",
                email: "email",
                company: "company",
                title: "job_title",
                notes: "notes",
                tags: "tags",
                customFields: "custom_fields",
                addressLine1: "address_line1",
                addressLine2: "address_line2",
                postalCode: "postal_code",
                linkedin: "linkedin",
                twitter: "twitter",
            };
            const out = {};
            for (const k of Object.keys(c)) {
                out[map[k] || k] = c[k];
            }
            return out;
        }

        function authHeaders(extra) {
            if (window.GBSecurity && typeof window.GBSecurity.buildAuthHeaders === "function") {
                try { return window.GBSecurity.buildAuthHeaders(Object.assign({}, extra || {})); }
                catch (error) {   }
            }
            const out = Object.assign({}, extra || {});
            if (!out.Authorization && window.GBShared && window.GBShared.auth && typeof window.GBShared.auth.headers === "function") {
                return window.GBShared.auth.headers(extra);
            }
            if (!out["X-CSRF-Token"] && !out["x-csrf-token"]) {
                try {
                    const match = String(document.cookie || "").match(/(?:^|;\s*)csrf_token=([^;]+)/);
                    if (match && match[1]) out["X-CSRF-Token"] = decodeURIComponent(match[1]);
                } catch (e) {   }
            }
            return out;
        }

        function loadMessage(status, key, fallback) {
            if (status === 401) return ["error-http-401", "Authentication required. Please log in."];
            if (status === 403) return ["error-permission-denied", "You don't have permission to perform this action."];
            return [key, fallback];
        }

        function syncPeopleAccess() {
            const disabled = state.canManagePeople !== true;
            for (const id of ["adv-search-export-csv", "adv-search-export-pack"]) {
                const button = document.getElementById(id);
                if (button) button.disabled = disabled || button.dataset.exporting === "true";
            }
            const groups = document.getElementById("groups-tab");
            groups?.querySelectorAll('[data-org-action]:not([data-org-action="retry"])').forEach(button => {
                button.disabled = disabled;
            });
            const dialog = document.getElementById("org-item-modal");
            if (disabled && dialog?.open) dialog.close();
            const readOnly = peopleTLocal("docs-shared-readonly", "Read-only");
            for (const [id, label] of [
                ["people-export-access", peopleTLocal("action-export", "Export")],
                ["people-org-access", peopleTLocal("people-tab-groups", "Groups")],
            ]) {
                const notice = document.getElementById(id);
                if (!notice) continue;
                notice.hidden = state.canManagePeople !== false;
                notice.textContent = notice.hidden ? "" : label + " — " + readOnly;
            }
        }

        function updatePeopleAccess(response) {
            if (window.__peopleScope?.state !== state) return;
            const allowed = response.ok && response.headers.get("x-people-manage") === "true";
            if (allowed === state.canManagePeople) return;
            state.canManagePeople = allowed;
            syncPeopleAccess();
        }

        async function apiFetch(path, options = {}, withStatus = false) {
            const url = path.startsWith("http") || path.startsWith("/api/") ? path : `${API_BASE}${path}`;
            const peopleRoute = /^\/api\/people(?:[/?]|$)/.test(url);
            if (peopleRoute && options.method && options.method !== "GET" && !state.canManagePeople) {
                const [key, fallback] = loadMessage(403);
                throw Object.assign(new Error(peopleTLocal(key, fallback)), { status: 403 });
            }
            const headerSet = () => authHeaders(Object.assign(
                { "Content-Type": "application/json" },
                options.headers || {},
            ));
            const opts = {
                ...options,
                headers: headerSet(),
            };
            let resp = await fetch(url, opts);
            if (resp.status === 401) {
                await new Promise((resolve) => setTimeout(resolve, 400));
                resp = await fetch(url, { ...opts, headers: headerSet() });
            }
            if (peopleRoute && (resp.ok || resp.status === 401 || resp.status === 403)) {
                updatePeopleAccess(resp);
            }
            if (!resp.ok) {
                if (resp.status === 401 || resp.status === 403) {
                    const [key, fallback] = loadMessage(resp.status);
                    const message = typeof window.gbT === "function" ? window.gbT(key, fallback) : fallback;
                    throw Object.assign(new Error(message), { status: resp.status });
                }
                const text = await resp.text();
                throw Object.assign(new Error(`HTTP ${resp.status}: ${text || resp.statusText}`), { status: resp.status });
            }
            const ct = resp.headers.get("content-type") || "";
            const data = ct.includes("application/json") ? await resp.json() : null;
            return withStatus ? { data, status: resp.status } : data;
        }

        function createDirectoryContact(payload) {
            return apiFetch(API_BASE + "?dedupe=person", {
                method: "POST",
                body: JSON.stringify(payload),
            }, true);
        }

        async function openDeepLinkedContact(contactId) {
            const panel = document.getElementById("contact-panel");
            const detail = document.getElementById("contact-detail");
            if (panel && detail) {
                detail.textContent = "Loading contact...";
                panel.classList.add("open");
            }
            try {
                const data = await apiFetch(`/${contactId}`);
                const contact = normalizeContact(Array.isArray(data) ? data[0] : data);
                state.contacts = state.contacts || [];
                if (!state.contacts.some((c) => c.id === contact.id)) {
                    state.contacts.push(contact);
                }
                state.currentContact = contact;
                if (typeof window.showContact === "function") {
                    window.showContact(contact.id);
                }
            } catch (error) {
                console.error("Deep-link contact load failed:", error);
                if (detail) detail.textContent = "Contact not found.";
            }
        }

        function contactsQuery() {
            const params = new URLSearchParams();
            const f = state.filters || {};
            const add = (key, value) => {
                const text = String(value === null || value === undefined ? "" : value).trim();
                if (text) params.set(key, text);
            };
            add("search", f.name);
            add("email", f.email);
            add("company", f.company);
            add("title", f.title);
            add("tags", f.tags);
            add("source", f.source);
            add("status", f.status);
            return params;
        }

        function includesText(value, query) {
            return String(value || "").toLowerCase().includes(String(query || "").trim().toLowerCase());
        }

        function applyFilters(list) {
            const f = state.filters;
            return list.filter((c) => {
                // #4082 — the type-ahead filters the loaded directory locally,
                // so two people who share a mailbox can be found by surname
                // without another request.
                if (f.name) {
                    const haystack = [c.firstName, c.lastName, c.email, c.company, c.title, c.jobTitle]
                        .map((value) => String(value || ""))
                        .join(" ");
                    if (!includesText(haystack, f.name)) return false;
                }
                if (f.email && !includesText(c.email, f.email)) return false;
                if (f.company && !includesText(c.company, f.company)) return false;
                if (f.title && !includesText(c.title, f.title)) return false;
                if (f.source && c.source !== f.source) return false;
                if (f.tags) {
                    const wanted = f.tags.split(",").map((t) => t.trim().toLowerCase()).filter(Boolean);
                    const have = (c.tags || []).map((t) => (t || "").toLowerCase());
                    if (!wanted.every((t) => have.includes(t))) return false;
                }
                return true;
            });
        }

        function contactLetter(contact) {
            const name = String(contact.lastName || "").trim() || String(contact.firstName || "").trim();
            return name ? name.charAt(0).toUpperCase() : "#";
        }

        function applyLetter(list) {
            if (!state.activeLetter || state.activeLetter === "all") return list;
            return (list || []).filter((contact) => contactLetter(contact) === state.activeLetter);
        }

        function escapeHtml(s) {
            return String(s)
                .replace(/&/g, "&amp;")
                .replace(/</g, "&lt;")
                .replace(/>/g, "&gt;")
                .replace(/"/g, "&quot;")
                .replace(/'/g, "&#39;");
        }

        function escapeAttr(s) {
            return escapeHtml(s);
        }

        function groupByLetter(contactsList) {
            const grouped = {};
            for (const contact of contactsList) {
                const letter = contactLetter(contact);
                if (!grouped[letter]) grouped[letter] = [];
                grouped[letter].push(contact);
            }
            const sorted = Object.keys(grouped).sort();
            const out = {};
            for (const k of sorted) out[k] = grouped[k];
            return out;
        }

        function getInitials(firstName, lastName) {
            const f = (firstName || "").trim().charAt(0).toUpperCase();
            const l = (lastName || "").trim().charAt(0).toUpperCase();
            return f + l || "?";
        }

        function getAvatarColor(name) {
            const colors = ["#FF6B6B", "#4ECDC4", "#45B7D1", "#FFA07A", "#98D8C8", "#F7DC6F", "#BB8FCE", "#85C1E2"];
            let hash = 0;
            for (let i = 0; i < name.length; i++) hash = name.charCodeAt(i) + ((hash << 5) - hash);
            return colors[Math.abs(hash) % colors.length];
        }

        function contactKind(contact) {
            if (!contact) return "directory";
            const raw = String(contact.kind || contact.recordType || contact.record_type || "").toLowerCase();
            if (raw.includes("employee") || contact.employeeId || contact.employee_id) return "employee";
            if (raw.includes("candidate") || contact.candidateId || contact.candidate_id) return "candidate";
            return "directory";
        }

        function contactKindLabel(contact) {
            const kind = contactKind(contact);
            if (kind === "employee") return peopleTLocal("people-kind-employee", "Employee");
            if (kind === "candidate") return peopleTLocal("people-kind-candidate", "Candidate");
            return peopleTLocal("people-kind-directory", "Directory contact");
        }

        function peopleTLocal(key, fallback) {
            return window.gbT ? window.gbT(key, fallback) : fallback;
        }

        window.__peopleScope = {
            syncPeopleAccess, updatePeopleAccess,
            loadMessage, state: state, API_BASE: API_BASE, apiFetch: apiFetch, authHeaders: authHeaders,
            toSnakeBody: toSnakeBody, normalizeContact: normalizeContact,
            createDirectoryContact: createDirectoryContact,
            applyFilters: applyFilters, applyLetter: applyLetter,
            contactsQuery: contactsQuery,
            escapeHtml: escapeHtml, escapeAttr: escapeAttr,
            groupByLetter: groupByLetter, getInitials: getInitials,
            getAvatarColor: getAvatarColor, contactKind: contactKind,
            contactKindLabel: contactKindLabel,
            openDeepLinkedContact: openDeepLinkedContact,
        };
    })();
