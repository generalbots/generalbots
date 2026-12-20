    document.addEventListener("DOMContentLoaded", async () => {
        if (typeof window.WindowManager !== "undefined") {
            window.wm = window.WindowManager;
        }

        const pathParts = window.location.pathname.split('/');
        const botName = pathParts[1] || 'default';
        
        try {
            const response = await fetch("/suite/partials/chat.html?_=" + Date.now());
            if (response.ok) {
                const htmlContent = await response.text();
                window.wm.open("chat", "Chat", htmlContent);
            }
        } catch (err) {
            console.error("Failed to auto-open chat:", err);
        }
    });

    setInterval(() => {
        const now = new Date();
        const timeEl = document.getElementById("clock-time");
        const dateEl = document.getElementById("clock-date");
        if (timeEl)
            timeEl.textContent = gbFormatTime(now, {
                hour: "2-digit",
                minute: "2-digit",
            });
        if (dateEl) dateEl.textContent = gbFormatDate(now);
        const clockBtn = document.getElementById("taskbarClock");
        if (clockBtn && timeEl && dateEl) {
            const base = (window.gbT && window.gbT("taskbar-open-calendar", "Open calendar")) || "Open calendar";
            clockBtn.setAttribute("aria-label", base + " " + timeEl.textContent + " " + dateEl.textContent);
        }
    }, 1000);
