"use strict";

const assert = require("node:assert/strict");
const test = require("node:test");
const vm = require("node:vm");
const source = require("node:fs").readFileSync(__dirname + "/../social/social-interactions.js", "utf8");

function element(tag) {
    return {
        tag, children: [], dataset: {}, value: "",
        append(...children) { this.children.push(...children); },
        setAttribute(key, value) { this[key] = value; },
        addEventListener(event, handler) { this[event] = handler; },
        focus() { this.focused = true; }
    };
}

function fixture(...responses) {
    const calls = [];
    const window = {};
    vm.runInNewContext(source, {
        window, document: { createElement: element },
        fetch: async (url, options) => {
            calls.push([url, options.method, options.body && JSON.parse(options.body)]);
            const data = responses.shift();
            return { ok: !!data, status: data ? 200 : 403, json: async () => data };
        }
    });
    return { ...window.GBSocialInteractions, calls };
}

test("feed reflects saved likes, suppresses duplicate clicks and keeps state on denial", async () => {
    const { postCard, calls } = fixture(null, {}, {});
    const card = postCard({ id: "p", content: "<img>", author: { name: "<b>" },
        user_reaction: "like", reaction_counts: { like: 2 } });
    const [header, body, actions, status] = card.children;
    assert.equal(header.children[0].textContent, "<b>");
    assert.equal(body.textContent, "<img>");
    const [like] = actions.children;
    assert.equal(like["aria-pressed"], "true");
    await like.click();
    assert.ok(status.textContent);
    assert.match(like.textContent, /2$/);
    await Promise.all([like.click(), like.click()]);
    assert.equal(like["aria-pressed"], "false");
    assert.match(like.textContent, /1$/);
    await like.click();
    assert.equal(calls.length, 3);
    assert.deepEqual(calls[1], ["/api/social/posts/p/react/like", "DELETE", undefined]);
    assert.deepEqual(calls[2], ["/api/social/posts/p/react", "POST", { reaction_type: "like" }]);
});

test("comment thread retries, retains unsent changes and displays stored text", async () => {
    const { postCard, calls } = fixture(null, [{ id: "1", content: "<script>" }], null,
        { id: "2", content: "hello" });
    const [, , actions, status, panel] = postCard({ id: "p", comment_count: 1 }).children;
    const toggle = actions.children[1];
    await toggle.click();
    assert.ok(status.textContent && panel.hidden);
    await toggle.click();
    assert.equal(panel.hidden, false);
    const [list, , form] = panel.children;
    assert.equal(list.children[0].textContent, "<script>");
    const input = form.children[0];
    const submit = () => form.submit({ preventDefault() {} });
    input.value = "   ";
    await submit();
    assert.equal(calls.length, 2);
    input.value = " hello ";
    await submit();
    assert.equal(input.value, " hello ");
    const pending = submit();
    input.value = "next";
    await pending;
    assert.equal(input.value, "next");
    assert.deepEqual(calls[3], ["/api/social/posts/p/comments", "POST", { content: "hello" }]);
    assert.equal(list.children[1].textContent, "hello");
    assert.match(toggle.textContent, /2$/);
});

test("membership refreshes only after success and protects owners and closed groups", async () => {
    const { membership, calls } = fixture(null, {}, {});
    let updates = 0;
    function render(flags) {
        const card = element("div");
        membership(card, { id: "a/b", ...flags }, () => updates++);
        return card.children[0];
    }
    assert.equal(render({ is_owner: true, is_member: true }), undefined);
    assert.equal(render({ join_policy: "invite" }), undefined);
    const join = render({ join_policy: "open" });
    await join.click();
    assert.equal(updates, 0);
    await join.click();
    await render({ is_member: true }).click();
    assert.equal(updates, 2);
    assert.equal(calls[1][0], "/api/social/communities/a%2Fb/join");
    assert.equal(calls[2][0], "/api/social/communities/a%2Fb/leave");
});
