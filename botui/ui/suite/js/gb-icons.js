/* GBIcons — one small, themeable SVG icon set for the whole suite (#1978, #3167).
 *
 * Every control icon in the suite comes from here. No emoji, no raster, no
 * icon font, no CDN sprite: each path is inline, `stroke="currentColor"`,
 * `fill="none"`, `viewBox 0 0 24 24`, `stroke-width 1.8` and `aria-hidden`, so
 * the icon follows `--id-accent` and the active theme for free.
 *
 * Three ways to use it, one source of paths:
 *
 *   GBIcons.html("trash")                 → '<svg …>…</svg>' (JS-built controls)
 *   GBIcons.html("trash", 18)             → same icon at 18 px
 *   <span data-icon="trash"></span>        → static HTML, hydrated by this file
 *   GBIcons.available                     → ['trash', 'volume', …]
 *
 * `hydrate()` turns every `[data-icon]` placeholder into the shared geometry,
 * so static fragments never paste a private copy of a path. Optional
 * `data-icon-size="18"` sets the pixel size (default 16).
 */
"use strict";

(function (window) {
  var PATHS = {
    users:
      '<path d="M17 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9.5" cy="7" r="3.5"/>' +
      '<path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M4 21v-1a6 6 0 0 1 6-6h4a6 6 0 0 1 6 6v1"/>',
    clock: '<circle cx="12" cy="12" r="9"/><polyline points="12 7 12 12 15.5 14"/>',
    history:
      '<path d="M3 12a9 9 0 1 0 3-6.7"/><polyline points="3 3 3 7 7 7"/>' +
      '<polyline points="12 8 12 13 15.5 15"/>',
    chat: '<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>',
    message:
      '<path d="M21 15a2 2 0 0 1-2 2H8l-5 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/>' +
      '<line x1="8" y1="9" x2="16" y2="9"/><line x1="8" y1="13" x2="13" y2="13"/>',
    mic:
      '<rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/>' +
      '<line x1="12" y1="17.5" x2="12" y2="21"/>',
    film:
      '<rect x="2.5" y="4.5" width="19" height="15" rx="2.5"/><line x1="8" y1="4.5" x2="8" y2="19.5"/>' +
      '<line x1="16" y1="4.5" x2="16" y2="19.5"/><line x1="2.5" y1="9.5" x2="21.5" y2="9.5"/>' +
      '<line x1="2.5" y1="14.5" x2="21.5" y2="14.5"/>',
    music:
      '<path d="M9 18V6l10-2v12"/><circle cx="6.5" cy="18" r="2.5"/><circle cx="16.5" cy="16" r="2.5"/>',
    file:
      '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/>' +
      '<polyline points="14 3 14 8 19 8"/><line x1="9" y1="13" x2="15" y2="13"/>' +
      '<line x1="9" y1="17" x2="13" y2="17"/>',
    files:
      '<path d="M15 2H8a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V6z"/>' +
      '<polyline points="15 2 15 6 20 6"/><path d="M4 8v12a2 2 0 0 0 2 2h9"/>',
    folder:
      '<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    folderOpen:
      '<path d="M3 8a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v1"/>' +
      '<path d="M3 8v10a2 2 0 0 0 2 2h12a2 2 0 0 0 2-1.7l1-5A1.5 1.5 0 0 0 18.5 11H6a2 2 0 0 0-2 1.6z"/>',
    image:
      '<rect x="3" y="3.5" width="18" height="17" rx="2.5"/><circle cx="8.5" cy="9" r="1.6"/>' +
      '<polyline points="21 16 16 11 5 20.5"/>',
    trash:
      '<polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/>' +
      '<path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2"/>',
    save:
      '<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/>' +
      '<polyline points="17 21 17 13 7 13 7 21"/><polyline points="7 3 7 8 15 8"/>',
    upload:
      '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="17 8 12 3 7 8"/>' +
      '<line x1="12" y1="3" x2="12" y2="15"/>',
    download:
      '<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/>' +
      '<line x1="12" y1="15" x2="12" y2="3"/>',
    pencil:
      '<path d="M12 20h9"/><path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z"/>',
    eye:
      '<path d="M1.5 12S5.5 5 12 5s10.5 7 10.5 7-4 7-10.5 7S1.5 12 1.5 12z"/>' +
      '<circle cx="12" cy="12" r="3"/>',
    eyeOff:
      '<path d="M17.9 17.9A10.4 10.4 0 0 1 12 19.5C5.5 19.5 1.5 12 1.5 12a19 19 0 0 1 5.1-5.6"/>' +
      '<path d="M9.9 4.7A10.4 10.4 0 0 1 12 4.5c6.5 0 10.5 7.5 10.5 7.5a19 19 0 0 1-2.3 3.3"/>' +
      '<line x1="2" y1="2" x2="22" y2="22"/>',
    lock:
      '<rect x="4" y="10" width="16" height="10" rx="2"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>',
    unlock:
      '<rect x="4" y="10" width="16" height="10" rx="2"/>' +
      '<path d="M8 10V7a4 4 0 0 1 7.6-1.7"/>',
    settings:
      '<circle cx="12" cy="12" r="3"/>' +
      '<path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/>',
    wand:
      '<path d="M4 20l10-10"/><path d="M14 4l1 2 2 1-2 1-1 2-1-2-2-1 2-1z"/>' +
      '<path d="M19 11l.7 1.4 1.4.7-1.4.7-.7 1.4-.7-1.4-1.4-.7 1.4-.7z"/>',
    brush:
      '<path d="M9.5 14.5l-4 4a2.1 2.1 0 0 0 3 3l4-4"/>' +
      '<path d="M14 10l6.5-6.5a2.1 2.1 0 0 0-3-3L11 7"/>',
    eraser:
      '<path d="M7 21h10"/><path d="M4.5 16.5l7-7a2 2 0 0 1 2.8 0l3.2 3.2a2 2 0 0 1 0 2.8l-4.5 4.5H8z"/>',
    note:
      '<rect x="4" y="3" width="16" height="18" rx="2"/><line x1="8" y1="8" x2="16" y2="8"/>' +
      '<line x1="8" y1="12" x2="16" y2="12"/><line x1="8" y1="16" x2="13" y2="16"/>',
    book:
      '<path d="M4 4.5A2.5 2.5 0 0 1 6.5 2H20v17H6.5A2.5 2.5 0 0 0 4 21.5z"/>' +
      '<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/>',
    square: '<rect x="4" y="4" width="16" height="16" rx="2"/>',
    squareFilled: '<rect x="4" y="4" width="16" height="16" rx="2" fill="currentColor" stroke="none"/>',
    circle: '<circle cx="12" cy="12" r="8"/>',
    dot: '<circle cx="12" cy="12" r="5" fill="currentColor" stroke="none"/>',
    ban:
      '<circle cx="12" cy="12" r="9"/><line x1="6" y1="6" x2="18" y2="18"/>',
    volume:
      '<polygon points="11 5 6 9 3 9 3 15 6 15 11 19 11 5"/>' +
      '<path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.5 5.5a9 9 0 0 1 0 13"/>',
    volumeOff:
      '<polygon points="11 5 6 9 3 9 3 15 6 15 11 19 11 5"/><line x1="16" y1="9" x2="22" y2="15"/>' +
      '<line x1="22" y1="9" x2="16" y2="15"/>',
    calendar:
      '<rect x="3" y="4.5" width="18" height="16.5" rx="2.5"/><line x1="3" y1="9.5" x2="21" y2="9.5"/>' +
      '<line x1="8" y1="2.5" x2="8" y2="6"/><line x1="16" y1="2.5" x2="16" y2="6"/>',
    robot:
      '<rect x="4" y="8" width="16" height="11" rx="3"/><line x1="12" y1="3" x2="12" y2="8"/>' +
      '<circle cx="9" cy="13.5" r="1.2" fill="currentColor" stroke="none"/>' +
      '<circle cx="15" cy="13.5" r="1.2" fill="currentColor" stroke="none"/>' +
      '<line x1="9" y1="16.5" x2="15" y2="16.5"/>',
    close: '<line x1="6" y1="6" x2="18" y2="18"/><line x1="18" y1="6" x2="6" y2="18"/>',
    check: '<polyline points="4 12.5 9.5 18 20 6"/>',
    checkSquare:
      '<rect x="3.5" y="3.5" width="17" height="17" rx="3"/>' +
      '<polyline points="7.5 12.5 10.5 15.5 16.5 9"/>',
    clipboard:
      '<rect x="6" y="4" width="12" height="17" rx="2"/>' +
      '<path d="M9 4V3a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v1"/>' +
      '<line x1="9.5" y1="10" x2="14.5" y2="10"/><line x1="9.5" y1="14" x2="14.5" y2="14"/>',
    bolt: '<polygon points="13 2 5 13.5 11 13.5 10 22 19 10 13 10 13 2"/>',
    alert:
      '<path d="M10.3 3.9 2.4 18a2 2 0 0 0 1.7 3h15.8a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/>' +
      '<line x1="12" y1="9" x2="12" y2="14"/><line x1="12" y1="17.5" x2="12" y2="17.5"/>',
    chart:
      '<line x1="3" y1="21" x2="21" y2="21"/><rect x="5" y="12" width="3.5" height="6"/>' +
      '<rect x="10.5" y="7" width="3.5" height="11"/><rect x="16" y="3.5" width="3.5" height="14.5"/>',
    chartPie:
      '<path d="M12 3a9 9 0 1 0 9 9h-9z"/><path d="M14 3.2A9 9 0 0 1 20.8 10H14z"/>',
    trendUp: '<polyline points="3 17 9.5 10.5 13.5 14.5 21 7"/><polyline points="15.5 7 21 7 21 12.5"/>',
    trendDown: '<polyline points="3 7 9.5 13.5 13.5 9.5 21 17"/><polyline points="15.5 17 21 17 21 11.5"/>',
    ruler:
      '<rect x="2" y="8" width="20" height="8" rx="1.5" transform="rotate(-45 12 12)"/>' +
      '<line x1="9" y1="8" x2="9" y2="11"/><line x1="13" y1="8" x2="13" y2="11"/>',
    palette:
      '<path d="M12 3a9 9 0 1 0 0 18c1.4 0 1.7-1.2 1.7-2 0-1.6 1-2 2.3-2H19a3 3 0 0 0 3-3.2A9 9 0 0 0 12 3z"/>' +
      '<circle cx="8" cy="9.5" r="1.1" fill="currentColor" stroke="none"/>' +
      '<circle cx="12" cy="7.5" r="1.1" fill="currentColor" stroke="none"/>' +
      '<circle cx="16" cy="9.5" r="1.1" fill="currentColor" stroke="none"/>',
    link:
      '<path d="M10 13.5a4 4 0 0 0 5.7 0l3.3-3.3a4 4 0 0 0-5.7-5.7L11.8 6"/>' +
      '<path d="M14 10.5a4 4 0 0 0-5.7 0L5 13.8a4 4 0 0 0 5.7 5.7l1.5-1.5"/>',
    hash:
      '<line x1="5" y1="9" x2="20" y2="9"/><line x1="4" y1="15" x2="19" y2="15"/>' +
      '<line x1="10" y1="3.5" x2="8.5" y2="20.5"/><line x1="16" y1="3.5" x2="14.5" y2="20.5"/>',
    sparkle:
      '<path d="M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9z"/>' +
      '<path d="M18.5 15.5l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8z"/>',
    globe:
      '<circle cx="12" cy="12" r="9"/><line x1="3" y1="12" x2="21" y2="12"/>' +
      '<path d="M12 3a14 14 0 0 1 0 18 14 14 0 0 1 0-18z"/>',
    bulb:
      '<path d="M9 18h6"/><path d="M10 21h4"/>' +
      '<path d="M12 3a6 6 0 0 0-3.5 10.9V16h7v-2.1A6 6 0 0 0 12 3z"/>',
    trophy:
      '<path d="M7 4h10v5a5 5 0 0 1-10 0z"/><path d="M7 5.5H4.5a2.5 2.5 0 0 0 2.5 4"/>' +
      '<path d="M17 5.5h2.5a2.5 2.5 0 0 1-2.5 4"/><line x1="12" y1="14" x2="12" y2="18"/>' +
      '<path d="M8.5 21h7l-.7-3H9.2z"/>',
    help: '<circle cx="12" cy="12" r="9"/><path d="M9.5 9.2a2.6 2.6 0 0 1 5 .9c0 1.7-2.5 2-2.5 3.6"/>' +
      '<line x1="12" y1="17.2" x2="12" y2="17.2"/>',
    gamepad:
      '<rect x="2" y="7" width="20" height="11" rx="4.5"/><line x1="7.5" y1="10.5" x2="7.5" y2="14.5"/>' +
      '<line x1="5.5" y1="12.5" x2="9.5" y2="12.5"/>' +
      '<circle cx="16" cy="11.5" r="1.1" fill="currentColor" stroke="none"/>' +
      '<circle cx="18.5" cy="14" r="1.1" fill="currentColor" stroke="none"/>',
    mail:
      '<rect x="2.5" y="5" width="19" height="14" rx="2.5"/><polyline points="3 6.5 12 13 21 6.5"/>',
    camera:
      '<path d="M3 8.5A2.5 2.5 0 0 1 5.5 6h1.8l1.3-2h6.8l1.3 2h1.8A2.5 2.5 0 0 1 21 8.5v9A2.5 2.5 0 0 1 18.5 20h-13A2.5 2.5 0 0 1 3 17.5z"/>' +
      '<circle cx="12" cy="13" r="3.5"/>',
    rocket:
      '<path d="M12 3c3.5 2 5.5 5.5 5.5 10l-2.5 3h-6l-2.5-3C6.5 8.5 8.5 5 12 3z"/>' +
      '<circle cx="12" cy="10" r="1.8"/><path d="M9 16l-2 4 3.5-1.5"/>' +
      '<path d="M15 16l2 4-3.5-1.5"/>',
    undo: '<polyline points="8 5 3 10 8 15"/><path d="M3 10h9a6 6 0 0 1 6 6v3"/>',
    redo: '<polyline points="16 5 21 10 16 15"/><path d="M21 10h-9a6 6 0 0 0-6 6v3"/>',
    refresh:
      '<path d="M20.5 12a8.5 8.5 0 1 1-2.6-6.1"/><polyline points="20 3 20 7.5 15.5 7.5"/>',
    rotate:
      '<path d="M3 12a9 9 0 1 1 2.6 6.4"/><polyline points="3 18 3 13 8 13"/>',
    plus: '<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>',
    minus: '<line x1="5" y1="12" x2="19" y2="12"/>',
    arrowLeft: '<line x1="20" y1="12" x2="4" y2="12"/><polyline points="10 6 4 12 10 18"/>',
    arrowRight: '<line x1="4" y1="12" x2="20" y2="12"/><polyline points="14 6 20 12 14 18"/>',
    arrowUp: '<line x1="12" y1="20" x2="12" y2="4"/><polyline points="6 10 12 4 18 10"/>',
    arrowDown: '<line x1="12" y1="4" x2="12" y2="20"/><polyline points="6 14 12 20 18 14"/>',
    arrowUpRight: '<line x1="6" y1="18" x2="18" y2="6"/><polyline points="9 6 18 6 18 15"/>',
    chevronLeft: '<polyline points="15 5 8 12 15 19"/>',
    chevronRight: '<polyline points="9 5 16 12 9 19"/>',
    chevronUp: '<polyline points="5 15 12 8 19 15"/>',
    chevronDown: '<polyline points="5 9 12 16 19 9"/>',
    fullscreen:
      '<polyline points="4 9 4 4 9 4"/><polyline points="15 4 20 4 20 9"/>' +
      '<polyline points="20 15 20 20 15 20"/><polyline points="9 20 4 20 4 15"/>',
    search: '<circle cx="10.5" cy="10.5" r="6.5"/><line x1="15.5" y1="15.5" x2="21" y2="21"/>',
    zoomIn:
      '<circle cx="10.5" cy="10.5" r="6.5"/><line x1="15.5" y1="15.5" x2="21" y2="21"/>' +
      '<line x1="7.5" y1="10.5" x2="13.5" y2="10.5"/><line x1="10.5" y1="7.5" x2="10.5" y2="13.5"/>',
    zoomOut:
      '<circle cx="10.5" cy="10.5" r="6.5"/><line x1="15.5" y1="15.5" x2="21" y2="21"/>' +
      '<line x1="7.5" y1="10.5" x2="13.5" y2="10.5"/>',
    skipBack: '<line x1="4" y1="5" x2="4" y2="19"/><polyline points="20 5 10 12 20 19"/>',
    skipForward: '<line x1="20" y1="5" x2="20" y2="19"/><polyline points="4 5 14 12 4 19"/>',
    copy:
      '<rect x="9" y="9" width="12" height="12" rx="2"/>' +
      '<path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
    wrap:
      '<line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="11" x2="14" y2="11"/>' +
      '<path d="M14 11a3.5 3.5 0 0 1 0 7h-5"/><polyline points="11 15 8 18 11 21"/>' +
      '<line x1="3" y1="18" x2="5.5" y2="18"/>',
    bell:
      '<path d="M6 9a6 6 0 0 1 12 0c0 3 .8 4.5 1.7 5.5H4.3C5.2 13.5 6 12 6 9z"/>' +
      '<path d="M9.5 18a2.5 2.5 0 0 0 5 0"/>',
    megaphone:
      '<path d="M3 10v4a1.5 1.5 0 0 0 1.5 1.5H6l9 4.5V4.5L6 9H4.5A1.5 1.5 0 0 0 3 10.5z"/>' +
      '<path d="M19 9a4 4 0 0 1 0 6"/><path d="M7 16l1 4.5"/>',
    pin:
      '<path d="M9 3h6l-1 6 3 3v2H7v-2l3-3z"/><line x1="12" y1="14" x2="12" y2="21"/>',
    star: '<polygon points="12 3.5 14.6 9 20.5 9.7 16 13.9 17.2 19.8 12 16.8 6.8 19.8 8 13.9 3.5 9.7 9.4 9"/>',
    starOff:
      '<polygon points="12 3.5 14.6 9 20.5 9.7 16 13.9 17.2 19.8 12 16.8 6.8 19.8 8 13.9 3.5 9.7 9.4 9"/>' +
      '<line x1="3" y1="3" x2="21" y2="21"/>',
    layout:
      '<rect x="3" y="3.5" width="18" height="17" rx="2.5"/><line x1="3" y1="9" x2="21" y2="9"/>' +
      '<line x1="9" y1="9" x2="9" y2="20.5"/>',
    grid:
      '<rect x="3.5" y="3.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="3.5" width="7" height="7" rx="1.5"/>' +
      '<rect x="3.5" y="13.5" width="7" height="7" rx="1.5"/><rect x="13.5" y="13.5" width="7" height="7" rx="1.5"/>',
    dollar:
      '<line x1="12" y1="2.5" x2="12" y2="21.5"/>' +
      '<path d="M16.5 6.5H10a3 3 0 0 0 0 6h4a3 3 0 0 1 0 6H7"/>',
    coins:
      '<ellipse cx="9" cy="6" rx="5.5" ry="2.5"/><path d="M3.5 6v4c0 1.4 2.5 2.5 5.5 2.5s5.5-1.1 5.5-2.5V6"/>' +
      '<path d="M3.5 10v4c0 1.4 2.5 2.5 5.5 2.5"/>' +
      '<ellipse cx="16.5" cy="13" rx="4.5" ry="2.2"/><path d="M12 13v5c0 1.2 2 2.2 4.5 2.2s4.5-1 4.5-2.2v-5"/>',
    timer: '<circle cx="12" cy="13.5" r="7.5"/><line x1="12" y1="13.5" x2="12" y2="9.5"/>' +
      '<line x1="9" y1="2.5" x2="15" y2="2.5"/><line x1="12" y1="2.5" x2="12" y2="5"/>',
    play: '<polygon points="7 4.5 19.5 12 7 19.5 7 4.5"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="2"/>',
    pause: '<line x1="9" y1="5" x2="9" y2="19"/><line x1="15" y1="5" x2="15" y2="19"/>',
    repeat:
      '<polyline points="17 2.5 20.5 6 17 9.5"/><path d="M3.5 11V9a3 3 0 0 1 3-3h14"/>' +
      '<polyline points="7 21.5 3.5 18 7 14.5"/><path d="M20.5 13v2a3 3 0 0 1-3 3h-14"/>',
    ticket:
      '<path d="M3 8.5A2.5 2.5 0 0 1 5.5 6h13A2.5 2.5 0 0 1 21 8.5v2a2.5 2.5 0 0 0 0 5v2a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 17.5v-2a2.5 2.5 0 0 0 0-5z"/>' +
      '<line x1="12" y1="8" x2="12" y2="10"/><line x1="12" y1="13" x2="12" y2="15"/>',
    building:
      '<rect x="4" y="3" width="10" height="18" rx="1.5"/><path d="M14 8h5a1.5 1.5 0 0 1 1.5 1.5V21"/>' +
      '<line x1="7.5" y1="7" x2="10.5" y2="7"/><line x1="7.5" y1="11" x2="10.5" y2="11"/>' +
      '<line x1="7.5" y1="15" x2="10.5" y2="15"/><line x1="2.5" y1="21" x2="21.5" y2="21"/>',
    truck:
      '<path d="M2.5 6.5h10.5v10H2.5z"/><path d="M13 10h4l3.5 3.5v3H13z"/>' +
      '<circle cx="7" cy="18.5" r="2"/><circle cx="17" cy="18.5" r="2"/>',
    microscope:
      '<path d="M9 5.5a3 3 0 0 1 6 0v5a3 3 0 0 1-6 0z"/><path d="M12 13.5v3"/>' +
      '<path d="M5 21h14"/><path d="M8 21a5 5 0 0 1 9-3"/>',
    target:
      '<circle cx="12" cy="12" r="8.5"/><circle cx="12" cy="12" r="4.5"/>' +
      '<circle cx="12" cy="12" r="1" fill="currentColor" stroke="none"/>',
    sitemap:
      '<rect x="9" y="2.5" width="6" height="4.5" rx="1.5"/>' +
      '<rect x="2.5" y="16.5" width="6" height="4.5" rx="1.5"/>' +
      '<rect x="15.5" y="16.5" width="6" height="4.5" rx="1.5"/>' +
      '<path d="M12 7v5M5.5 16.5V12h13v4.5"/>',
    database:
      '<ellipse cx="12" cy="5.5" rx="8" ry="3"/>' +
      '<path d="M4 5.5v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>' +
      '<path d="M4 11.5v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>',
    git:
      '<circle cx="6.5" cy="6" r="2.5"/><circle cx="6.5" cy="18" r="2.5"/>' +
      '<circle cx="17.5" cy="9" r="2.5"/><path d="M6.5 8.5v7"/>' +
      '<path d="M17.5 11.5c0 3.5-4.5 3.2-6.5 4.5"/>',
    atom:
      '<circle cx="12" cy="12" r="1.8" fill="currentColor" stroke="none"/>' +
      '<ellipse cx="12" cy="12" rx="9.5" ry="4.2"/>' +
      '<ellipse cx="12" cy="12" rx="9.5" ry="4.2" transform="rotate(60 12 12)"/>' +
      '<ellipse cx="12" cy="12" rx="9.5" ry="4.2" transform="rotate(-60 12 12)"/>',
    key:
      '<circle cx="8" cy="15.5" r="4.5"/><path d="M11.4 12.1 20 3.5"/>' +
      '<path d="M16.8 6.7l2.6 2.6"/><path d="M14.8 8.7l2.2 2.2"/>',
    droplet: '<path d="M12 3.5s6 6.2 6 10a6 6 0 0 1-12 0c0-3.8 6-10 6-10z"/>',
    wind:
      '<path d="M3 8h9a3 3 0 1 0-3-3"/><path d="M3 12h13a3 3 0 1 1-3 3"/>' +
      '<path d="M3 16h7a2.5 2.5 0 1 1-2.5 2.5"/>',
    cloud:
      '<path d="M7 18.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 9.4 4.5 4.5 0 0 0 7 18.5z"/>',
    rain:
      '<path d="M7 15.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 6.4 4.5 4.5 0 0 0 7 15.5z"/>' +
      '<line x1="8" y1="18.5" x2="7" y2="21.5"/><line x1="12" y1="18.5" x2="11" y2="21.5"/>' +
      '<line x1="16" y1="18.5" x2="15" y2="21.5"/>',
    snow:
      '<line x1="12" y1="3" x2="12" y2="21"/><line x1="4.2" y1="7.5" x2="19.8" y2="16.5"/>' +
      '<line x1="19.8" y1="7.5" x2="4.2" y2="16.5"/>',
    storm:
      '<path d="M7 14.5h10a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.1 5.4 4.5 4.5 0 0 0 7 14.5z"/>' +
      '<polyline points="13 15 10 19 13 19 10.5 22.5"/>',
    package:
      '<path d="M12 2.5l9 4.5v10l-9 4.5-9-4.5V7z"/><polyline points="3 7 12 11.5 21 7"/>' +
      '<line x1="12" y1="11.5" x2="12" y2="21.5"/>',
    card:
      '<rect x="2.5" y="5" width="19" height="14" rx="2.5"/><line x1="2.5" y1="10" x2="21.5" y2="10"/>' +
      '<line x1="6" y1="14.5" x2="10" y2="14.5"/>',
    receipt:
      '<path d="M5 2.5h14v19l-3-2-2 2-2-2-2 2-2-2-3 2z"/>' +
      '<line x1="8" y1="7" x2="16" y2="7"/><line x1="8" y1="11" x2="16" y2="11"/>' +
      '<line x1="8" y1="15" x2="13" y2="15"/>',
    inbox:
      '<path d="M3 13.5 5.5 4h13L21 13.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>' +
      '<path d="M3 13.5h5l1 2.5h6l1-2.5h5"/>',
    crane:
      '<path d="M4 21V4h13"/><path d="M4 8h8"/><path d="M13 4v5"/>' +
      '<rect x="11.5" y="9" width="3" height="4" rx="0.5"/><path d="M2.5 21h9"/>',
    cursor: '<path d="M5.5 3.5l13.5 8-6.2 1.4L9.8 20z"/>',
    line: '<line x1="5" y1="19" x2="19" y2="5"/>',
    flipH:
      '<line x1="12" y1="3" x2="12" y2="21"/>' +
      '<path d="M9 7.5L4.5 12 9 16.5z"/><path d="M15 7.5L19.5 12 15 16.5z"/>',
    flipV:
      '<line x1="3" y1="12" x2="21" y2="12"/>' +
      '<path d="M7.5 9L12 4.5 16.5 9z"/><path d="M7.5 15L12 19.5 16.5 15z"/>',
    monitor:
      '<rect x="2.5" y="4" width="19" height="12.5" rx="2"/><line x1="8" y1="20.5" x2="16" y2="20.5"/>' +
      '<line x1="12" y1="16.5" x2="12" y2="20.5"/>',
    device:
      '<rect x="7" y="2.5" width="10" height="19" rx="2.5"/><line x1="10.5" y1="18.5" x2="13.5" y2="18.5"/>',
    terminal:
      '<rect x="2.5" y="4" width="19" height="16" rx="2.5"/><polyline points="7 9.5 10 12.5 7 15.5"/>' +
      '<line x1="13" y1="15.5" x2="17" y2="15.5"/>',
    sort: '<line x1="4" y1="8" x2="20" y2="8"/><line x1="7" y1="12" x2="17" y2="12"/>' +
      '<line x1="10" y1="16" x2="14" y2="16"/>',
    flame:
      '<path d="M12 21c3.9 0 6.5-2.6 6.5-6 0-4.5-4.5-6.5-4.5-11-3 1.5-5 4.5-5 7 0 1.4.5 2.3 1 3-1.6-.3-2.5-1.8-2.5-3.5-1.3 1.7-2 3.5-2 5.5 0 3.4 2.6 6 6.5 6z"/>',
    logOut:
      '<path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/>' +
      '<polyline points="16 16.5 20.5 12 16 7.5"/><line x1="20.5" y1="12" x2="9" y2="12"/>',
    sun:
      '<circle cx="12" cy="12" r="4"/>' +
      '<line x1="12" y1="2.5" x2="12" y2="5"/><line x1="12" y1="19" x2="12" y2="21.5"/>' +
      '<line x1="2.5" y1="12" x2="5" y2="12"/><line x1="19" y1="12" x2="21.5" y2="12"/>' +
      '<line x1="5.3" y1="5.3" x2="7" y2="7"/><line x1="17" y1="17" x2="18.7" y2="18.7"/>' +
      '<line x1="18.7" y1="5.3" x2="17" y2="7"/><line x1="7" y1="17" x2="5.3" y2="18.7"/>',
    moon: '<path d="M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"/>',
    power: '<path d="M12 3v8"/><path d="M6.3 6.3a8 8 0 1 0 11.4 0"/>',
    windowRestore:
      '<rect x="3" y="4" width="18" height="16" rx="2"/><rect x="7" y="8" width="10" height="8" rx="1"/>',
  };

  function html(name, size) {
    var body = PATHS[name];
    if (!body) {
      // Unknown icon: draw nothing rather than leaking the icon name into the
      // interface as text.
      return "";
    }
    var px = size || 15;
    return (
      '<svg viewBox="0 0 24 24" width="' + px + '" height="' + px + '" fill="none" ' +
      'stroke="currentColor" stroke-width="1.8" stroke-linecap="round" ' +
      'stroke-linejoin="round" aria-hidden="true" focusable="false">' + body + "</svg>"
    );
  }

  /* Turn every `[data-icon]` placeholder into the shared geometry. Static
   * fragments declare the icon name; the path lives once, here. */
  function hydrate(root) {
    var scope = root && root.querySelectorAll ? root : document;
    var nodes = scope.querySelectorAll("[data-icon]:not([data-icon-ready])");
    for (var i = 0; i < nodes.length; i++) {
      var el = nodes[i];
      var name = el.getAttribute("data-icon");
      var size = parseInt(el.getAttribute("data-icon-size"), 10) || 16;
      var markup = html(name, size);
      if (!markup) continue;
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

  /* Only re-scan when the inserted nodes can actually carry an icon slot, so a
   * streaming chat or a ticking widget never pays for a full-document query. */
  function worthHydrating(records) {
    for (var i = 0; i < records.length; i++) {
      var added = records[i].addedNodes;
      for (var j = 0; j < added.length; j++) {
        var node = added[j];
        if (!node || node.nodeType !== 1 || !node.querySelector) continue;
        if (node.hasAttribute("data-icon") && !node.hasAttribute("data-icon-ready")) return true;
        if (node.querySelector("[data-icon]:not([data-icon-ready])")) return true;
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

  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", boot);
  else boot();

  window.GBIcons = {
    html: html,
    hydrate: hydrate,
    names: Object.keys(PATHS),
    available: Object.keys(PATHS),
  };
})(window);
