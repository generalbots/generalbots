"use strict";
(function () {
  var A = window.GBTranslation;
  if (!A) return;

  function el(id) {
    return document.getElementById(id);
  }

  function option(value, label, selected) {
    return (
      '<option value="' + A.esc(value) + '"' + (selected ? " selected" : "") + ">" +
      A.esc(label) +
      "</option>"
    );
  }

  function fillSelect(select, entries, placeholder) {
    if (!select) return;
    var previous = select.value;
    var html = placeholder ? option("", placeholder, !previous) : "";
    entries.forEach(function (entry) {
      html += option(entry.id, entry.label, entry.id === previous);
    });
    select.innerHTML = html;
    var known = entries.some(function (entry) {
      return entry.id === previous;
    });
    if (!known && !placeholder && entries.length) select.value = entries[0].id;
  }

  function renderBudget(report) {
    var chip = el("trBudget");
    if (!chip) return;
    if (!report) {
      chip.textContent = "";
      return;
    }
    if (!report.cap_micro) {
      chip.textContent = A.t("translation-budget-unlimited");
      return;
    }
    chip.textContent = report.cap_reached
      ? A.t("translation-budget-reached")
      : A.t("translation-budget-left", { amount: A.money(report.remaining_micro) });
  }

  function renderLanguages(languages) {
    A.state.languages = languages || [];
    var sources = [{ id: "", label: A.t("translation-source-lang-auto") }].concat(
      A.state.languages
    );
    fillSelect(el("trSourceLang"), sources, null);
    fillSelect(el("trTargetLang"), A.state.languages, null);
  }

  function renderStrategies(strategies) {
    A.state.strategies = strategies || [];
    var entries = A.state.strategies.map(function (item) {
      return { id: item.id, label: item.name };
    });
    fillSelect(el("trStrategy"), entries, null);
    renderStrategyHint();
  }

  function renderStrategyHint() {
    var hint = el("trStrategyHint");
    var select = el("trStrategy");
    if (!hint || !select) return;
    var chosen = A.state.strategies.filter(function (item) {
      return item.id === select.value;
    })[0];
    if (!chosen) {
      hint.textContent = "";
      return;
    }
    hint.textContent = chosen.summary + " · " + chosen.cost + " · " + chosen.speed;
  }

  function renderGlossaries(glossaries) {
    A.state.glossaries = glossaries || [];
    var host = el("trGlossaryList");
    if (!host) return;
    if (!A.state.glossaries.length) {
      host.innerHTML = '<p class="gb-tr-hint">' + A.esc(A.t("translation-glossary-none")) + "</p>";
      return;
    }
    host.innerHTML = A.state.glossaries
      .map(function (glossary) {
        return (
          '<label class="gb-tr-check">' +
          '<input type="checkbox" data-glossary-id="' + A.esc(glossary.id) + '" />' +
          "<span>" + A.esc(glossary.name) + "</span>" +
          '<span class="gb-tr-draft-meta">' +
          A.esc(String((glossary.terms || []).length)) +
          "</span></label>"
        );
      })
      .join("");
  }

  function renderDrafts(drafts) {
    A.state.drafts = drafts || [];
    var host = el("trDrafts");
    if (!host) return;
    if (!A.state.drafts.length) {
      host.innerHTML = '<p class="gb-tr-hint">' + A.esc(A.t("translation-drafts-empty")) + "</p>";
      return;
    }
    var active = A.state.draft ? A.state.draft.id : "";
    host.innerHTML = A.state.drafts
      .map(function (draft) {
        var current = draft.id === active ? " is-active" : "";
        return (
          '<button type="button" class="gb-tr-draft' + current +
          '" data-draft-id="' + A.esc(draft.id) + '">' +
          '<span class="gb-tr-draft-name">' + A.esc(draft.title) + "</span>" +
          '<span class="gb-tr-draft-meta">' + A.esc(draft.source_language) +
          " → " + A.esc(draft.target_language) +
          " · v" + A.esc(String(draft.version)) + "</span></button>"
        );
      })
      .join("");
  }

  function badge(status, table) {
    var kind = status === "translated" || status === "done" || status === "approved"
      ? " is-done"
      : status === "edited"
        ? " is-edited"
        : status === "pending" || status === "queued"
          ? " is-pending"
          : "";
    return '<span class="gb-tr-badge' + kind + '">' + A.esc(A.statusLabel(status, table)) + "</span>";
  }

  function renderDraftMeta(draft) {
    var host = el("trDraftMeta");
    if (!host) return;
    if (!draft) {
      host.innerHTML = "";
      return;
    }
    var parts = [
      '<span class="gb-tr-draft-name">' + A.esc(draft.title) + "</span>",
      badge(draft.status, A.DRAFT_STATUS),
      "<span>" + A.esc(A.t("translation-meta-pair", {
        source: draft.source_language,
        target: draft.target_language
      })) + "</span>",
      "<span>" + A.esc(A.t("translation-meta-version", { version: draft.version })) + "</span>",
      "<span>" + A.esc(A.t("translation-meta-cost", {
        cost: A.money(draft.cost_micro),
        unit: A.t("translation-unit-usd")
      })) + "</span>",
      "<span>" + A.esc(A.t("translation-segments-count", {
        count: (draft.segments || []).length
      })) + "</span>"
    ];
    host.innerHTML = parts.join("");
  }

  // One chip per glossary requirement the segment still misses. A chip carries
  // the exact target form the term demands and a button that resolves it in
  // place (#3544); the server recomputes the list after every save, so a chip
  // never survives the text it describes.
  function differencesHtml(segment) {
    var differences = (segment && segment.glossary_differences) || [];
    if (!differences.length) return "";
    var action = A.t("translation-action-resolve");
    return (
      '<div class="gb-tr-diffs" role="group" aria-label="' +
      A.esc(A.t("translation-glossary-differences")) + '">' +
      '<span class="gb-tr-diff-label">' +
      A.esc(A.t("translation-glossary-differences")) + "</span>" +
      differences
        .map(function (difference) {
          return (
            '<span class="gb-tr-diff">' +
            '<span class="gb-tr-diff-text">' +
            A.esc(A.t("translation-glossary-difference", {
              source: difference.source,
              target: difference.target
            })) + "</span>" +
            '<button type="button" class="gb-tr-btn gb-tr-diff-resolve" data-diff-source="' +
            A.esc(difference.source) + '">' + A.esc(action) + "</button></span>"
          );
        })
        .join("") +
      "</div>"
    );
  }

  function renderSegments(draft) {
    syncReviewDraft(draft);
    var host = el("trSegments");
    if (!host) return;
    if (!draft) {
      host.innerHTML = '<div class="gb-tr-empty">' + A.esc(A.t("translation-review-empty")) + "</div>";
      syncReview();
      return;
    }
    var segments = draft.segments || [];
    if (!segments.length) {
      host.innerHTML = '<div class="gb-tr-empty">' + A.esc(A.t("translation-segments-empty")) + "</div>";
      syncReview();
      return;
    }
    var sourceLabel = A.t("translation-col-source");
    var targetLabel = A.t("translation-col-target");
    var saveLabel = A.t("translation-action-save");
    host.innerHTML = segments
      .map(function (segment) {
        var terms = segment.glossary_hits || [];
        return (
          '<div class="gb-tr-seg" role="listitem" data-segment-id="' + A.esc(segment.id) + '">' +
          '<div class="gb-tr-seg-head">' +
          '<span class="gb-tr-seg-pos">' + A.esc(String(segment.position + 1)) + "</span>" +
          badge(segment.status, A.SEGMENT_STATUS) +
          '<span class="gb-tr-seg-terms" data-role="terms">' +
          A.esc(terms.join(" · ")) + "</span>" +
          "</div>" +
          '<div class="gb-tr-seg-body">' +
          '<div class="gb-tr-seg-col">' +
          '<span class="gb-tr-seg-label">' + A.esc(sourceLabel) + "</span>" +
          '<p class="gb-tr-seg-source">' + A.esc(segment.source) + "</p>" +
          "</div>" +
          '<div class="gb-tr-seg-col">' +
          '<span class="gb-tr-seg-label">' + A.esc(targetLabel) + "</span>" +
          '<textarea class="gb-tr-seg-target" rows="3" aria-label="' + A.esc(targetLabel) +
          '">' + A.esc(segment.target) + "</textarea>" +
          '<div class="gb-tr-seg-foot">' +
          '<button type="button" class="gb-tr-btn gb-tr-seg-save" data-seg-save="' +
          A.esc(segment.id) + '">' + A.esc(saveLabel) + "</button>" +
          "</div></div></div>" +
          '<div class="gb-tr-seg-diffs" data-role="diffs">' + differencesHtml(segment) + "</div>" +
          "</div>"
        );
      })
      .join("");
    if (A.dirty && typeof A.dirty.restore === "function") A.dirty.restore();
    syncReview();
  }

  function renderVersions(versions) {
    A.state.versions = versions || [];
    var host = el("trVersions");
    if (!host) return;
    if (!A.state.versions.length) {
      host.innerHTML = '<p class="gb-tr-hint">' + A.esc(A.t("translation-versions-empty")) + "</p>";
      return;
    }
    var restore = A.t("translation-action-restore");
    host.innerHTML = A.state.versions
      .map(function (version) {
        return (
          '<div class="gb-tr-version">' +
          "<span>" + A.esc(A.t("translation-meta-version", { version: version.version })) + "</span>" +
          '<span class="gb-tr-version-note">' + A.esc(version.note || version.created_at || "") + "</span>" +
          '<button type="button" class="gb-tr-btn" data-version="' + A.esc(String(version.version)) +
          '">' + A.esc(restore) + "</button></div>"
        );
      })
      .join("");
  }

  function renderDirection() {
    var node = el("trDirection");
    var draft = A.state.draft;
    if (!node) return;
    node.textContent = draft
      ? A.t("translation-direction", "{source} → {target}", {
          source: draft.source_language || "—",
          target: draft.target_language || "—"
        })
      : "";
  }

  function renderEstimate() {
    var node = el("trEstimate");
    var draft = A.state.draft;
    if (!node) return;
    if (!draft) {
      node.textContent = "";
      return;
    }
    var pending = (draft.segments || []).filter(function (segment) {
      return segment.status === "pending" || !segment.target;
    });
    if (!pending.length) {
      node.textContent = A.t("translation-estimate-done", "No paid operation pending.");
      return;
    }
    var chars = pending.reduce(function (sum, segment) {
      return sum + String(segment.source || "").length;
    }, 0);
    var tokens = Math.max(1, Math.ceil(chars / 4));
    node.textContent = A.t("translation-estimate-usage",
      "Estimated usage: ~{tokens} tokens for {count} segment(s)", {
        tokens: tokens,
        count: pending.length
      });
  }

  function syncReviewDraft(draft) {
    var key = draft && draft.id != null ? String(draft.id) : "";
    A.state.reviewHasDraft = !!draft;
    A.state.reviewHasSegments = !!(draft && (draft.segments || []).length);
    if (String(A.state.reviewDraftId == null ? "" : A.state.reviewDraftId) !== key) {
      A.state.reviewDraftId = key;
      A.state.reviewSegmentId = null;
    }
  }

  function reviewRows(host) {
    return Array.prototype.slice.call(host.querySelectorAll(".gb-tr-seg")).map(function (row, index) {
      var diffs = row.querySelector(".gb-tr-seg-diffs");
      var badge = row.querySelector(".gb-tr-badge");
      var id = row.getAttribute("data-segment-id");
      return {
        id: id === null || id === "" ? String(index) : id,
        row: row,
        index: index,
        eligible: !!(diffs && diffs.textContent && diffs.textContent.trim()) ||
          !!(badge && badge.classList.contains("is-pending"))
      };
    });
  }

  function emptyReviewKey() {
    if (!A.state.reviewHasDraft) return "translation-review-empty";
    if (!A.state.reviewHasSegments) return "translation-segments-empty";
    return "translation-review-complete";
  }

  function syncReview() {
    var host = el("trSegments");
    var button = el("trNextUnreviewed");
    var hint = el("trNextUnreviewedHint");
    var rows = host ? reviewRows(host) : [];
    var hasCandidate = rows.some(function (item) { return item.eligible; });
    var reason = hasCandidate ? "" : A.t(emptyReviewKey());
    if (button) {
      button.disabled = !hasCandidate;
      if (reason) {
        button.setAttribute("title", reason);
        button.setAttribute("aria-label", reason);
      } else {
        button.removeAttribute("title");
        button.removeAttribute("aria-label");
      }
    }
    if (hint) hint.textContent = reason;
    return rows;
  }

  var highlightedRow;
  var highlightTimer;

  function nextUnreviewed() {
    var host = el("trSegments");
    if (!host) return;
    var rows = syncReview();
    var eligible = rows.filter(function (item) { return item.eligible; });
    if (!eligible.length) {
      if (typeof A.setStatus === "function") A.setStatus(A.t(emptyReviewKey()), null);
      return;
    }
    var currentId = A.state.reviewSegmentId == null ? "" : String(A.state.reviewSegmentId);
    var currentIndex = -1;
    rows.forEach(function (item) {
      if (currentId !== "" && String(item.id) === currentId) currentIndex = item.index;
    });
    var next = null;
    eligible.forEach(function (item) {
      if (!next && item.index > currentIndex) next = item;
    });
    var wrapped = false;
    if (!next) {
      wrapped = currentIndex !== -1;
      next = eligible[0];
    }
    A.state.reviewSegmentId = String(next.id);
    // A long source can fill the screen before the editable field even begins.
    var box = next.row.querySelector(".gb-tr-seg-target");
    var target = box || next.row;
    if (box) box.focus({ preventScroll: true });
    if (window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      target.scrollIntoView({ block: "center", behavior: "instant" });
    } else {
      target.scrollIntoView({ block: "center", behavior: "smooth" });
    }
    window.clearTimeout(highlightTimer);
    if (highlightedRow) highlightedRow.classList.remove("is-current");
    highlightedRow = next.row;
    highlightedRow.classList.add("is-current");
    highlightTimer = window.setTimeout(function () {
      highlightedRow.classList.remove("is-current");
      highlightedRow = null;
    }, 1600);
    if (wrapped && typeof A.setStatus === "function") {
      A.setStatus(A.t("translation-review-wrap"), null);
    }
  }

  function renderAll() {
    renderDraftMeta(A.state.draft);
    renderSegments(A.state.draft);
    renderVersions(A.state.versions);
    renderDrafts(A.state.drafts);
    renderGlossaries(A.state.glossaries);
    renderBudget(A.state.budget);
    renderDirection();
    renderEstimate();
  }

  A.render = {
    budget: renderBudget,
    languages: renderLanguages,
    strategies: renderStrategies,
    strategyHint: renderStrategyHint,
    glossaries: renderGlossaries,
    drafts: renderDrafts,
    draftMeta: renderDraftMeta,
    segments: renderSegments,
    differences: differencesHtml,
    versions: renderVersions,
    nextUnreviewed: nextUnreviewed,
    syncReview: syncReview,
    direction: renderDirection,
    estimate: renderEstimate,
    all: renderAll
  };
})();
