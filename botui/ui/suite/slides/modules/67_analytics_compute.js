"use strict";
(function (window) {
  var A = window.GBSlidesAnalytics = window.GBSlidesAnalytics || {};

  function countBy(items, keyOf, buckets) {
    var out = {};
    (buckets || []).forEach(function (name) { out[name] = 0; });
    items.forEach(function (item) {
      var name = keyOf(item);
      out[name] = (out[name] || 0) + 1;
    });
    return out;
  }

  A.isVerifiedShareLinkView = function (item) {
    if (!item || item.action !== A.VERIFIED_VIEW_ACTION) return false;
    if (item.actor_id !== A.VERIFIED_VIEW_ACTOR) return false;
    var payload = item.payload;
    return !!payload && typeof payload === "object" &&
      payload.via === A.VERIFIED_VIEW_VIA;
  };

  var MAX_SLIDES = 1024;
  var MAX_COUNT = 1000000000000;
  function refused(code) {
    return { ok: false, status: "refused", refused: true, code: code, error: code,
      available: false, verified: false, empty: false, disabled: false,
      unavailable: false, opens: null, views: null, sessions: null,
      slideEntries: null, rows: [], perSlide: [], slides: [] };
  }
  function countValue(value, fallback) {
    if (value === undefined || value === null) return fallback;
    var number = Number(value);
    return isFinite(number) && Math.floor(number) === number &&
      number >= 0 && number <= MAX_COUNT ? number : NaN;
  }
  function statusToken(value, fallback) {
    var text = String(value == null ? "" : value).trim().toLowerCase();
    if (text === "ready" || text === "ok" || text === "enabled") return "ready";
    if (text === "empty") return "empty";
    if (text === "disabled" || text === "off" || text === "measurement-disabled") return "disabled";
    if (text === "unavailable" || text === "error") return "unavailable";
    return fallback || "";
  }

  // Mirrors botslides/src/analytics/counts.rs `summarize_slide_counts` when
  // the WASM/rules script is not loaded (e.g. Node offline harnesses).
  function localSummarize(input) {
    if (!input || typeof input !== "object" || Array.isArray(input)) return refused("malformed-encoding");
    var status = statusToken(input.status, input.disabled === true ||
      input.measurement_enabled === false ? "disabled" :
      (input.unavailable === true ? "unavailable" : "ready"));
    if (!status) return refused("malformed-status");
    var source = Array.isArray(input.slides) ? input.slides :
      (Array.isArray(input.perSlide) ? input.perSlide :
        (Array.isArray(input.rows) ? input.rows : []));
    if (source.length > MAX_SLIDES) return refused("slide-limit");
    var slides = [];
    for (var i = 0; i < source.length; i += 1) {
      var item = source[i] || {};
      var order = countValue(item.order !== undefined ? item.order :
        (item.slide_index !== undefined ? item.slide_index : i), i);
      var entries = countValue(item.entries !== undefined ? item.entries : item.entered, 0);
      var sessions = countValue(item.sessions !== undefined ? item.sessions :
        item.uniqueSessions, 0);
      var id = String(item.slide_id !== undefined ? item.slide_id :
        (item.slideId !== undefined ? item.slideId : (item.id || "")));
      if (!isFinite(order) || order >= MAX_SLIDES || !isFinite(entries) ||
          !isFinite(sessions) || !id || id.length > 128 || /[\t\r\n]/.test(id)) {
        return refused("malformed-slide");
      }
      slides.push({ slide_id: id, order: order, entries: entries, sessions: sessions });
    }
    var opens = countValue(input.opens !== undefined ? input.opens : input.views, 0);
    var totalSessions = countValue(input.sessions, 0);
    var sumEntries = slides.reduce(function (sum, row) { return sum + row.entries; }, 0);
    var slideEntries = countValue(input.slideEntries !== undefined ? input.slideEntries :
      (input.slide_entries !== undefined ? input.slide_entries : sumEntries), sumEntries);
    if (!isFinite(opens) || !isFinite(totalSessions) || !isFinite(slideEntries)) {
      return refused("inconsistent-counts");
    }
    if (status === "disabled" || status === "unavailable") {
      if (opens || totalSessions || slideEntries || slides.length) return refused("inconsistent-counts");
      return { ok: true, status: status, refused: false, available: false, verified: false,
        empty: false, disabled: status === "disabled", unavailable: status === "unavailable",
        opens: 0, views: 0, sessions: 0, slideEntries: 0, rows: [], perSlide: [], slides: [] };
    }
    if (totalSessions > opens) return refused("inconsistent-counts");
    var orders = {}, ids = {}, total = 0;
    slides.forEach(function (row) {
      if (row.order >= slides.length || orders[row.order]) throw { code: "duplicate-order" };
      if (ids[row.slide_id]) throw { code: "duplicate-slide" };
      orders[row.order] = true;
      ids[row.slide_id] = true;
      if (row.sessions > totalSessions || row.sessions > row.entries) {
        throw { code: "inconsistent-counts" };
      }
      total += row.entries;
    });
    if (total !== slideEntries) return refused("inconsistent-counts");
    if (status === "empty" && (opens || totalSessions || slideEntries)) return refused("inconsistent-counts");
    if (status === "ready" && opens === 0 && slideEntries !== 0) return refused("inconsistent-counts");
    var rows = slides.slice().sort(function (a, b) { return a.order - b.order; });
    var empty = opens === 0 && slideEntries === 0 && totalSessions === 0;
    var finalStatus = empty && status === "ready" ? "empty" : status;
    return { ok: true, status: finalStatus, refused: false, available: true, verified: true,
      empty: empty, disabled: false, unavailable: false, opens: opens, views: opens,
      sessions: totalSessions, slideEntries: slideEntries, rows: rows, perSlide: rows,
      slides: rows };
  }

  A.summarize_slide_counts = function (input) {
    var rules = window.GBSlidesAnalyticsRules;
    if (rules && typeof rules.summarize_slide_counts === "function") {
      return rules.summarize_slide_counts(input);
    }
    try { return localSummarize(input); } catch (error) {
      return refused(error && error.code ? error.code : "malformed-encoding");
    }
  };
  A.summarizeSlideCounts = A.summarize_slide_counts;

  A.buildVerifiedAggregate = function (body) {
    if (!body || typeof body !== "object" || Array.isArray(body)) return null;
    var recognized = body.status !== undefined || body.opens !== undefined ||
      body.views !== undefined || body.sessions !== undefined ||
      body.slides !== undefined || body.perSlide !== undefined ||
      body.rows !== undefined || body.slideEntries !== undefined ||
      body.slide_entries !== undefined;
    if (!recognized) return null;
    var status = statusToken(body.status, body.disabled === true ||
      body.measurement_enabled === false ? "disabled" :
      (body.unavailable === true ? "unavailable" : "ready"));
    var source = Array.isArray(body.slides) ? body.slides :
      (Array.isArray(body.perSlide) ? body.perSlide :
        (Array.isArray(body.rows) ? body.rows : []));
    var slides = source.map(function (row, index) {
      row = row || {};
      return {
        slide_id: String(row.slide_id !== undefined ? row.slide_id :
          (row.slideId !== undefined ? row.slideId : (row.id || "slide-" + (index + 1)))),
        order: countValue(row.order !== undefined ? row.order :
          (row.slide_index !== undefined ? row.slide_index : index), index),
        entries: countValue(row.entries !== undefined ? row.entries :
          (row.slideEntries !== undefined ? row.slideEntries : row.entered), 0),
        sessions: countValue(row.sessions !== undefined ? row.sessions :
          row.uniqueSessions, 0)
      };
    });
    return {
      status: status,
      opens: countValue(body.opens !== undefined ? body.opens : body.views, 0),
      sessions: countValue(body.sessions, 0),
      slideEntries: countValue(body.slideEntries !== undefined ? body.slideEntries :
        body.slide_entries, slides.reduce(function (sum, row) {
          return sum + (isFinite(row.entries) ? row.entries : 0);
        }, 0)),
      slides: slides,
      firstView: body.firstView || body.first_view || "",
      lastView: body.lastView || body.last_view || "",
      partial: !!body.partial,
      reason: body.reason || ""
    };
  };

  function verifiedTime(value) {
    if (typeof value === "number" && isFinite(value) && value > 0) return A.dateLabel(value);
    var parsed = Date.parse(value);
    return isNaN(parsed) ? "" : A.dateLabel(parsed);
  }

  A.summarizeVerified = function (verified) {
    var source = verified || A.verified || {};
    var status = source.status || "idle";
    var aggregate = source.aggregate && typeof source.aggregate === "object" ?
      source.aggregate :
      (source.opens !== undefined || source.slides !== undefined ? source : null);
    var ready = status === "ready" || status === "empty";
    var normalized = statusToken(status, status === "idle" || status === "loading" ? status : "unavailable");
    if (normalized === "disabled" || status === "disabled") {
      return { status: "disabled", ready: false, available: false, verified: false,
        disabled: true, empty: false, unavailable: false, source: "server",
        views: null, opens: null, sessions: null, slideEntries: null,
        rows: [], perSlide: [], slides: [], firstView: "", lastView: "",
        fetchedAt: A.num(source.fetchedAt, 0), partial: !!source.partial,
        reason: source.reason || "" };
    }
    if (aggregate) {
      var summary = source.summary && source.summary.ok ?
        source.summary : A.summarize_slide_counts(aggregate);
      if (!summary.ok) {
        return { status: "unavailable", ready: false, available: false, verified: false,
          disabled: false, empty: false, unavailable: true, source: "server",
          views: null, opens: null, sessions: null, slideEntries: null,
          rows: [], perSlide: [], slides: [], firstView: "", lastView: "",
          fetchedAt: A.num(source.fetchedAt, 0), partial: !!source.partial,
          reason: summary.code || "inconsistent" };
      }
      var first = verifiedTime(aggregate.firstView);
      var last = verifiedTime(aggregate.lastView);
      return {
        status: summary.status,
        ready: summary.available,
        available: summary.available,
        verified: summary.verified,
        disabled: summary.disabled,
        empty: summary.empty,
        unavailable: summary.unavailable,
        source: "server",
        views: summary.available ? summary.views : null,
        opens: summary.available ? summary.opens : null,
        sessions: summary.available ? summary.sessions : null,
        slideEntries: summary.available ? summary.slideEntries : null,
        rows: summary.rows,
        perSlide: summary.rows,
        slides: summary.rows,
        firstView: summary.available ? first : "",
        lastView: summary.available ? last : "",
        fetchedAt: A.num(source.fetchedAt, 0),
        partial: !!source.partial,
        reason: source.reason || ""
      };
    }
    if (normalized === "unavailable") {
      return { status: "unavailable", ready: false, available: false, verified: false,
        disabled: false, empty: false, unavailable: true, source: "server",
        views: null, opens: null, sessions: null, slideEntries: null,
        rows: [], perSlide: [], slides: [], firstView: "", lastView: "",
        fetchedAt: A.num(source.fetchedAt, 0), partial: !!source.partial,
        reason: source.reason || "" };
    }
    var items = Array.isArray(source.items) ? source.items : [];
    var views = 0;
    var firstTs = 0;
    var lastTs = 0;
    var sessionIds = [];
    var entryCount = 0;
    var slideCounts = {};
    items.forEach(function (item) {
      if (!A.isVerifiedShareLinkView(item)) return;
      views += 1;
      var payload = item.payload || {};
      var sessionId = payload.session_id || payload.sessionId || item.session_id;
      if (sessionId) {
        if (sessionIds.indexOf(sessionId) < 0) sessionIds.push(sessionId);
      }
      var slideIndex = payload.slide_index !== undefined ? payload.slide_index :
        payload.slideId;
      if (slideIndex !== undefined) {
        entryCount += 1;
        var key = String(slideIndex);
        slideCounts[key] = (slideCounts[key] || 0) + 1;
      }
      var ts = Date.parse(item.created_at);
      if (isNaN(ts)) return;
      if (!firstTs || ts < firstTs) firstTs = ts;
      if (!lastTs || ts > lastTs) lastTs = ts;
    });
    var sessions = sessionIds.length || views;
    var rows = Object.keys(slideCounts).map(function (id, index) {
      return { slide_id: id, slideId: id, slide_index: index, order: index,
        entries: slideCounts[id], sessions: slideCounts[id] };
    });
    return {
      status: ready ? status : "unavailable",
      ready: ready,
      available: ready,
      verified: ready,
      disabled: false,
      empty: ready && views === 0,
      unavailable: !ready && status !== "idle" && status !== "loading",
      source: "server",
      views: ready ? views : null,
      opens: ready ? views : null,
      sessions: ready ? sessions : null,
      slideEntries: ready ? entryCount : null,
      rows: ready ? rows : [],
      perSlide: ready ? rows : [],
      slides: ready ? rows : [],
      firstView: ready && firstTs ? A.dateLabel(firstTs) : "",
      lastView: ready && lastTs ? A.dateLabel(lastTs) : "",
      fetchedAt: A.num(source.fetchedAt, 0),
      partial: !!source.partial,
      reason: source.reason || ""
    };
  };

  A.compute = function (state, verified) {
    var data = state || A.fresh();
    var events = Array.isArray(data.events) ? data.events : [];
    var viewers = Array.isArray(data.viewers) ? data.viewers : [];
    var opens = events.filter(function (event) { return event.type === "open"; });
    var timestamps = opens.map(function (event) { return A.num(event.ts, 0); });
    var first = timestamps.length ? Math.min.apply(null, timestamps) : 0;
    var last = timestamps.length ? Math.max.apply(null, timestamps) : 0;
    var slideCount = Math.max(1, A.num(data.slideCount, A.SLIDE_COUNT));
    var perSlide = [];
    for (var index = 0; index < slideCount; index += 1) {
      var entered = events.filter(function (event) {
        return event.type === "enter" && A.num(event.slide, -1) === index;
      });
      var dwellRows = events.filter(function (event) {
        return event.type === "dwell" && A.num(event.slide, -1) === index;
      });
      var dwellMs = dwellRows.reduce(function (sum, event) {
        return sum + A.num(event.duration, 0);
      }, 0);
      var exits = events.filter(function (event) {
        return event.type === "leave" && A.num(event.slide, -1) === index;
      }).length;
      perSlide.push({
        slide: index,
        entered: entered.length,
        dwellMs: dwellMs,
        avgDwellMs: entered.length ? Math.round(dwellMs / entered.length) : 0,
        exits: exits
      });
    }
    var dropOffSlide = 0;
    var dropOffCount = 0;
    perSlide.slice(0, -1).forEach(function (row) {
      if (row.exits > dropOffCount) { dropOffCount = row.exits; dropOffSlide = row.slide; }
    });
    var completed = viewers.filter(function (viewer) { return !!viewer.completed; }).length;
    var unique = viewers.length || opens.reduce(function (ids, event) {
      if (ids.indexOf(event.viewerId) < 0) ids.push(event.viewerId);
      return ids;
    }, []).length;
    return {
      views: opens.length,
      uniqueViewers: unique,
      firstView: first ? A.dateLabel(first) : "",
      lastView: last ? A.dateLabel(last) : "",
      slideCount: slideCount,
      perSlide: perSlide,
      completedViewers: completed,
      completionRate: unique ? Math.round((completed / unique) * 10000) / 100 : 0,
      dropOffSlide: dropOffCount ? dropOffSlide : 0,
      dropOffCount: dropOffCount,
      deviceBuckets: countBy(viewers, function (viewer) {
        return A.bucketDevice(viewer.deviceRaw);
      }, A.DEVICE_BUCKETS),
      geoBuckets: countBy(viewers, function (viewer) {
        return A.bucketGeo(viewer.geoRaw);
      }, A.GEO_BUCKETS),
      demo: true,
      source: "local-demo",
      // Server-verified share-link views are summarised on their own track;
      // demo events never inflate them and they never overwrite demo metrics.
      verified: A.summarizeVerified(verified)
    };
  };

  function cell(value) {
    var text = value === null || value === undefined ? "" : String(value);
    return "\"" + text.split("\"").join("\"\"") + "\"";
  }

  function row(values) {
    return values.map(cell).join(",") + "\n";
  }

  A.csv = {};

  A.csv.summary = function (report) {
    var data = report || A.compute(A.state || A.fresh());
    var out = row(["slide", "entered", "dwell_ms", "avg_dwell_ms", "exits"]);
    data.perSlide.forEach(function (item) {
      out += row([item.slide + 1, item.entered, item.dwellMs, item.avgDwellMs, item.exits]);
    });
    return out;
  };

  A.csv.viewers = function (state, anonymise) {
    var data = state || A.fresh();
    var strip = anonymise === undefined ? !!(data.options && data.options.anonymise) : !!anonymise;
    var viewers = Array.isArray(data.viewers) ? data.viewers : [];
    var out;
    if (strip) {
      out = row(["pseudonym", "device_bucket", "geo_bucket", "slides_seen", "dwell_ms", "completed"]);
      viewers.forEach(function (viewer) {
        out += row([A.pseudonym(viewer.id), A.bucketDevice(viewer.deviceRaw),
          A.bucketGeo(viewer.geoRaw), viewer.slidesSeen, viewer.dwellMs, !!viewer.completed]);
      });
    } else {
      out = row(["viewer_id", "email", "name", "device", "geo", "slides_seen", "dwell_ms", "completed"]);
      viewers.forEach(function (viewer) {
        out += row([viewer.id, viewer.email, viewer.name, viewer.deviceRaw, viewer.geoRaw,
          viewer.slidesSeen, viewer.dwellMs, !!viewer.completed]);
      });
    }
    return out;
  };

  A.prune = function (state, now) {
    var cutoff = A.num(now, Date.now()) - A.num(state.options && state.options.retentionDays, 90) * 86400000;
    var before = state.events.length;
    state.events = state.events.filter(function (event) { return A.num(event.ts, 0) >= cutoff; });
    return before - state.events.length;
  };
})(typeof window !== "undefined" ? window : globalThis);
