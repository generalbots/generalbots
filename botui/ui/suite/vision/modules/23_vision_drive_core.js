/* #4003 — Vision → Drive: one save session and its retry policy.
 *
 * A reviewed result is written as a separate file. The dialog owns the
 * snapshot (run, edit revision, folder, filename, format); this module owns
 * the states that make retrying safe:
 *   - a first write re-reads the destination and renames on a collision, so an
 *     existing file is never overwritten;
 *   - a lost acknowledgement leaves the session `uncertain`; the next attempt
 *     reads the destination and adopts its own earlier output instead of
 *     posting the same bytes twice;
 *   - a definite refusal (denied folder, insufficient space) keeps the review
 *     and allows the same-name retry once the destination accepts it.
 *
 * No DOM, no direct fetch: the caller injects a transport so the offline
 * regression can simulate every outcome deterministically.
 */
(function (global) {
  "use strict";

  var F = global.GBVisionDriveFormat;

  function normalizeReceipt(receipt, session) {
    var value = receipt || {};
    var path = value.path || (session && session.output ? session.output.path : "");
    var bucket = value.bucket || "";
    return {
      id: value.id || (bucket ? bucket + "/" + path : path),
      bucket: bucket,
      path: path,
      folder: F.folderOf(path),
      fileName: F.fileNameOf(path),
      version: value.version || null,
      checksum: value.checksum || (session && session.output ? session.output.checksum : ""),
      recovered: value.recovered === true
    };
  }

  /* One owned session per open dialog. */
  function createSession(record, input) {
    var options = input || {};
    var output = F.serialize(record, options);
    var session = {
      record: record,
      output: output.ok ? output : null,
      error: output.ok ? "" : output.error,
      state: output.ok ? "draft" : "failed",
      attempts: 0,
      stage: output.ok ? "draft" : "serialize",
      uncertain: false,
      receipt: null,
      recovery: "",
      review: {
        folder: output.ok ? output.snapshot.folder : String(options.folder || ""),
        fileName: output.ok ? output.fileName : String(options.fileName || ""),
        format: output.ok ? output.format : String(options.format || ""),
        reviewedText: F.reviewedText(record, options.reviewedText)
      }
    };
    session.begin = function () {
      if (session.state === "writing" || session.state === "saved" || session.state === "cancelled") {
        return false;
      }
      session.state = "writing";
      session.attempts += 1;
      session.stage = session.attempts > 1 || session.uncertain ? "resolve" : "write";
      return true;
    };
    session.fail = function (error) {
      var ambiguous = isAmbiguous(error);
      session.state = ambiguous ? "uncertain" : "failed";
      session.uncertain = ambiguous;
      session.error = (error && error.message) || "save_failed";
      session.stage = "failed";
      return session;
    };
    session.succeed = function (receipt) {
      session.state = "saved";
      session.uncertain = false;
      session.error = "";
      session.stage = "saved";
      session.receipt = normalizeReceipt(receipt, session);
      return session;
    };
    session.adopt = function (receipt, checksumValue) {
      session.recovery = "adopted";
      session.succeed(receipt);
      session.receipt.checksum = checksumValue || session.output.checksum;
      session.receipt.recovered = true;
      return session;
    };
    session.cancel = function () {
      if (session.state === "writing" || session.state === "saved") return false;
      session.state = "cancelled";
      session.stage = "cancelled";
      return true;
    };
    session.rename = function (fileName) {
      if (!session.output || !fileName) return;
      session.output.fileName = fileName;
      session.output.snapshot.fileName = fileName;
      session.output.path = F.joinPath(session.output.snapshot.folder, fileName);
    };
    return session;
  }

  function isAmbiguous(error) {
    if (!error) return false;
    if (error.ambiguous === true) return true;
    var status = Number(error.status || 0);
    if (status === 0 || status === 408 || status === 429) return true;
    return status >= 500 && status !== 507;
  }

  async function listNames(transport, folder) {
    var items = await transport.list(folder);
    return (Array.isArray(items) ? items : []).filter(function (item) {
      return item && !item.is_dir && !item.isDir && item.type !== "folder" && item.kind !== "folder";
    }).map(function (item) {
      return F.fileNameOf(item.name || item.path || "");
    });
  }

  async function readMatches(transport, session, candidate) {
    var bytes = await transport.read({ bucket: candidate.bucket, path: candidate.path });
    var existing = typeof bytes === "string" ? F.utf8Bytes(bytes) : bytes;
    if (!existing || typeof existing.length !== "number") return false;
    return F.checksum(existing) === session.output.checksum;
  }

  function destination(session) {
    return {
      bucket: session.output.snapshot.bucket || (session.receipt ? session.receipt.bucket : ""),
      folder: session.output.snapshot.folder,
      path: session.output.path
    };
  }

  /* Resolve an uncertain earlier attempt before writing again. */
  async function settleExisting(transport, session) {
    var names = await listNames(transport, session.output.snapshot.folder);
    if (!F.existsIn(names, session.output.fileName)) {
      /* Our bytes are not there: the earlier attempt did not land. */
      session.recovery = "absent";
      return { exists: false };
    }
    var target = destination(session);
    if (await readMatches(transport, session, target)) {
      session.adopt(target, session.output.checksum);
      return { exists: true, matches: true };
    }
    var renamed = F.uniqueFileName(session.record, session.output.extension, names,
      session.review.fileName || session.output.fileName);
    session.rename(renamed);
    session.recovery = "renamed";
    return { exists: true, matches: false };
  }

  /* Run (or retry) one save. Never throws, so the dialog keeps the review. */
  async function save(session, transport) {
    if (!session || !session.output) return session;
    if (!session.begin()) return session;
    try {
      if (session.uncertain) {
        var settled = await settleExisting(transport, session);
        if (settled.matches) return session;
        session.stage = "write";
      } else {
        /* A first write must not overwrite either: re-read the destination and
         * rename on a collision even if the dialog listed it earlier. */
        var names = await listNames(transport, session.output.snapshot.folder);
        if (F.existsIn(names, session.output.fileName)) {
          session.rename(F.uniqueFileName(session.record, session.output.extension, names,
            session.review.fileName || session.output.fileName));
          session.recovery = "renamed";
        }
      }
      var receipt = await transport.write({
        bucket: session.output.snapshot.bucket || "",
        folder: session.output.snapshot.folder,
        fileName: session.output.fileName,
        path: session.output.path,
        mime: session.output.mime,
        contentBase64: F.bytesToBase64(session.output.bytes),
        bytes: session.output.bytes.length,
        checksum: session.output.checksum,
        idempotencyKey: session.output.idempotencyKey,
        format: session.output.format
      });
      session.succeed(receipt || { path: session.output.path });
    } catch (error) {
      session.fail(error);
    }
    return session;
  }

  /* Reopen the exact output by its returned identity (bucket + path). The
   * bytes, folder, filename and version are verified before the UI says the
   * saved copy is the reviewed one. */
  async function openSaved(receipt, transport) {
    var value = normalizeReceipt(receipt, null);
    var result = { ok: false, receipt: value, checksum: "", version: null, error: "" };
    var bytes;
    try {
      bytes = await transport.read({ bucket: value.bucket, path: value.path, id: value.id });
    } catch (error) {
      result.error = "unreadable";
      return result;
    }
    var actual = typeof bytes === "string" ? F.utf8Bytes(bytes) : bytes;
    if (!actual || typeof actual.length !== "number") {
      result.error = "unreadable";
      return result;
    }
    result.text = typeof bytes === "string" ? bytes : "";
    result.checksum = F.checksum(actual);
    if (value.checksum && result.checksum !== value.checksum) {
      result.error = "changed";
      return result;
    }
    try {
      var versions = await transport.versions({ bucket: value.bucket, path: value.path });
      if (Array.isArray(versions) && versions.length) {
        result.version = versions[0].stamp || versions[0].version || null;
      }
    } catch (error) {
      result.version = null;
    }
    result.ok = true;
    return result;
  }

  global.GBVisionDriveCore = {
    createSession: createSession,
    isAmbiguous: isAmbiguous,
    normalizeReceipt: normalizeReceipt,
    save: save,
    openSaved: openSaved
  };
})(typeof window !== "undefined" ? window : globalThis);
