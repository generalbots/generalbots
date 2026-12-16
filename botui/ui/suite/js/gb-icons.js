"use strict";

(function (window) {
  if (window.GBIcons) return;

  // Assistant reference glyphs from Phosphor Regular (@phosphor-icons/core 2.1.1).
  // MIT attribution: ../assistant/icons/LICENSE-phosphor.txt
  var PHOSPHOR = {
    "appearance": '<circle cx="128" cy="128" r="96" stroke="currentColor" stroke-width="16"/><path d="M128 32a96 96 0 0 1 0 192z" fill="currentColor"/>',
    "sidebar": '<rect x="32" y="40" width="192" height="176" rx="16" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="96" y1="40" x2="96" y2="216" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "plus": '<line x1="40" y1="128" x2="216" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="128" y1="40" x2="128" y2="216" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "magnifying-glass": '<circle cx="112" cy="112" r="80" fill="none" stroke="currentColor" stroke-width="16"/><line x1="168.57" y1="168.57" x2="224" y2="224" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "folder": '<path d="M216,72H131.31L104,44.69A15.86,15.86,0,0,0,92.69,40H40A16,16,0,0,0,24,56V200.62A15.4,15.4,0,0,0,39.38,216H216.89A15.13,15.13,0,0,0,232,200.89V88A16,16,0,0,0,216,72Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "gear": '<circle cx="128" cy="128" r="40" fill="none" stroke="currentColor" stroke-width="16"/><path d="M130.05,206.11c-1.34,0-2.69,0-4,0L117,183.89a62.08,62.08,0,0,1-20.67-12l-24.19,7.5c-2-3-3.92-6.22-5.67-9.48L85.29,150a62.28,62.28,0,0,1,0-23.92L66.47,106.11c1.75-3.26,3.65-6.43,5.67-9.48l24.19,7.5A62.08,62.08,0,0,1,117,92.11L126,69.89c1.34,0,2.69,0,4,0l9,22.22a62.08,62.08,0,0,1,20.67,12l24.19-7.5c2,3,3.92,6.22,5.67,9.48L170.71,126a62.28,62.28,0,0,1,0,23.92l18.82,19.9c-1.75,3.26-3.65,6.43-5.67,9.48l-24.19-7.5a62.08,62.08,0,0,1-20.67,12Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "sign-out": '<polyline points="174 86 216 128 174 170" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="104" y1="128" x2="216" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><path d="M104,216H48a8,8,0,0,1-8-8V48a8,8,0,0,1,8-8h56" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "user": '<circle cx="128" cy="96" r="64" fill="none" stroke="currentColor" stroke-width="16"/><path d="M32,216c19.37-33.47,54.55-56,96-56s76.63,22.53,96,56" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "minus": '<line x1="40" y1="128" x2="216" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "square": '<rect x="48" y="48" width="160" height="160" rx="8" fill="none" stroke="currentColor" stroke-width="16" stroke-linejoin="round"/>',
    "x": '<line x1="200" y1="56" x2="56" y2="200" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="200" y1="200" x2="56" y2="56" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "paperclip": '<path d="M67.25,132.33l88.77-88.77a48,48,0,0,1,67.88,67.88L115.57,219.77a32,32,0,0,1-45.25-45.26L166.54,78.29a16,16,0,0,1,22.63,22.62L100.4,189.68" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "paper-plane-right": '<path d="M221.42,123.67,56.53,35A8,8,0,0,0,45.24,47.17L76.81,128,45.24,208.83A8,8,0,0,0,56.53,221L221.42,132.33A8,8,0,0,0,221.42,123.67Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="76.81" y1="128" x2="136" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "stop-circle": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><rect x="96" y="96" width="64" height="64" rx="8" fill="none" stroke="currentColor" stroke-width="16"/>',
    "file": '<path d="M200,224H56a8,8,0,0,1-8-8V40a8,8,0,0,1,8-8h96l56,56V216A8,8,0,0,1,200,224Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><polyline points="152 32 152 88 208 88" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "image": '<rect x="32" y="48" width="192" height="160" rx="8" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><circle cx="100" cy="116" r="20" fill="none" stroke="currentColor" stroke-width="16"/><path d="M224,160.7l-46.34-46.35a8,8,0,0,0-11.32,0l-92,92" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "x-circle": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><line x1="160" y1="96" x2="96" y2="160" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="96" y1="96" x2="160" y2="160" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "copy": '<polyline points="216 184 216 40 72 40" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><rect x="40" y="72" width="144" height="144" rx="8" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "arrows-clockwise": '<polyline points="176 104 224 104 224 56" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M65.77,65.77a88,88,0,0,1,124.46,0L224,104" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><polyline points="80 152 32 152 32 200" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M190.23,190.23a88,88,0,0,1-124.46,0L32,152" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "caret-down": '<polyline points="208 96 128 176 48 96" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "caret-right": '<polyline points="96 48 176 128 96 208" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "caret-left": '<polyline points="160 208 80 128 160 48" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "brain": '<path d="M128,40V216" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><path d="M88,48a40,40,0,0,0-40,40v0a40,40,0,0,0,12.73,29.27" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M168,48a40,40,0,0,1,40,40v0a40,40,0,0,1-12.73,29.27" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M60.73,117.27A40,40,0,0,0,40,148v8a40,40,0,0,0,40,40h8" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M195.27,117.27A40,40,0,0,1,216,148v8a40,40,0,0,1-40,40h-8" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "shield-check": '<path d="M40,114.79V56a8,8,0,0,1,8-8H208a8,8,0,0,1,8,8v58.77c0,84.18-71.31,112.07-84.56,116.44a7.54,7.54,0,0,1-4.88,0C113.31,226.86,40,199,40,114.79Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><polyline points="88 136 112 160 168 104" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "warning-circle": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><line x1="128" y1="80" x2="128" y2="136" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><circle cx="128" cy="172" r="12" fill="currentColor"/>',
    "info": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><polyline points="112 176 128 176 128 120 112 120" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><circle cx="124" cy="84" r="12" fill="currentColor"/>',
    "check-circle": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><polyline points="88 136 112 160 168 104" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "spinner": '<line x1="128" y1="32" x2="128" y2="64" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="195.88" y1="60.12" x2="173.25" y2="82.75" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="224" y1="128" x2="192" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="195.88" y1="195.88" x2="173.25" y2="173.25" stroke="currentColor" stroke-width="16" stroke-linecap="round" opacity=".5"/><line x1="128" y1="224" x2="128" y2="192" stroke="currentColor" stroke-width="16" stroke-linecap="round" opacity=".4"/><line x1="60.12" y1="195.88" x2="82.75" y2="173.25" stroke="currentColor" stroke-width="16" stroke-linecap="round" opacity=".3"/><line x1="32" y1="128" x2="64" y2="128" stroke="currentColor" stroke-width="16" stroke-linecap="round" opacity=".2"/><line x1="60.12" y1="60.12" x2="82.75" y2="82.75" stroke="currentColor" stroke-width="16" stroke-linecap="round" opacity=".1"/>',
    "clock": '<circle cx="128" cy="128" r="96" fill="none" stroke="currentColor" stroke-width="16"/><polyline points="128 72 128 128 184 128" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "terminal": '<polyline points="80 96 120 128 80 160" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="136" y1="160" x2="176" y2="160" stroke="currentColor" stroke-width="16" stroke-linecap="round"/>',
    "folder-open": '<path d="M228.24,144H69.76a8,8,0,0,1-7.64-5.63L32,40H200a8,8,0,0,1,7.64,5.63l28.6,92.74A8,8,0,0,1,228.24,144Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M32,40V208a8,8,0,0,0,8,8H208" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "shield": '<path d="M40,114.79V56a8,8,0,0,1,8-8H208a8,8,0,0,1,8,8v58.77c0,84.18-71.31,112.07-84.56,116.44a7.54,7.54,0,0,1-4.88,0C113.31,226.86,40,199,40,114.79Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "warning": '<path d="M114.15,39.87,26.17,181.6A16,16,0,0,0,40,204H216a16,16,0,0,0,13.85-22.4L141.85,39.87A16,16,0,0,0,114.15,39.87Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="128" y1="112" x2="128" y2="144" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><circle cx="128" cy="176" r="12" fill="currentColor"/>',
    "eye": '<path d="M128,56C48,56,16,128,16,128s32,72,112,72,112-72,112-72S208,56,128,56Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><circle cx="128" cy="128" r="40" fill="none" stroke="currentColor" stroke-width="16"/>',
    "download": '<line x1="128" y1="24" x2="128" y2="168" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><polyline points="80 120 128 168 176 120" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M224,176v32a8,8,0,0,1-8,8H40a8,8,0,0,1-8-8V176" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "trash": '<line x1="216" y1="56" x2="40" y2="56" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="104" y1="104" x2="104" y2="168" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><line x1="152" y1="104" x2="152" y2="168" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><path d="M200,56V208a8,8,0,0,1-8,8H64a8,8,0,0,1-8-8V56" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M168,56V40a16,16,0,0,0-16-16H104A16,16,0,0,0,88,40V56" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "arrow-square-out": '<polyline points="184 104 184 40 120 40" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><line x1="120" y1="136" x2="184" y2="40" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><path d="M160,136v72a8,8,0,0,1-8,8H48a8,8,0,0,1-8-8V104A8,8,0,0,1,48,96h72" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "chat-circle": '<path d="M128,24A104,104,0,0,0,36.18,176.88L24.83,210.93a8,8,0,0,0,10.24,10.24l34.05-11.35A104,104,0,1,0,128,24Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "bookmark": '<path d="M184,224l-56-40L72,224V48a8,8,0,0,1,8-8h96a8,8,0,0,1,8,8Z" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
    "pencil": '<line x1="96" y1="216" x2="216" y2="216" stroke="currentColor" stroke-width="16" stroke-linecap="round"/><path d="M188,56l12,12" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/><path d="M68,188,192.3,63.7a16,16,0,0,1,22.6,0h0a16,16,0,0,1,0,22.6L90.58,210.62A16,16,0,0,1,79.26,216H48V184.74A16,16,0,0,1,52.69,173.4" fill="none" stroke="currentColor" stroke-width="16" stroke-linecap="round" stroke-linejoin="round"/>',
  };

  // Suite artwork authored on a 24-unit grid. render() normalizes its stroke
  // to the reference optical weight. Shared semantics use the reference glyph.
  var SUITE = {
    "users": '<path d="M17 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9.5" cy="7" r="3.5"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
    "history": '<path d="M3 12a9 9 0 1 0 3-6.7"/><polyline points="3 3 3 7 7 7"/><polyline points="12 8 12 13 15.5 15"/>',
    "message": '<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/><line x1="8" y1="9" x2="16" y2="9"/><line x1="8" y1="13" x2="13" y2="13"/>',
    "mic": '<rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/><line x1="12" y1="17.5" x2="12" y2="21"/>',
    "film": '<rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><line x1="8" y1="4.5" x2="8" y2="19.5"/><line x1="16" y1="4.5" x2="16" y2="19.5"/><line x1="2.5" y1="9.5" x2="21.5" y2="9.5"/><line x1="2.5" y1="14.5" x2="21.5" y2="14.5"/>',
    "music": '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
    "files": '<path d="M15 2H8a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V6z"/><polyline points="15 2 15 6 20 6"/><path d="M4 8v12a2 2 0 0 0 2 2h9"/>',
    "save": '<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/>',
    "upload": '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/><line x1="12" y1="3" x2="12" y2="15"/>',
    "eye-off": '<path d="M17.9 17.9A10.4 10.4 0 0 1 12 19.5C5.5 19.5 1.5 12 1.5 12a19 19 0 0 1 5.1-5.6"/><path d="M9.9 4.7A10.4 10.4 0 0 1 12 4.5c6.5 0 10.5 7.5 10.5 7.5a19 19 0 0 1-2.3 3.3"/><line x1="2" y1="2" x2="22" y2="22"/>',
    "lock": '<rect x="4" y="10" width="16" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>',
    "unlock": '<rect x="4" y="10" width="16" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 7.6-1.7"/>',
    "wand": '<path d="M4 20l10-10"/><path d="M14 4l1 2 2 1-2 1-1 2-1-2-2-1 2-1z"/><path d="M19 11l.7 1.4 1.4.7-1.4.7-.7 1.4-.7-1.4-1.4-.7 1.4-.7z"/>',
    "brush": '<path d="M9.5 14.5l-4 4a2.1 2.1 0 0 0 3 3l4-4"/><path d="M14 10l6.5-6.5a2.1 2.1 0 0 0-3-3L11 7"/>',
    "eraser": '<path d="M7 21h10"/><path d="M4.5 16.5l7-7a2 2 0 0 1 2.8 0l3.2 3.2a2 2 0 0 1 0 2.8l-4.5 4.5H8z"/>',
    "note": '<rect x="4" y="3" width="16" height="18" rx="2"/><line x1="8" y1="8" x2="16" y2="8"/><line x1="8" y1="12" x2="16" y2="12"/><line x1="8" y1="16" x2="13" y2="16"/>',
    "book": '<path d="M4 4.5A2.5 2.5 0 0 1 6.5 2H20v17H6.5A2.5 2.5 0 0 0 4 21.5z"/><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/>',
    "square-filled": '<rect x="4" y="4" width="16" height="16" rx="2" fill="currentColor" stroke="none"/>',
    "circle": '<circle cx="12" cy="12" r="8"/>',
    "dot": '<circle cx="12" cy="12" r="5" fill="currentColor" stroke="none"/>',
    "ban": '<circle cx="12" cy="12" r="9"/><line x1="6" y1="6" x2="18" y2="18"/>',
    "volume": '<polygon points="11 5 6 9 3 9 3 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.5 5.5a9 9 0 0 1 0 13"/>',
    "volume-off": '<polygon points="11 5 6 9 3 9 3 15 6 15 11 19 11 5"/><line x1="16" y1="9" x2="22" y2="15"/><line x1="22" y1="9" x2="16" y2="15"/>',
    "calendar": '<rect x="3" y="4.5" width="18" height="16.5" rx="2.5"/><line x1="3" y1="9.5" x2="21" y2="9.5"/><line x1="8" y1="2.5" x2="8" y2="6"/><line x1="16" y1="2.5" x2="16" y2="6"/>',
    "robot": '<rect x="4" y="8" width="16" height="11" rx="3"/><line x1="12" y1="3" x2="12" y2="8"/><circle cx="9" cy="13.5" r="1.2" fill="currentColor" stroke="none"/><circle cx="15" cy="13.5" r="1.2" fill="currentColor" stroke="none"/><line x1="9" y1="16.5" x2="15" y2="16.5"/>',
    "check": '<polyline points="4 12.5 9.5 18 20 6"/>',
    "check-square": '<rect x="3.5" y="3.5" width="17" height="17" rx="3"/><polyline points="7.5 12.5 10.5 15.5 16.5 9"/>',
    "clipboard": '<rect x="6" y="4" width="12" height="17" rx="2"/><path d="M9 4V3a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1"/><line x1="9.5" y1="10" x2="14.5" y2="10"/><line x1="9.5" y1="14" x2="14.5" y2="14"/>',
    "bolt": '<polygon points="13 2 5 13.5 11 13.5 10 22 19 10 13 10 13 2"/>',
    "chart": '<line x1="3" y1="21" x2="21" y2="21"/><rect x="5" y="12" width="3.5" height="6"/><rect x="10.5" y="7" width="3.5" height="11"/><rect x="16" y="3.5" width="3.5" height="14.5"/>',
    "chart-pie": '<path d="M12 3a9 9 0 1 0 9 9h-9z"/><path d="M14 3.2A9 9 0 0 1 20.8 10H14z"/>',
    "trend-up": '<polyline points="3 17 9.5 10.5 13.5 14.5 21 7"/><polyline points="15.5 7 21 7 21 12.5"/>',
    "trend-down": '<polyline points="3 7 9.5 13.5 13.5 9.5 21 17"/><polyline points="15.5 17 21 17 21 11.5"/>',
    "ruler": '<rect x="2" y="8" width="20" height="8" rx="1.5" transform="rotate(-45 12 12)"/><line x1="9" y1="8" x2="9" y2="11"/><line x1="13" y1="8" x2="13" y2="11"/>',
    "palette": '<path d="M12 3a9 9 0 1 0 0 18c1.4 0 1.7-1.2 1.7-2 0-1.6 1-2 2.3-2H19a3 3 0 0 0 3-3.2A9 9 0 0 0 12 3z"/><circle cx="8" cy="9.5" r="1.1" fill="currentColor" stroke="none"/><circle cx="12" cy="7.5" r="1.1" fill="currentColor" stroke="none"/><circle cx="16" cy="9.5" r="1.1" fill="currentColor" stroke="none"/>',
    "link": '<path d="M10 13.5a4 4 0 0 0 5.7 0l3.3-3.3a4 4 0 0 0-5.7-5.7L11.8 6"/><path d="M14 10.5a4 4 0 0 0-5.7 0L5 13.8a4 4 0 0 0 5.7 5.7l1.5-1.5"/>',
    "hash": '<line x1="5" y1="9" x2="20" y2="9"/><line x1="4" y1="15" x2="19" y2="15"/><line x1="10" y1="3.5" x2="8.5" y2="20.5"/><line x1="16" y1="3.5" x2="14.5" y2="20.5"/>',
    "sparkle": '<path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/><path d="M18.5 15.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z"/>',
    "globe": '<circle cx="12" cy="12" r="9"/><line x1="3" y1="12" x2="21" y2="12"/><path d="M12 3a14 14 0 0 1 0 18 14 14 0 0 1 0-18z"/>',
    "bulb": '<path d="M9 18h6"/><path d="M10 21h4"/><path d="M12 3a6 6 0 0 0-3.5 10.9V16h7v-2.1A6 6 0 0 0 12 3z"/>',
    "trophy": '<path d="M7 4h10v5a5 5 0 0 1-10 0z"/><path d="M7 5.5H4.5a2.5 2.5 0 0 0 2.5 4"/><path d="M17 5.5h2.5a2.5 2.5 0 0 1-2.5 4"/><line x1="12" y1="14" x2="12" y2="18"/><path d="M8.5 21h7l-.7-3H9.2z"/>',
    "help": '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.2a2.6 2.6 0 0 1 5 .9c0 1.7-2.5 2-2.5 3.6"/><line x1="12" y1="17.2" x2="12" y2="17.2"/>',
    "gamepad": '<rect x="2" y="7" width="20" height="11" rx="4.5"/><line x1="7.5" y1="10.5" x2="7.5" y2="14.5"/><line x1="5.5" y1="12.5" x2="9.5" y2="12.5"/><circle cx="16" cy="11.5" r="1.1" fill="currentColor" stroke="none"/><circle cx="18.5" cy="14" r="1.1" fill="currentColor" stroke="none"/>',
    "mail": '<rect x="2.5" y="5" width="19" height="14" rx="2.5"/><polyline points="3 6.5 12 13 21 6.5"/>',
    "camera": '<path d="M3 8.5A2.5 2.5 0 0 1 5.5 6h1.8l1.3-2h6.8l1.3 2h1.8A2.5 2.5 0 0 1 21 8.5v9A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5z"/><circle cx="12" cy="13" r="3.5"/>',
    "rocket": '<path d="M12 3c3.5 2 5.5 5.5 5.5 10l-2.5 3h-6l-2.5-3C6.5 8.5 8.5 5 12 3z"/><circle cx="12" cy="10" r="1.8"/><path d="M9 16l-2 4 3.5-1.5"/><path d="M15 16l2 4-3.5-1.5"/>',
    "undo": '<polyline points="8 5 3 10 8 15"/><path d="M3 10h9a6 6 0 0 1 6 6v3"/>',
    "redo": '<polyline points="16 5 21 10 16 15"/><path d="M21 10h-9a6 6 0 0 0-6 6v3"/>',
    "rotate": '<path d="M3 12a9 9 0 1 1 2.6 6.4"/><polyline points="3 18 3 13 8 13"/>',
    "arrow-left": '<line x1="20" y1="12" x2="4" y2="12"/><polyline points="10 6 4 12 10 18"/>',
    "arrow-right": '<line x1="4" y1="12" x2="20" y2="12"/><polyline points="14 6 20 12 14 18"/>',
    "arrow-up": '<line x1="12" y1="20" x2="12" y2="4"/><polyline points="6 10 12 4 18 10"/>',
    "arrow-down": '<line x1="12" y1="4" x2="12" y2="20"/><polyline points="6 14 12 20 18 14"/>',
    "arrow-up-right": '<line x1="6" y1="18" x2="18" y2="6"/><polyline points="9 6 18 6 18 15"/>',
    "chevron-up": '<polyline points="5 15 12 8 19 15"/>',
    "fullscreen": '<polyline points="4 9 4 4 9 4"/><polyline points="15 4 20 4 20 9"/><polyline points="20 15 20 20 15 20"/><polyline points="9 20 4 20 4 15"/>',
    "zoom-in": '<circle cx="10.5" cy="10.5" r="6.5"/><line x1="15.5" y1="15.5" x2="21" y2="21"/><line x1="7.5" y1="10.5" x2="13.5" y2="10.5"/><line x1="10.5" y1="7.5" x2="10.5" y2="13.5"/>',
    "zoom-out": '<circle cx="10.5" cy="10.5" r="6.5"/><line x1="15.5" y1="15.5" x2="21" y2="21"/><line x1="7.5" y1="10.5" x2="13.5" y2="10.5"/>',
    "skip-back": '<line x1="4" y1="5" x2="4" y2="19"/><polyline points="20 5 10 12 20 19"/>',
    "skip-forward": '<line x1="20" y1="5" x2="20" y2="19"/><polyline points="4 5 14 12 4 19"/>',
    "wrap": '<line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="11" x2="14" y2="11"/><path d="M14 11a3.5 3.5 0 0 1 0 7h-5"/><polyline points="11 15 8 18 11 21"/><line x1="3" y1="18" x2="5.5" y2="18"/>',
    "bell": '<path d="M6 9a6 6 0 0 1 12 0c0 3 .8 4.5 1.7 5.5H4.3C5.2 13.5 6 12 6 9z"/><path d="M9.5 18a2.5 2.5 0 0 0 5 0"/>',
    "megaphone": '<path d="M3 10v4a1.5 1.5 0 0 0 1.5 1.5H6l9 4.5V4.5L6 9H4.5A1.5 1.5 0 0 0 3 10.5z"/><path d="M19 9a4 4 0 0 1 0 6"/><path d="M7 16l1 4.5"/>',
    "pin": '<path d="M9 3h6l-1 6 3 3v2H7v-2l3-3z"/><line x1="12" y1="14" x2="12" y2="21"/>',
    "star": '<polygon points="12 3.5 14.6 9 20.5 9.7 16 13.9 17.2 19.8 12 16.8 6.8 19.8 8 13.9 3.5 9.7 9.4 9"/>',
    "star-off": '<polygon points="12 3.5 14.6 9 20.5 9.7 16 13.9 17.2 19.8 12 16.8 6.8 19.8 8 13.9 3.5 9.7 9.4 9"/><line x1="3" y1="3" x2="21" y2="21"/>',
    "layout": '<rect x="3" y="3.5" width="18" height="17" rx="2.5"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="9" y1="9" x2="9" y2="20.5"/>',
    "grid": '<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>',
    "dollar": '<line x1="12" y1="2.5" x2="12" y2="21.5"/><path d="M16.5 6.5H10a3 3 0 0 0 0 6h4a3 3 0 0 1 0 6H7"/>',
    "coins": '<ellipse cx="9" cy="6" rx="5.5" ry="2.5"/><path d="M3.5 6v4c0 1.4 2.5 2.5 5.5 2.5s5.5-1.1 5.5-2.5V6"/><path d="M3.5 10v4c0 1.4 2.5 2.5 5.5 2.5"/><ellipse cx="16.5" cy="13" rx="4.5" ry="2.2"/><path d="M12 13v5c0 1.2 2 2.2 4.5 2.2s4.5-1 4.5-2.2v-5"/>',
    "timer": '<circle cx="12" cy="13.5" r="7.5"/><line x1="12" y1="13.5" x2="12" y2="9.5"/><line x1="9" y1="2.5" x2="15" y2="2.5"/><line x1="12" y1="2.5" x2="12" y2="5"/>',
    "play": '<polygon points="7 4.5 19.5 12 7 19.5 7 4.5"/>',
    "stop": '<rect x="6" y="6" width="12" height="12" rx="2"/>',
    "pause": '<line x1="9" y1="5" x2="9" y2="19"/><line x1="15" y1="5" x2="15" y2="19"/>',
    "repeat": '<polyline points="17 2.5 20.5 6 17 9.5"/><path d="M3.5 11V9a3 3 0 0 1 3-3h14"/><polyline points="7 21.5 3.5 18 7 14.5"/><path d="M20.5 13v2a3 3 0 0 1-3 3h-14"/>',
    "ticket": '<path d="M3 8.5A2.5 2.5 0 0 1 5.5 6h13A2.5 2.5 0 0 1 21 8.5v2a2.5 2.5 0 0 0 0 5v2a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-2a2.5 2.5 0 0 0 0-5z"/><line x1="12" y1="8" x2="12" y2="10"/><line x1="12" y1="13" x2="12" y2="15"/>',
    "building": '<rect x="4" y="3" width="10" height="18" rx="1.5"/><path d="M14 8h5a1.5 1.5 0 0 1 1.5 1.5V21"/><line x1="7.5" y1="7" x2="10.5" y2="7"/><line x1="7.5" y1="11" x2="10.5" y2="11"/><line x1="7.5" y1="15" x2="10.5" y2="15"/><line x1="2.5" y1="21" x2="21.5" y2="21"/>',
    "truck": '<path d="M2.5 6.5h10.5v10H2.5z"/><path d="M13 10h4l3.5 3.5v3H13z"/><circle cx="7" cy="18.5" r="2"/><circle cx="17" cy="18.5" r="2"/>',
    "microscope": '<path d="M9 5.5a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0z"/><path d="M12 13.5v3"/><path d="M5 21h14"/><path d="M8 21a5 5 0 0 1 9-3"/>',
    "target": '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4.5"/><circle cx="12" cy="12" r="1" fill="currentColor" stroke="none"/>',
    "sitemap": '<rect x="9" y="2.5" width="6" height="4.5" rx="1.5"/><rect x="2.5" y="16.5" width="6" height="4.5" rx="1.5"/><rect x="15.5" y="16.5" width="6" height="4.5" rx="1.5"/><path d="M12 7v5M5.5 16.5V12h13v4.5"/>',
    "database": '<ellipse cx="12" cy="5.5" rx="8" ry="3"/><path d="M4 5.5v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/><path d="M4 11.5v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>',
    "git": '<circle cx="6.5" cy="6" r="2.5"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="17.5" cy="9" r="2.5"/><path d="M6.5 8.5v7"/><path d="M17.5 11.5c0 3.5-4.5 3.2-6.5 4.5"/>',
    "atom": '<circle cx="12" cy="12" r="1.8" fill="currentColor" stroke="none"/><ellipse cx="12" cy="12" rx="9.5" ry="4.2"/><ellipse cx="12" cy="12" rx="9.5" ry="4.2" transform="rotate(60 12 12)"/><ellipse cx="12" cy="12" rx="9.5" ry="4.2" transform="rotate(-60 12 12)"/>',
    "key": '<circle cx="8" cy="15.5" r="4.5"/><path d="M11.4 12.1 20 3.5"/><path d="M16.8 6.7l2.6 2.6"/><path d="M14.8 8.7l2.2 2.2"/>',
    "droplet": '<path d="M12 3.5s6 6.2 6 10a6 6 0 0 1-12 0c0-3.8 6-10 6-10z"/>',
    "wind": '<path d="M3 8h9a3 3 0 1 0-3-3"/><path d="M3 12h13a3 3 0 1 1-3 3"/><path d="M3 16h7a2.5 2.5 0 1 1-2.5 2.5"/>',
    "cloud": '<path d="M7 18.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 9.4 4.5 4.5 0 0 0 7 18.5z"/>',
    "rain": '<path d="M7 15.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 6.4 4.5 4.5 0 0 0 7 15.5z"/><line x1="8" y1="18.5" x2="7" y2="21.5"/><line x1="12" y1="18.5" x2="11" y2="21.5"/><line x1="16" y1="18.5" x2="15" y2="21.5"/>',
    "snow": '<line x1="12" y1="3" x2="12" y2="21"/><line x1="4.2" y1="7.5" x2="19.8" y2="16.5"/><line x1="19.8" y1="7.5" x2="4.2" y2="16.5"/>',
    "storm": '<path d="M7 14.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 5.4 4.5 4.5 0 0 0 7 14.5z"/><polyline points="13 15 10 19 13 19 10.5 22.5"/>',
    "package": '<path d="M12 2.5l9 4.5v10l-9 4.5-9-4.5V7z"/><polyline points="3 7 12 11.5 21 7"/><line x1="12" y1="11.5" x2="12" y2="21.5"/>',
    "card": '<rect x="2.5" y="5" width="19" height="14" rx="2.5"/><line x1="2.5" y1="10" x2="21.5" y2="10"/><line x1="6" y1="14.5" x2="10" y2="14.5"/>',
    "receipt": '<path d="M5 2.5h14v19l-3-2-2 2-2-2-2 2-2-2-3 2z"/><line x1="8" y1="7" x2="16" y2="7"/><line x1="8" y1="11" x2="16" y2="11"/><line x1="8" y1="15" x2="13" y2="15"/>',
    "inbox": '<path d="M3 13.5 5.5 4h13L21 13.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><path d="M3 13.5h5l1 2.5h6l1-2.5h5"/>',
    "crane": '<path d="M4 21V4h13"/><path d="M4 8h8"/><path d="M13 4v5"/><rect x="11.5" y="9" width="3" height="4" rx="0.5"/><path d="M2.5 21h9"/>',
    "cursor": '<path d="M5.5 3.5l13.5 8-6.2 1.4L9.8 20z"/>',
    "line": '<line x1="5" y1="19" x2="19" y2="5"/>',
    "flip-h": '<line x1="12" y1="3" x2="12" y2="21"/><path d="M9 7.5L4.5 12 9 16.5z"/><path d="M15 7.5L19.5 12 15 16.5z"/>',
    "flip-v": '<line x1="3" y1="12" x2="21" y2="12"/><path d="M7.5 9L12 4.5 16.5 9z"/><path d="M7.5 15L12 19.5 16.5 15z"/>',
    "monitor": '<rect x="2.5" y="4" width="19" height="12.5" rx="2"/><line x1="8" y1="20.5" x2="16" y2="20.5"/><line x1="12" y1="16.5" x2="12" y2="20.5"/>',
    "device": '<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><line x1="10.5" y1="18.5" x2="13.5" y2="18.5"/>',
    "sort": '<line x1="4" y1="8" x2="20" y2="8"/><line x1="7" y1="12" x2="17" y2="12"/><line x1="10" y1="16" x2="14" y2="16"/>',
    "flame": '<path d="M12 21c3.9 0 6.5-2.6 6.5-6 0-4.5-4.5-6.5-4.5-11-3 1.5-5 4.5-5 7 0 1.4.5 2.3 1 3-1.6-.3-2.5-1.8-2.5-3.5-1.3 1.7-2 3.5-2 5.5 0 3.4 2.6 6 6.5 6z"/>',
    "sun": '<circle cx="12" cy="12" r="4"/><line x1="12" y1="2.5" x2="12" y2="5"/><line x1="12" y1="19" x2="12" y2="21.5"/><line x1="2.5" y1="12" x2="5" y2="12"/><line x1="19" y1="12" x2="21.5" y2="12"/><line x1="5.3" y1="5.3" x2="7" y2="7"/><line x1="17" y1="17" x2="18.7" y2="18.7"/><line x1="18.7" y1="5.3" x2="17" y2="7"/><line x1="7" y1="17" x2="5.3" y2="18.7"/>',
    "moon": '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/>',
    "power": '<path d="M12 3v8"/><path d="M6.3 6.3a8 8 0 1 0 11.4 0"/>',
    "window-restore": '<rect x="3" y="4" width="18" height="16" rx="2"/><rect x="7" y="8" width="10" height="8" rx="1"/>',
    "fullscreen-exit": '<path d="M4 9h5V4m11 5h-5V4M4 15h5v5m11-5h-5v5"/>',
    "code": '<path d="m8 6-6 6 6 6m8-12 6 6-6 6"/>',
    "pulse": '<path d="M2 12h4l3-8 5 16 3-8h5"/>',
    "translate": '<path d="M3 5h12M9 3v2m4 0c-1 6-4 9-10 12m2-8c2 4 4 6 8 8m0 4 4-10 4 10m-7-3h6"/>',
  };

  var ALIASES = {
    "chat": "chat-circle",
    "folderOpen": "folder-open",
    "settings": "gear",
    "close": "x",
    "alert": "warning",
    "refresh": "arrows-clockwise",
    "search": "magnifying-glass",
    "chevronDown": "caret-down",
    "chevronRight": "caret-right",
    "chevronLeft": "caret-left",
    "logOut": "sign-out",
    "eyeOff": "eye-off",
    "squareFilled": "square-filled",
    "volumeOff": "volume-off",
    "checkSquare": "check-square",
    "chartPie": "chart-pie",
    "trendUp": "trend-up",
    "trendDown": "trend-down",
    "arrowLeft": "arrow-left",
    "arrowRight": "arrow-right",
    "arrowUp": "arrow-up",
    "arrowDown": "arrow-down",
    "arrowUpRight": "arrow-up-right",
    "chevronUp": "chevron-up",
    "zoomIn": "zoom-in",
    "zoomOut": "zoom-out",
    "skipBack": "skip-back",
    "skipForward": "skip-forward",
    "starOff": "star-off",
    "flipH": "flip-h",
    "flipV": "flip-v",
    "windowRestore": "window-restore",
  };

  var COMMANDS = {
    "search": "magnifying-glass",
    "create": "plus",
    "app-actions": "gear",
    "open-chat": "chat-circle",
    "minimize": "minus",
    "close": "x",
    "fullscreen": "fullscreen",
    "exit-fullscreen": "fullscreen-exit",
    "ai-suggestion": "sparkle",
    "human-edit": "pencil",
    "generation-pending": "spinner",
    "apply": "check",
    "undo": "undo",
    "probe-environment": "magnifying-glass",
    "preview-app": "globe",
    "promote-release": "upload",
    "deploy-pipeline": "rocket",
    "agent-permissions": "robot",
  };

  var APPS = {
    "settings": "gear",
    "about": "info",
    "vibe": "code",
    "xrm": "users",
    "campaigns": "megaphone",
    "events": "pulse",
    "approvals": "check-square",
    "analytics": "chart",
    "attendant": "message",
    "lists": "clipboard",
    "tasks": "check-square",
    "automations": "bolt",
    "chat": "chat-circle",
    "terminal": "terminal",
    "preview": "eye",
    "memory": "brain",
    "drive": "folder",
    "editor": "code",
    "designer": "palette",
    "browser": "globe",
    "canvas": "image",
    "database": "database",
    "desktop": "monitor",
    "player": "play",
    "mail": "mail",
    "meet": "camera",
    "docs": "file",
    "slides": "monitor",
    "paper": "note",
    "plan": "layout",
    "goals": "target",
    "project": "sitemap",
    "calendar": "calendar",
    "billing": "receipt",
    "products": "package",
    "research": "magnifying-glass",
    "people": "users",
    "tickets": "ticket",
    "social": "message",
    "tax": "receipt",
    "video": "film",
    "jukebox": "music",
    "vision": "eye",
    "fraud": "shield-check",
    "integrations": "link",
    "vault": "lock",
    "plugins": "atom",
    "hr": "users",
    "banking": "building",
    "pos": "card",
    "retail": "package",
    "handoff": "arrow-right",
    "kyc": "shield-check",
    "clock": "clock",
    "timeclock": "history",
    "o365": "files",
    "learn": "book",
    "minutes": "mic",
    "sheet": "grid",
    "calculator": "hash",
    "notepad": "pencil",
    "store": "package",
    "notes": "note",
    "translation": "translate",
    "migration": "arrow-right",
    "photos": "image",
    "timer": "timer",
    "weather": "cloud",
    "recycle": "trash",
    "workspace": "layout",
    "monitoring": "pulse",
  };

  function own(map, key) {
    return Object.prototype.hasOwnProperty.call(map, key) ? map[key] : undefined;
  }

  function render(name, size, cls) {
    var glyph = own(ALIASES, name) || name;
    var body = own(PHOSPHOR, glyph);
    var suite = own(SUITE, glyph);
    var missing = !body && !suite;
    if (suite) {
      body = '<g transform="scale(10.666666667)" stroke="currentColor" stroke-width="1.5" ' +
        'stroke-linecap="round" stroke-linejoin="round">' + suite + '</g>';
    }
    var px = Number(size) > 0 && Number.isFinite(Number(size)) ? Number(size) : 16;
    var classes = String(cls || "").replace(/[^a-zA-Z0-9_ -]/g, "");
    return '<svg class="gb-icon' + (classes ? " " + classes : "") + '" viewBox="0 0 256 256" width="' +
      px + '" height="' + px + '" fill="none" aria-hidden="true" focusable="false"' +
      (missing ? ' data-icon-missing=""' : '') + '>' + (body || PHOSPHOR["warning-circle"]) + '</svg>';
  }

  function command(id, size, cls) {
    return render(own(COMMANDS, id), size, cls);
  }

  function app(id, size) {
    // Published apps can supply new IDs at runtime. They share the app tile.
    return render(own(APPS, id) || "layout", size);
  }

  var slot = "[data-icon]:not([data-icon-ready]), [data-command-icon]:not([data-icon-ready])";

  function hydrate(root) {
    var scope = root && root.querySelectorAll ? root : document;
    var nodes = scope.querySelectorAll(slot);
    for (var i = 0; i < nodes.length; i++) {
      var el = nodes[i];
      var name = el.getAttribute("data-icon");
      var size = parseInt(el.getAttribute("data-icon-size"), 10) || 16;
      var commandId = el.getAttribute("data-command-icon");
      var markup = commandId === null ? render(name, size) : command(commandId, size);
      el.innerHTML = markup;
      el.setAttribute("data-icon-ready", "");
      if (!el.hasAttribute("aria-hidden")) el.setAttribute("aria-hidden", "true");
    }
  }

  var pending = false;
  function schedule() {
    if (pending) return;
    pending = true;
    var run = function () { pending = false; hydrate(document); };
    if (window.requestAnimationFrame) window.requestAnimationFrame(run);
    else window.setTimeout(run, 16);
  }

  function worthHydrating(records) {
    for (var i = 0; i < records.length; i++) {
      var added = records[i].addedNodes;
      for (var j = 0; j < added.length; j++) {
        var node = added[j];
        if (!node || node.nodeType !== 1 || !node.querySelector) continue;
        if (node.matches(slot)) return true;
        if (node.querySelector(slot)) return true;
      }
    }
    return false;
  }

  function boot() {
    hydrate(document);
    if (window.MutationObserver && document.body) {
      new MutationObserver(function (records) {
        if (worthHydrating(records)) schedule();
      }).observe(document.body, { childList: true, subtree: true });
    }
    document.addEventListener("htmx:afterSettle", schedule);
  }

  var glyphs = Object.keys(PHOSPHOR).concat(Object.keys(SUITE));
  var names = glyphs.concat(Object.keys(ALIASES));
  window.GBIcon = render;
  window.GBIcons = {
    html: render,
    command: command,
    app: app,
    hydrate: hydrate,
    glyphs: Object.freeze(glyphs),
    commands: Object.freeze(Object.keys(COMMANDS)),
    appIds: Object.freeze(Object.keys(APPS)),
    names: names,
    available: names.slice(),
  };

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();
})(window);
