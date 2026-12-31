"use strict";

/*
 * Deterministic, disposable Drive objects for #4740 offline tests.
 *
 * This is deliberately a pure in-memory builder. It has no Drive/API/storage
 * dependency and cannot create objects in a user account. Callers may pass
 * the returned records to local test doubles only.
 */

const FIXTURE_PREFIX = "__gb_test_drive_4740__/";
function samplePdf() {
  const text = "BT /F1 16 Tf 40 200 Td (Sample Drive checklist) Tj ET\n";
  const objects = [
    "<< /Type /Catalog /Pages 2 0 R >>",
    "<< /Type /Pages /Count 1 /Kids [3 0 R] >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 400 300] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>",
    "<< /Length " + text.length + " >>\nstream\n" + text + "endstream",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"
  ];
  let pdf = "%PDF-1.4\n";
  let xref = "xref\n0 6\n0000000000 65535 f \n";
  objects.forEach((object, i) => {
    xref += String(pdf.length).padStart(10, "0") + " 00000 n \n";
    pdf += (i + 1) + " 0 obj\n" + object + "\nendobj\n";
  });
  return new TextEncoder().encode(pdf + xref +
    "trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n" + pdf.length + "\n%%EOF\n");
}

const PDF_BYTES = samplePdf();
const CSV_BYTES = new TextEncoder().encode(
  "item,quantity,status\nSample cable,3,ready\nSample adapter,1,review\n"
);
const PNG_BYTES = Uint8Array.from(Buffer.from(
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
  "base64"
));

function object(id, relativePath, mimeType, content, state) {
  return Object.freeze({
    id: "GB-DRIVE-UAT-4740-" + id,
    path: FIXTURE_PREFIX + relativePath,
    mimeType,
    bytes: Uint8Array.from(content),
    state: Object.freeze(Object.assign({}, state || {}))
  });
}

function createDriveFixtures() {
  const files = [
    object("FOLDER-ROOT", ".keep", "application/x-directory", new Uint8Array(0), { kind: "folder" }),
    object("FOLDER-ORGANIZED", "organized/.keep", "application/x-directory", new Uint8Array(0), { kind: "folder" }),
    object("FOLDER-SHARED", "shared/.keep", "application/x-directory", new Uint8Array(0), { kind: "folder" }),
    object("PDF", "Sample Brief.pdf", "application/pdf", PDF_BYTES, { folder: "root", starred: true }),
    object("CSV", "organized/Sample Inventory.csv", "text/csv", CSV_BYTES, { folder: "organized" }),
    object("PNG", "organized/Sample Pixel.png", "image/png", PNG_BYTES, { folder: "organized" }),
    object("SHARED", "shared/Shared Readme.csv", "text/csv", CSV_BYTES, {
      folder: "shared",
      sharedLinkId: "GB-DRIVE-UAT-4740-LINK-1"
    }),
    object("TRASHED", ".trash/Sample Retired.csv", "text/csv", CSV_BYTES, {
      trashed: true,
      originalPath: FIXTURE_PREFIX + "Sample Retired.csv"
    })
  ];
  return Object.freeze({
    scope: "synthetic-only",
    prefix: FIXTURE_PREFIX,
    files: Object.freeze(files),
    sharedLink: Object.freeze({
      id: "GB-DRIVE-UAT-4740-LINK-1",
      path: FIXTURE_PREFIX + "shared/Shared Readme.csv",
      permission: "read",
      synthetic: true
    })
  });
}

module.exports = { FIXTURE_PREFIX, createDriveFixtures };
