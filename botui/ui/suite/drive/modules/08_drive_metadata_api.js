"use strict";

/* #4661 — server metadata contract client (/api/files/metadata). */

async function fetchDriveFileMetadata(path, bucket) {
    const response = await fetch(API_BASE + "/metadata", {
        method: "POST",
        headers: driveAuthHeaders({ "Content-Type": "application/json" }),
        body: JSON.stringify({ bucket: bucket || getEffectiveBucket(), path: path, scope: currentScope }),
    });
    if (!response.ok) throw new Error("HTTP " + response.status);
    return response.json();
}
