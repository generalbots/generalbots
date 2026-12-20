            (() => {
                var timeEl = null, dateEl = null, last = "";
                var deferBoot = window.gbDeferIdle || function (fn) {
                    if (typeof window.requestIdleCallback === "function") return window.requestIdleCallback(fn, { timeout: 800 });
                    return window.setTimeout(fn, 1);
                };
                function paintClock(formatted) {
                    if (timeEl) timeEl.textContent = formatted.time;
                    if (dateEl) dateEl.textContent = formatted.date;
                    var clockBtn = document.getElementById("taskbarClock");
                    if (clockBtn) {
                        var base = (window.gbT && window.gbT("taskbar-open-calendar", "Open calendar")) || "Open calendar";
                        clockBtn.setAttribute("aria-label", base + " " + formatted.time + " " + formatted.date);
                    }
                }
                function renderClock() {
                    if (document.hidden) return;
                    if (!timeEl) timeEl = document.getElementById("clock-time");
                    if (!dateEl) dateEl = document.getElementById("clock-date");
                    const now = new Date();
                    const formatted = window.GBDateTime
                        ? window.GBDateTime.now()
                        : {
                              time: gbFormatTime(now, { hour: "2-digit", minute: "2-digit" }),
                              date: gbFormatDate(now),
                          };
                    var key = formatted.time + "|" + formatted.date;
                    if (key === last) return;
                    last = key;
                    deferBoot(function () { paintClock(formatted); });
                }
                renderClock();
                setInterval(renderClock, 1000);
                window.addEventListener("storage", (e) => {
                    if (e.key === "gb-date-format" || e.key === "gb-time-format") { last = ""; renderClock(); }
                });
            })();
