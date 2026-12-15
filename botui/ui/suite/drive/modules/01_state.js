"use strict";

const TAB_BRANCHDRIVE = "branchdrive";
const TAB_SHARED      = "shared";
const TAB_PUBLIC      = "public";
const TAB_MYFILES     = "myfiles";
const TAB_HOME        = "home";
const TAB_BOTS        = "bots";
const TAB_ROOT        = "root";
const TAB_DESKTOP     = "desktop";
const TAB_EXTERNAL    = "external";

const API_BASE = "/api/files";

let currentBucket = "";
let currentPath = "";
let currentScope = sessionStorage.getItem("drive-scope") || "user";

let currentBackend = "otterio";
let currentLocalRoot = "home";
let availableBuckets = [];
let selectedFiles = new Set();
let viewMode = "list";
let clipboardFiles = [];
let clipboardOperation = null;
let retryCount = 0;
const MAX_RETRIES = 3;
const RETRY_DELAYS = [1000, 3000, 10000];

let userInfo = { is_anonymous: true, roles: [] };
let isAdmin = false;
let currentGborgBucket = null;
let currentGborgBranch = null;
let bucketLayoutResolved = false;

let currentTab = "myfiles";
let sharedCache = [];

/*
 * #3729 — a listing response is only allowed to paint the pane while its
 * request is still the newest one for the same tab/backend/bucket/path/scope.
 * loadFiles bumps the generation at request time; a slow Root response that
 * arrives after My Files was opened is dropped instead of replacing the rows.
 */
let driveListingGeneration = 0;
let driveListingScopeKey = "";

/*
 * #3760 — closing and reopening Drive replaces the window body while the
 * modules stay loaded. The mount/generation pair lets the replacement body
 * start its own discovery/listing wave and makes every request owned by the
 * removed body stale, instead of reusing the finished window's state.
 */
let driveMountGeneration = 0;
let driveMountRoot = null;
let driveKeyboardShortcutsBound = false;

/*
 * #3770 — an upload keeps the bucket/path/scope chosen when it started. The
 * list below holds the active bindings so a folder switch can explain that the
 * upload (and its Retry) still belongs to the original folder.
 */
let driveUploadTargets = [];
let driveUploadSwitchNoticeKey = "";
