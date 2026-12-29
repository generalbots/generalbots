(function (window) {
    "use strict";

    function t(key, fallback) {
        return window.gbT ? window.gbT(key, fallback) : fallback;
    }

    function element(tag, style, text) {
        const node = document.createElement(tag);
        if (style) node.className = style;
        if (text) node.textContent = text;
        if (tag === "button") node.type = "button";
        return node;
    }

    function statusFor(card) {
        const status = element("div");
        status.setAttribute("role", "status");
        status.setAttribute("aria-live", "polite");
        card.append(status);
        return status;
    }

    async function request(url, method, data) {
        const options = { method, credentials: "same-origin" };
        if (data) {
            options.headers = { "Content-Type": "application/json" };
            options.body = JSON.stringify(data);
        }
        const response = await fetch(url, options);
        if (!response.ok) throw new Error(String(response.status));
        return response.json();
    }

    async function run(button, status, action) {
        if (button.disabled) return;
        button.disabled = true;
        status.textContent = "";
        try {
            await action();
        } catch (error) {
            status.textContent = t("gb-state-error-title", "Could not load this content");
        } finally {
            button.disabled = false;
        }
    }

    function membership(card, community, refresh, existing) {
        if (community.is_owner || (!community.is_member && community.join_policy !== "open")) return;
        const action = community.is_member ? "leave" : "join";
        const button = existing || element("button", "btn-" + action);
        button.textContent = community.is_member
            ? t("action-disconnect", "Leave")
            : t("notification-action-join", "Join");
        button.dataset.membership = action;
        if (!existing) card.append(button);
        const status = statusFor(card);
        button.addEventListener("click", () => run(button, status, async () => {
            await request("/api/social/communities/" + encodeURIComponent(community.id) + "/" + action, "POST");
            button.hidden = true;
            refresh();
        }));
    }

    function postCard(post) {
        if (!post.id) throw new Error("missing_post_id");
        const url = "/api/social/posts/" + encodeURIComponent(post.id);
        const card = element("article", "social-post post-card");
        card.dataset.postId = post.id;
        const author = post.author || {};
        const header = element("div", "post-header");
        header.append(element("strong", "", author.name || author.display_name || post.author_name));
        const actions = element("div", "post-actions");
        const like = element("button", "btn-like");
        const toggle = element("button", "btn-comment");
        actions.append(like, toggle);
        card.append(header, element("div", "post-body post-content", post.content), actions);
        const status = statusFor(card);
        let liked = post.user_reaction === "like";
        let likes = Number(post.reaction_counts?.like || 0);
        let count = Number(post.comment_count || 0);

        function labels() {
            like.setAttribute("aria-pressed", String(liked));
            like.textContent = (liked ? "♥ " : "♡ ") + t("social-analytics-likes", "Likes") + " " + likes;
            toggle.textContent = t("app-comments", "Comments") + " " + count;
        }
        labels();
        like.addEventListener("click", () => run(like, status, async () => {
            if (liked) await request(url + "/react/like", "DELETE");
            else await request(url + "/react", "POST", { reaction_type: "like" });
            likes = Math.max(0, likes + (liked ? -1 : 1));
            liked = !liked;
            labels();
        }));

        const panel = element("section", "comments-section");
        const list = element("div");
        const more = element("button", "", t("action-load-more", "Load more"));
        const form = element("form", "post-actions");
        const input = element("textarea");
        input.maxLength = 4000;
        input.required = true;
        input.setAttribute("aria-label", t("app-comments", "Comments"));
        const send = element("button", "", t("action-send", "Send"));
        send.type = "submit";
        form.append(input, send);
        panel.append(list, more, form);
        panel.hidden = more.hidden = true;
        toggle.setAttribute("aria-expanded", "false");
        card.append(panel);
        const seen = new Set();
        let offset = 0;
        let loaded = false;
        function append(comment) {
            if (seen.has(comment.id)) return;
            seen.add(comment.id);
            if (comment.author_name) list.append(element("strong", "author-name", comment.author_name));
            list.append(element("p", "post-content", comment.content));
        }
        async function load() {
            const rows = await request(url + "/comments?limit=50&offset=" + offset, "GET");
            rows.forEach(append);
            offset += rows.length;
            more.hidden = rows.length < 50;
            loaded = true;
        }
        more.addEventListener("click", () => run(more, status, load));
        toggle.addEventListener("click", () => run(toggle, status, async () => {
            if (panel.hidden && !loaded) await load();
            panel.hidden = !panel.hidden;
            toggle.setAttribute("aria-expanded", String(!panel.hidden));
            if (!panel.hidden) input.focus();
        }));
        form.addEventListener("submit", event => {
            event.preventDefault();
            const draft = input.value;
            if (!draft.trim()) return;
            return run(send, status, async () => {
                const comment = await request(url + "/comments", "POST", { content: draft.trim() });
                append(comment);
                count += 1;
                labels();
                if (input.value === draft) input.value = "";
            });
        });
        return card;
    }

    window.GBSocialInteractions = { membership, postCard };
})(window);
