"use strict";

/* Emoji picker: labels for search and insertion into the composer. The list
   itself lives in attendant-websocket.js. */

function emojiHasLabel(emoji, q) {
                var labels = {
                    "😀": "smile happy grin",
                    "😂": "laugh cry joy",
                    "❤️": "heart love",
                    "👍": "thumbs up yes",
                    "👎": "thumbs down no",
                    "🙏": "pray please thanks",
                    "🎉": "party celebrate",
                    "👏": "clap applause",
                    "💯": "hundred percent",
                    "✅": "check done ok",
                    "❌": "cross no error",
                    "⚠️": "warning",
                    "🔥": "fire hot",
                    "✨": "sparkle shine",
                    "💡": "idea lightbulb",
                    "📎": "clip attachment",
                    "📦": "package box delivery",
                    "🔒": "lock secure",
                    "📞": "phone call",
                    "✉️": "email mail",
                    "💰": "money cash payment",
                    "💳": "card credit payment",
                    "🧾": "receipt invoice",
                    "⭐": "star rating",
                    "🏆": "trophy award winner",
                    "🥇": "gold medal",
                    "💪": "strong muscle",
                    "🤝": "handshake deal agree",
                    "🚀": "rocket launch ship",
                    "⏰": "clock time alarm",
                    "📅": "calendar date schedule",
                    "📌": "pin location",
                    "📍": "location map pin",
                    "🔍": "search magnifier",
                    "📈": "chart growth increase",
                    "📉": "chart decline decrease",
                    "📊": "bar chart stats",
                    "🗂️": "folder organize",
                    "🖥️": "computer desktop",
                    "💻": "laptop computer",
                    "📱": "phone mobile",
                    "🔧": "wrench fix repair",
                    "🔨": "hammer tool",
                    "⚙️": "gear settings",
                    "🧪": "test lab experiment",
                    "🦠": "virus bug health",
                    "💊": "pill medicine health",
                    "🏥": "hospital health",
                    "👨‍⚕️": "doctor medic",
                    "🤖": "robot ai",
                    "👋": "wave hello bye",
                    "👀": "eyes watch see",
                    "💬": "chat message talk",
                    "📝": "note write edit",
                    "🗑️": "trash delete remove",
                    "🔔": "bell notify alert",
                    "🌧️": "rain weather",
                    "☀️": "sun weather",
                    "❄️": "snow cold winter",
                    "🌈": "rainbow",
                    "🎂": "cake birthday",
                    "🎁": "gift present",
                    "🍕": "pizza food",
                    "☕": "coffee drink",
                    "🍺": "beer drink",
                    "🥂": "toast cheers drink",
                    "🚗": "car vehicle",
                    "✈️": "plane flight travel",
                    "🏠": "home house",
                    "🏢": "building office",
                    "🌍": "world earth global",
                    "🇧🇷": "brazil",
                    "🇺🇸": "united states usa",
                    "🇬🇧": "united kingdom uk england",
                    "🇪🇸": "spain",
                    "🇫🇷": "france",
                    "🇩🇪": "germany",
                    "🇯🇵": "japan",
                    "🇨🇳": "china",
                    "🇰🇷": "korea south",
                    "🇲🇽": "mexico",
                    "🇵🇹": "portugal",
                    "🇦🇷": "argentina",
                    "🇨🇴": "colombia",
                    "🇵🇪": "peru",
                    "🇺🇾": "uruguay",
                    "🇨🇱": "chile",
                };
                var label = labels[emoji] || "";
                return label.indexOf(q) !== -1;
            }

            function pickEmoji(emoji) {
                var input = document.getElementById("chatInput");
                if (input) {
                    var start = input.selectionStart || input.value.length;
                    var end = input.selectionEnd || input.value.length;
                    input.value =
                        input.value.slice(0, start) +
                        emoji +
                        input.value.slice(end);
                    input.focus();
                    input.selectionStart = input.selectionEnd = start + emoji.length;
                    input.dispatchEvent(new Event("input"));
                }
                rememberEmoji(emoji);
                var picker = document.getElementById("emojiPicker");
                if (picker) picker.style.display = "none";
            }
