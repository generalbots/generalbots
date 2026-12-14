"use strict";

/* Console socket: one connection per joined attendant, exponential backoff and
   a visible connection state. Queue state lives in the REST endpoints; the
   socket only says "something changed" so a missed frame is harmless. */

function connectWebSocket() {
    if (!attendantJoined || !currentAttendantId) return;
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
        setConnectionState("offline");
        return;
    }
    if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
    if (reconnectTimer) {
        clearTimeout(reconnectTimer);
        reconnectTimer = null;
    }
    try {
        const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
        const base = window.location.host || "localhost";
        ws = new WebSocket(
            protocol + "//" + base +
            "/api/attendance/ws?attendant_id=" + encodeURIComponent(currentAttendantId),
        );
        ws.onopen = () => {
            reconnectAttempts = 0;
            setConnectionState("live");
        };
        ws.onmessage = (event) => {
            let data = null;
            try {
                data = JSON.parse(event.data);
            } catch (e) {
                return;
            }
            handleWebSocketMessage(data);
        };
        ws.onclose = () => {
            ws = null;
            if (!attendantJoined) {
                setConnectionState("offline");
                return;
            }
            setConnectionState("polling");
            attemptReconnect();
        };
        ws.onerror = () => {
            if (ws) ws.close();
        };
    } catch (error) {
        ws = null;
        setConnectionState("offline");
        attemptReconnect();
    }
}

function attemptReconnect() {
    if (!attendantJoined || reconnectTimer) return;
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
        setConnectionState("offline");
        return;
    }
    reconnectAttempts += 1;
    const delay = Math.min(2000 * reconnectAttempts, 15000);
    reconnectTimer = setTimeout(() => {
        reconnectTimer = null;
        connectWebSocket();
    }, delay);
}

function handleWebSocketMessage(data) {
    const type = data.type || data.notification_type;
    switch (type) {
        case "connected":
            setConnectionState("live");
            break;
        case "keepalive":
            if (connectionState === "offline") setConnectionState("polling");
            break;
        case "lagged":
            void loadQueue();
            break;
        case "new_conversation":
            showToast(at("attendant-toast-new-conversation", "New conversation in queue"), "info");
            void loadQueue();
            playNotificationSound();
            break;
        case "new_message":
            if (data.session_id === currentSessionId) void loadMessages(data.session_id);
            showToast(
                at("attendant-toast-new-message", "New message from {name}", {
                    name: data.user_name || at("attendant-anonymous", "Anonymous"),
                }),
                "info",
            );
            void loadQueue();
            playNotificationSound();
            break;
        case "attendant_response":
            if (data.session_id === currentSessionId && data.assigned_to !== currentAttendantId) {
                void loadMessages(data.session_id);
            }
            break;
        case "queue_update":
            void loadQueue();
            break;
        case "transfer":
            if (data.assigned_to === currentAttendantId) {
                showToast(at("attendant-toast-transfer-in", "A conversation was transferred to you"), "info");
                void loadQueue();
                playNotificationSound();
            }
            break;
        default:
            break;
    }
}

function playNotificationSound() {
    try {
        const AudioCtor = window.AudioContext || window.webkitAudioContext;
        if (!AudioCtor) return;
        const context = new AudioCtor();
        const oscillator = context.createOscillator();
        const gain = context.createGain();
        oscillator.connect(gain);
        gain.connect(context.destination);
        oscillator.frequency.value = 800;
        oscillator.type = "sine";
        gain.gain.setValueAtTime(0.15, context.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.01, context.currentTime + 0.3);
        oscillator.start(context.currentTime);
        oscillator.stop(context.currentTime + 0.3);
    } catch (e) {
        gbLog.debug("Notification sound unavailable");
    }
}

function sendWebSocketMessage(data) {
    if (ws && ws.readyState === WebSocket.OPEN) {
        ws.send(JSON.stringify(data));
    }
}

function markAsRead(sessionId) {
    sendWebSocketMessage({ type: "read", session_id: sessionId });
}

function sendTypingIndicator() {
    if (currentSessionId) sendWebSocketMessage({ type: "typing", session_id: currentSessionId });
}

window.addEventListener("online", () => {
    if (attendantJoined) {
        reconnectAttempts = 0;
        connectWebSocket();
        void loadQueue();
    }
});

var EMOJI_SET = [
                "😀","😃","😄","😁","😆","😅","😂","🤣","😊","😇","🙂","😉","😍","😘","😜","🤪","🤗","🤔","🤨","😐","😑","😶","😏","😒","🙄","😬","😮","😯","😴","🤤","😪","😷","🤒","🤕","🤢","🤮","🥳","😎","🤓","🧐","😕","😟","🙁","😖","😞","😤","😢","😭","😱","😳","🤯","😰","😥","😓","🤩","😡","😠","🤬","😈","💀","👻","👽","🤖","💩","🙏","👏","👍","👎","👊","✊","🤛","🤜","🤞","✌️","🤟","🤘","👌","🤌","🤏","👈","👉","👆","👇","☝️","✋","🤚","🖐️","🖖","👋","🤝","💪","🫶","✍️","💅","🤳","👀","👂","👃","🧠","🦷","👅","💋","❤️","🧡","💛","💚","💙","💜","🖤","🤍","💔","❣️","💕","💞","💓","💗","💖","💘","💝","💯","💢","💥","💫","💦","💨","💣","💬","💭","💤","🔥","✨","⭐","🌟","⚡","☄️","🌈","☀️","🌤️","⛅","🌧️","⛈️","🌨️","❄️","☃️","🌊","🌍","🌎","🌏","🌕","🌙","🪐","🍎","🍐","🍊","🍋","🍌","🍉","🍇","🍓","🫐","🍒","🍑","🥭","🍍","🥥","🥝","🍅","🥑","🥦","🥕","🌽","🍞","🥐","🧀","🍳","🥞","🍔","🍟","🍕","🌭","🥪","🌮","🌯","🍜","🍣","🍤","🍦","🍩","🍪","🎂","🍰","🧁","🍫","🍬","🍭","🍺","🍻","🥂","☕","🍵","🥤","🍾","⚽","🏀","🏈","⚾","🎾","🏐","🏉","🎱","🏓","🏸","🥅","🎯","🏹","🎮","🕹️","🎲","🎰","🎳","🎧","🎤","🎸","🎹","🥁","🎺","🎻","🎬","🎨","🎭","🏆","🥇","🥈","🥉","🏅","🚗","🚕","🚙","🚌","🚎","🏎️","🚓","🚑","🚒","🚐","🛴","🚲","🛵","🏍️","✈️","🚀","🛸","🚁","⛵","🚤","🛳️","🚦","🗺️","⌚","📱","💻","⌨️","🖥️","🖨️","🖱️","💽","💾","💿","📀","📷","📸","📹","🎥","📞","☎️","📟","📠","📺","📻","🧭","⏰","🌡️","🔋","🔌","💡","🔦","🕯️","💎","🗝️","🔑","🔨","🪛","🔧","⚙️","🔩","🧲","💉","🩹","💊","📎","📌","📍","📏","📐","✂️","🗃️","📁","📂","🗂️","📅","📆","🗒️","📇","📈","📉","📊","📋","📝","✏️","🖊️","🖋️","✒️","🖌️","🖍️","📚","📖","📕","📗","📘","📙","📰","🗞️","🏷️","🔖","💰","💸","💵","💴","💶","💷","💳","🧾","✉️","📧","📨","📩","📤","📥","📦","📫","📪","📬","📭","📮","🗳️","✅","❌","❓","❗","‼️","⁉️","⭕","🔴","🟠","🟡","🟢","🔵","🟣","⚫","⚪","🟤","🔺","🔻","🔸","🔹","🔶","🔷","🔔","🔕","🎵","🎶","🔇","🔈","🔉","🔊","📢","📣","🚫","⛔","🚧","⚠️","🚸","♻️","🔱","⚜️","🔰","🏁","🎌","🏳️","🏳️🌈","🇧🇷","🇺🇸","🇬🇧","🇪🇸","🇫🇷","🇩🇪","🇮🇹","🇯🇵","🇨🇳","🇰🇷","🇲🇽","🇵🇹","🇦🇷","🇨🇱","🇨🇴","🇵🇪","🇺🇾","👑","🎓","🎒","🧳","🎁","🎉","🎊","🎈","🎀","🪄","🔮","🧿","🔭","🔬","🧪","🧫","🧬","🩺","⚕️","🏥","🦠","🧼","🧽","🧴","🪥","🪒","🧷","👕","👖","🧥","🥼","👔","👗","👙","👘","🥻","👟","🥾","👠","👡","🩰","🧦","🧤","🧣","🧢","🎩","👒","🪖","⛑️","💄","💍","🕶️","🥽","🥷","🦸","🦸♀️","🦸♂️","🦹","🧙","🧙♀️","🧚","🧛","🧜","🧝","🧞","🧟","🦄","🐉","🦖","🦕","🦈","🐋","🐳","🐬","🐟","🐠","🐡","🦐","🦞","🦀","🐙","🦑","🐚","🐌","🦋","🐛","🐜","🐝","🐞","🦗","🕷️","🕸️","🦂","🦟","🐢","🐍","🦎","🐸","🐊","🐆","🐅","🦓","🦍","🦧","🐘","🦛","🦏","🐫","🦒","🦘","🐃","🐂","🐄","🐎","🐖","🐏","🐑","🐐","🦌","🐕","🐩","🦮","🐈","🦜","🦚","🦉","🦢","🦩","🕊️","🐇","🦝","🦨","🦡","🦫","🦦","🦥","🐁","🐭","🐹","🐰","🐻","🐨","🐼","🐯","🦁","🐮","🐷","🐸","🐵","🙈","🙉","🙊","🐒","🦆","🐓","🦃","🦅","🦇","🦔","🐿️","🐾","👶","🧒","👦","👧","🧑","👨","👩","🧓","👴","👵","👨👩👧👦","🧑🤝🧑","👭","👫","👬","💑","👩❤️👨","💏","👪","🌱","🌿","☘️","🍀","🌵","🌴","🌳","🌲","🍁","🍂","🍃","🌸","🌺","🌻","🌞","🌝","🌛","🌜","🌚","🌙","🌐","🏔️","⛰️","🌋","🗻","🏕️","🏖️","🏜️","🏝️","🏞️","🏟️","🏛️","🏠","🏡","🏢","🏣","🏤","🏥","🏦","🏨","🏩","🏪","🏫","🏬","🏭","🏯","🏰","💒","🗼","🗽","⛲","⛺","🌁","🌃","🏙️","🌄","🌅","🌆","🌇","🌉","♨️","🌌","🎠","🎡","🎢","🎪","🎭","🎨","🎰","🚃","🚋","🚝","🚂","🚆","🚇","🚉","🚊","🚏","🛤️","🛣️","🛫","🛬","🛩️","💺","🧮","🖇️","🪝","🪢","🪡","🧵","🪶","🧶","🧷","🎗️","🎟️","🎫","🎼","🎙️","🎚️","🎛️","🎷","🪘","🪗","🪕","👾","🎴","🃏","🀄","♠️","♥️","♦️","♣️","🎲","🧩","♟️","🎖️","🥎","🥏","🏏","🏑","🏒","🥍","🥊","🥋","⛳","⛸️","🎣","🤿","🎽","🎿","🛷","🥌","🪀","🪁","🔫","🧨","⚔️","🛡️","🏺","📿","🫧","🛎️","🚪","🪑","🛋️","🛏️","🛌","🧸","🪆","🖼️","🪞","🪟","🛍️","🛒","🎏","🎐","💌","📯","🧴","🪒","🩲","🩳","🥻","🩴","🩰","🪖","🦸♀️","🦸♂️","🦹♀️","🦹♂️","🧙♀️","🧙♂️","🧚♀️","🧚♂️","🧛♀️","🧛♂️","🧜♀️","🧜♂️","🧝♀️","🧝♂️","🧞♀️","🧞♂️","🧟♀️","🧟♂️","🐈⬛","🐻❄️","🫏","🫎","🫘","🫙","🪹","🪺","🫃","🫄","🫅","🫠","🫡","🫢","🫣","🫤","🫥","🫦","🫧","🫨","🫰","🫱","🫲","🫳","🫴","🫵","🫶","🫷","🫸","🩷","🩵","🩶"
            ];

            var SKIN_TONES = ["🏻", "🏼", "🏽", "🏾", "🏿"];

            function getRecentEmojis() {
                try {
                    var raw = localStorage.getItem("gb-attendant-recent-emojis");
                    return raw ? JSON.parse(raw) : [];
                } catch (e) {
                    return [];
                }
            }

            function rememberEmoji(emoji) {
                var recent = getRecentEmojis().filter(function (e) {
                    return e !== emoji;
                });
                recent.unshift(emoji);
                if (recent.length > 24) recent = recent.slice(0, 24);
                try {
                    localStorage.setItem(
                        "gb-attendant-recent-emojis",
                        JSON.stringify(recent),
                    );
                } catch (e) {   }
            }

            function insertEmoji() {
                var picker = document.getElementById("emojiPicker");
                if (!picker) return;
                if (picker.style.display !== "none") {
                    picker.style.display = "none";
                    return;
                }
                renderEmojiPicker(picker, "");
                picker.style.display = "";
            }

            function renderEmojiPicker(picker, query) {
                var recent = getRecentEmojis();
                var q = query.trim().toLowerCase();
                var list = EMOJI_SET.filter(function (e) {
                    return !q || e.indexOf(q) !== -1 || emojiHasLabel(e, q);
                });
                if (q && !list.length) {
                    list = EMOJI_SET;
                }

                var html =
                    '<div class="emoji-picker-search">' +
                    '<input type="text" id="emojiSearch" placeholder="Search emoji..." value="' +
                    escapeHtml(query) +
                    '">' +
                    "</div>" +
                    (recent.length
                        ? '<div class="emoji-picker-section">Recent</div>' +
                          '<div class="emoji-picker-grid">' +
                          recent
                              .map(function (e) {
                                  return '<button class="emoji-item" onclick="pickEmoji(\'' +
                                      escapeHtml(e) +
                                      "')" + "\">" +
                                      e +
                                      "</button>";
                              })
                              .join("") +
                          "</div>"
                        : "") +
                    '<div class="emoji-picker-section">All</div>' +
                    '<div class="emoji-picker-grid">' +
                    list
                        .map(function (e) {
                            return '<button class="emoji-item" onclick="pickEmoji(\'' +
                                escapeHtml(e) +
                                "')" + "\">" +
                                e +
                                "</button>";
                        })
                        .join("") +
                    "</div>";
                picker.innerHTML = html;
                var search = document.getElementById("emojiSearch");
                if (search) {
                    search.addEventListener("input", function () {
                        renderEmojiPicker(picker, search.value);
                    });
                    search.focus();
                }
            }
