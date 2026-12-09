"use strict";

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const vm = require("node:vm");

const modules = path.join(__dirname, "../ui/suite/integrations/modules");

function loadFiles() {
    const context = vm.createContext({ window: { clearTimeout } });
    for (const name of ["10_files_state.js", "10c_files_list.js"]) {
        vm.runInContext(fs.readFileSync(path.join(modules, name), "utf8"), context);
    }
    return context.window.GBIntegrationsCatalog;
}

test("Google Drive search opts in and retains the selected drive and page token", () => {
    const files = loadFiles();
    const node = { provider: "gdrive", folderId: "nested", driveId: "drive-9" };
    const state = { files: { query: "Q&A report", nextPageToken: "next/page" } };
    const params = () => new URL(files.filesBrowseUrl(state, node), "https://example.test").searchParams;

    assert.equal(params().get("drive_wide"), "true");
    assert.equal(params().get("drive_id"), "drive-9");
    assert.equal(params().get("q"), "Q&A report");
    assert.equal(params().get("page_token"), "next/page");

    node.driveId = "";
    assert.equal(params().get("drive_wide"), "true");
    assert.equal(params().has("drive_id"), false);

    state.files.query = "";
    assert.equal(params().has("drive_wide"), false);
    assert.equal(params().get("folder_id"), "nested");

    node.provider = "onedrive";
    state.files.query = "report";
    assert.equal(params().has("drive_wide"), false);
    assert.equal(params().get("folder_id"), "nested");
});

test("opening a Google Drive folder result returns to scoped browsing", () => {
    const files = loadFiles();
    const state = {
        node: { provider: "gdrive", driveId: "drive-9" },
        query: "report",
        crumbs: [{ folderId: "unrelated" }],
    };
    const search = { value: "report" };
    const root = { querySelector: () => search };
    files.filesState = () => state;
    let opened = false;
    files.filesBrowse = (target, node, options) => {
        opened = true;
        assert.equal(target, root);
        assert.equal(state.query, "");
        assert.equal(search.value, "");
        assert.equal(node.folderId, "result-folder");
        assert.equal(node.driveId, "drive-9");
        assert.equal(options.crumbs.length, 1);
    };

    files.filesOpenEntry(root, { id: "result-folder", name: "Report", isFolder: true });
    assert.equal(opened, true);
});

test("an empty Google Drive search page with a continuation can be paged", async () => {
    const files = loadFiles();
    const state = { files: { query: "report", request: 0 } };
    const node = { provider: "gdrive", folderId: "nested", driveId: "drive-9" };
    const requests = [];
    files.getState = () => state;
    files.filesState = () => state.files;
    files.filesRenderBreadcrumb = () => {};
    files.filesRenderFiles = () => {};
    files.filesAudit = () => {};
    files.text = (value, fallback) => value || fallback;
    files.filesFetch = async (url) => {
        requests.push(new URL(url, "https://example.test").searchParams);
        return { items: [], next_page_token: requests.length === 1 ? "next/page" : "" };
    };

    await files.filesBrowse({}, node);
    assert.equal(state.files.status, "ready");
    assert.equal(state.files.hasMore, true);

    await files.filesBrowse({}, node, { append: true });
    assert.equal(requests[1].get("page_token"), "next/page");
    assert.equal(requests[1].get("drive_id"), "drive-9");
    assert.equal(requests[1].get("drive_wide"), "true");
    assert.equal(state.files.status, "empty");
});
