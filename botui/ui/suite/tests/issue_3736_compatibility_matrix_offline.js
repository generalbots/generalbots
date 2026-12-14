#!/usr/bin/env node
/*
 * Issue #3736 — offline file-compatibility matrix guard.
 *
 * Reads the shipped upload policy and the four importers straight from the
 * worktree, derives the extension matrix, and fails when the policy or an
 * importer drifts away from the snapshot recorded below. Nothing is written,
 * no server is started, and no package/git state is touched.
 *
 * Run: node botui/ui/suite/tests/issue_3736_compatibility_matrix_offline.js
 */
'use strict';

const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '../../../..');
const P = (rel) => path.join(ROOT, rel);
const read = (rel) => fs.readFileSync(P(rel), 'utf8');

const POLICY = 'botserver/crates/botsecurity-core/src/upload_policy.rs';
const DRIVE_WRITE = 'botserver/crates/botdrive/src/drive_handlers/transfer.rs';
const DRIVE_OPEN = 'botserver/crates/botdrive/src/drive_handlers/open_file.rs';
const DRIVE_HTML = 'botui/ui/suite/drive/drive.html';
const DOCS_IMPORT = 'botserver/crates/botdocs/src/handlers_api/import.rs';
const DOCS_OPEN = 'botserver/crates/botdocs/src/handlers_api/open_from_drive.rs';
const DOC_GATE = 'botserver/crates/botdocs/src/doc_format_gate.rs';
const SHEET_IMPORT = 'botserver/crates/botsheet/src/handlers/export_import.rs';
const SHEET_PARSER = 'botserver/crates/botsheet/src/storage/import/mod.rs';
const SHEET_LOAD = 'botserver/crates/botsheet/src/handlers/crud.rs';
const SLIDES_IMPORT = 'botserver/crates/botslides/src/handlers/import.rs';
const SLIDES_INIT = 'botui/ui/suite/slides/modules/99_init.js';
const PROJECT_IMPORT = 'botserver/crates/botproject/src/handlers/get_timeline.rs';
const PROJECT_FORMAT = 'botserver/crates/botproject/src/handlers/forbidden.rs';
const PROJECT_MPP = 'botserver/crates/botproject/src/import/import_ms_project_mpp.rs';
const PROJECT_DISPATCH = 'botserver/crates/botproject/src/import/import.rs';
const PROJECT_HTML = 'botui/ui/suite/project/project.html';
const MAIL_COMPOSE = 'botui/ui/suite/mail/modules/02_panels_compose.js';
const MAIL_SEND = 'botserver/crates/botemail/src/handlers/messages/send_email.rs';
const MAIL_DIR = P('botserver/crates/botemail/src');

const policy = read(POLICY);
const driveWrite = read(DRIVE_WRITE);
const driveOpen = read(DRIVE_OPEN);
const driveHtml = read(DRIVE_HTML);
const docsImport = read(DOCS_IMPORT);
const docsOpen = read(DOCS_OPEN);
const docGate = read(DOC_GATE);
const sheetImport = read(SHEET_IMPORT);
const sheetParser = read(SHEET_PARSER);
const sheetLoad = read(SHEET_LOAD);
const slidesImport = read(SLIDES_IMPORT);
const slidesInit = read(SLIDES_INIT);
const projectImport = read(PROJECT_IMPORT);
const projectFormat = read(PROJECT_FORMAT);
const projectMpp = read(PROJECT_MPP);
const projectDispatch = read(PROJECT_DISPATCH);
const mailCompose = read(MAIL_COMPOSE);

const checks = [];
function check(name, ok, detail) {
  checks.push({ name: name, ok: !!ok, detail: detail || '' });
  return !!ok;
}
function setOf(list) {
  return new Set(list);
}
function diff(actual, expected) {
  const a = setOf(actual);
  const e = setOf(expected);
  return {
    missing: expected.filter((x) => !a.has(x)),
    extra: actual.filter((x) => !e.has(x)),
    duplicate: actual.filter((x, i) => actual.indexOf(x) !== i),
  };
}
function checkSet(name, actual, expected) {
  const d = diff(actual, expected);
  const ok = d.missing.length === 0 && d.extra.length === 0 && d.duplicate.length === 0;
  let detail = '';
  if (!ok) {
    detail = [
      d.missing.length ? 'missing=' + d.missing.join(',') : '',
      d.extra.length ? 'extra=' + d.extra.join(',') : '',
      d.duplicate.length ? 'duplicate=' + d.duplicate.join(',') : '',
    ].filter(Boolean).join(' ');
  }
  return check(name + ' (' + actual.length + ' entries)', ok, detail);
}
function quoted(text) {
  return Array.from(text.matchAll(/"([^"]+)"/g), (m) => m[1]);
}
function extractPolicyList(name) {
  if (name === 'DRIVE_EXTENSIONS') {
    const start = policy.indexOf('const DRIVE_EXTENSIONS');
    const end = policy.indexOf('];', start);
    if (start < 0 || end < 0) return null;
    return quoted(policy.slice(start, end));
  }
  const start = policy.indexOf('static ' + name);
  const end = policy.indexOf('};', start);
  if (start < 0 || end < 0) return null;
  const block = policy.slice(start, end);
  const match = block.match(/extensions:\s*&\[([\s\S]*?)\]/);
  return match ? quoted(match[1]) : null;
}
function loc(rel, needle) {
  const text = read(rel);
  const at = text.indexOf(needle);
  if (at < 0) return rel + ':?';
  return rel + ':' + (text.slice(0, at).split('\n').length);
}
function walkRs(dir) {
  const found = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) found.push.apply(found, walkRs(full));
    else if (entry.name.endsWith('.rs')) found.push(full);
  }
  return found;
}

// ---------------------------------------------------------------- snapshots

const EXPECTED = {
  DRIVE: [
    'png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff', 'pdf', 'zip', 'gz', 'rar', '7z',
    'xz', 'bz2', 'docx', 'xlsx', 'pptx', 'odt', 'ods', 'odp', 'doc', 'xls', 'ppt', 'csv', 'txt',
    'md', 'markdown', 'json', 'xml', 'rtf', 'mp4', 'm4v', 'mov', 'webm', 'mkv', 'avi', 'mp3',
    'wav', 'ogg', 'oga', 'm4a', 'flac', 'log', 'yaml', 'yml', 'toml', 'ini', 'sql', 'rs', 'ts',
    'css', 'py', 'bas', 'ast', 'bin', 'dat', 'html', 'htm', 'svg',
  ],
  CHAT: [
    'png', 'jpg', 'jpeg', 'gif', 'webp', 'pdf', 'docx', 'xlsx', 'pptx', 'doc', 'xls', 'ppt',
    'csv', 'txt', 'md', 'markdown', 'json', 'zip', 'gz', 'mp3', 'wav', 'ogg', 'oga', 'm4a',
    'mp4', 'webm', 'mov',
  ],
  DOCS: ['docx', 'odt', 'rtf', 'md', 'markdown', 'html', 'htm', 'txt', 'pdf'],
  SHEETS: ['xlsx', 'xls', 'ods', 'csv', 'tsv', 'txt'],
  SLIDES: ['pptx', 'md', 'markdown', 'json'],
  PROJECT: ['xml', 'mpp', 'csv', 'json'],
};

const DRIVE = extractPolicyList('DRIVE_EXTENSIONS');
const CHAT = extractPolicyList('CHAT_LIMITS');
const DOCS = extractPolicyList('DOC_IMPORT_LIMITS');
const SHEETS = extractPolicyList('SHEET_IMPORT_LIMITS');
const SLIDES = extractPolicyList('SLIDES_IMPORT_LIMITS');
const PROJECT = extractPolicyList('PROJECT_IMPORT_LIMITS');

check('policy file is present', policy.length > 500);
checkSet('Drive allowlist', DRIVE || [], EXPECTED.DRIVE);
checkSet('Chat attachment allowlist', CHAT || [], EXPECTED.CHAT);
checkSet('Docs import allowlist', DOCS || [], EXPECTED.DOCS);
checkSet('Sheets import allowlist', SHEETS || [], EXPECTED.SHEETS);
checkSet('Slides import allowlist', SLIDES || [], EXPECTED.SLIDES);
checkSet('Project import allowlist', PROJECT || [], EXPECTED.PROJECT);

for (const [variant, constant] of [
  ['Drive', 'DRIVE_LIMITS'],
  ['DocumentImport', 'DOC_IMPORT_LIMITS'],
  ['SpreadsheetImport', 'SHEET_IMPORT_LIMITS'],
  ['PresentationImport', 'SLIDES_IMPORT_LIMITS'],
  ['ProjectImport', 'PROJECT_IMPORT_LIMITS'],
]) {
  check('limits_for maps UploadClass::' + variant + ' -> ' + constant,
    policy.includes('UploadClass::' + variant + ' => &' + constant + ','),
    'upload_policy.rs no longer maps this class to that table');
}
check('the allowlist is enforced by validate_upload',
  policy.includes('if !extension.is_empty() && !limits.allows_extension(&extension)'));

// ------------------------------------------------------------- importer gates

check('Drive write validates UploadClass::Drive',
  /validate_upload\(\s*UploadClass::Drive/.test(driveWrite),
  'drive_handlers/transfer.rs no longer calls the shared Drive policy');
check('Drive write is /api/files/write', driveWrite.indexOf('/api/files/write') >= 0);

check('Docs import validates UploadClass::DocumentImport',
  /validate_upload\(\s*UploadClass::DocumentImport/.test(docsImport));
check('Docs import dispatches every allowed extension',
  [
    [/"docx"\s*=>\s*convert_docx_to_html/, 'docx'],
    [/"odt"\s*=>\s*odt_zip_to_html/, 'odt'],
    [/"rtf"\s*=>\s*rtf_to_html/, 'rtf'],
    [/"md"\s*\|\s*"markdown"\s*=>/, 'md/markdown'],
    [/"html"\s*\|\s*"htm"\s*=>\s*return\s+"html"/, 'html/htm'],
    [/"txt"\s*=>\s*return\s+"txt"/, 'txt'],
    [/"pdf"\s*=>\s*crate::import_pdf::pdf_to_editor_html/, 'pdf'],
  ].every(([re]) => re.test(docsImport)),
  'one of the Docs converter arms is missing');
check('Docs refuses legacy .doc by magic', /"doc"\s*\|\s*"unsupported"\s*=>/.test(docsImport));
check('Docs Drive-open bypasses the shared upload policy',
  !/validate_upload|UploadClass::DocumentImport/.test(docsOpen),
  'the open-from-drive path is not the /api/docs/import gate');
check('Docs Drive-open only accepts DOCX magic for docx/doc/odt/rtf',
  /"docx"\s*\|\s*"doc"\s*\|\s*"odt"\s*\|\s*"rtf"/.test(docsOpen) &&
  /accept_docx/.test(docsOpen) &&
  /DetectedFormat::Docx\s*=>\s*Ok/.test(docGate),
  'Explorer opening .odt/.rtf is expected to hit the DOCX-only gate');

check('Sheets import validates UploadClass::SpreadsheetImport',
  /validate_upload\(\s*UploadClass::SpreadsheetImport/.test(sheetImport));
check('Sheets parser dispatches every allowed extension',
  [
    [/"xlsx"\s*\|\s*"xlsm"\s*=>/, 'xlsx'],
    [/"xls"\s*\|\s*"xlsb"\s*=>/, 'xls'],
    [/"ods"\s*=>\s*odf::parse_ods_to_worksheets/, 'ods'],
    [/"csv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b','/, 'csv'],
    [/"tsv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b'\\t'/, 'tsv'],
    [/ext == "tsv" \|\| ext == "txt"/, 'txt'],
  ].every(([re]) => re.test(sheetParser)),
  'one of the Sheets parser arms is missing');
check('Sheets Drive-load bypasses the shared upload policy',
  !/validate_upload|UploadClass::SpreadsheetImport/.test(sheetLoad),
  'the load-from-drive path is not the /api/sheet/import gate');
check('Sheets Drive-load accepts xlsb/xlsm outside the upload allowlist',
  /"xlsx"\s*\|\s*"xls"\s*\|\s*"ods"\s*\|\s*"xlsb"\s*\|\s*"xlsm"/.test(sheetLoad),
  'the Drive open path accepts formats no UploadClass lists');

check('Slides import validates UploadClass::PresentationImport',
  /validate_upload\(\s*UploadClass::PresentationImport/.test(slidesImport));
check('Slides parser dispatches every allowed extension',
  [
    [/"pptx"\s*=>\s*\{?\s*crate::pptx::load_pptx/, 'pptx'],
    [/"md"\s*\|\s*"markdown"\s*=>/, 'md/markdown'],
    [/"json"\s*=>/, 'json'],
  ].every(([re]) => re.test(slidesImport)),
  'one of the Slides parser arms is missing');
check('Slides has no .odp arm (ODP is Drive-accepted but importer-refused)',
  !/"odp"\s*=>/.test(slidesImport));
check('Slides Drive-open posts through /api/slides/import',
  slidesInit.indexOf("'/api/slides/import'") >= 0,
  'the Slides open path is expected to reuse the gated import endpoint');

check('Project import validates UploadClass::ProjectImport',
  /validate_upload\(\s*UploadClass::ProjectImport/.test(projectImport));
check('Project maps every allowed extension to a format',
  /Some\("xml"\)/.test(projectImport) &&
  /Some\("mpp"\)/.test(projectImport) &&
  /Some\("csv"\)/.test(projectImport) &&
  /Some\("json"\)/.test(projectImport) &&
  /\.ends_with\("\.mpp"\)/.test(projectFormat) &&
  /\.ends_with\("\.csv"\)/.test(projectFormat) &&
  /\.ends_with\("\.json"\)/.test(projectFormat) &&
  /ImportFormat::MsProjectXml/.test(projectFormat),
  'the Project format mapping no longer covers xml/mpp/csv/json');
check('Project dispatches MPP through the importer',
  /ImportFormat::MsProjectMpp => self\.import_ms_project_mpp/.test(projectDispatch));
check('Project MPP is accepted but degraded, never parsed',
  /MPP_NOT_SUPPORTED/.test(projectMpp) &&
  /_reader: R/.test(projectMpp),
  'MPP importer is expected to be an explicit no-op warning');

// ---------------------------------------------------------------- Mail (no gate)

const mailRs = walkRs(MAIL_DIR);
const mailPolicyHits = mailRs.filter((file) => {
  const text = fs.readFileSync(file, 'utf8');
  return /upload_policy|UploadClass|validate_upload|ExtensionNotAllowed|allows_extension/.test(text);
});
check('Mail has no shared upload-policy gate', mailPolicyHits.length === 0,
  mailPolicyHits.map((f) => path.relative(ROOT, f)).join(', '));

const composeStart = mailCompose.indexOf('function attachFile()');
const composeEnd = mailCompose.indexOf('input.click();', composeStart);
const composeBlock = composeStart >= 0 && composeEnd > composeStart
  ? mailCompose.slice(composeStart, composeEnd)
  : '';
check('Mail composer file input has no accept allowlist', composeBlock.length > 0 && !/\baccept\b/.test(composeBlock));
check('Mail composer queues every selected file', /pending\.push\(file\)/.test(composeBlock));
check('Mail send path has no extension check',
  !/validate_upload|mime_for_extension|allows_extension|ExtensionNotAllowed/.test(read(MAIL_SEND)) &&
  /for attachment in &request\.attachments/.test(read(MAIL_SEND)));

// ------------------------------------------------------------ Explorer routing

const routeRe = /\n\s*((?:"[a-z0-9]+"\s*\|\s*)*"[a-z0-9]+")\s*=>\s*\(\s*\n?\s*"([a-z-]+)"/g;
const openRoutes = {};
for (const match of driveOpen.matchAll(routeRe)) {
  const exts = Array.from(match[1].matchAll(/"([a-z0-9]+)"/g), (m) => m[1]);
  for (const ext of exts) openRoutes[ext] = match[2];
}
const EXPECTED_ROUTES = {
  docx: 'docs', doc: 'docs', xlsx: 'sheets', xls: 'sheets', pptx: 'slides', ppt: 'slides',
  pdf: 'docs', csv: 'sheets', odt: 'docs', ods: 'sheets', rtf: 'docs',
  xml: 'editor', json: 'editor', md: 'editor', png: 'photo-editor', jpg: 'photo-editor',
  gif: 'photo-editor', webp: 'photo-editor', bmp: 'photo-editor', svg: 'canvas',
};
for (const ext of Object.keys(EXPECTED_ROUTES)) {
  check('Explorer opens .' + ext + ' in ' + EXPECTED_ROUTES[ext],
    openRoutes[ext] === EXPECTED_ROUTES[ext],
    'actual=' + (openRoutes[ext] || 'preview fallback'));
}
for (const ext of ['mpp', 'odp', 'tsv']) {
  check('Explorer has no dedicated open route for .' + ext,
    openRoutes[ext] === undefined,
    'actual=' + (openRoutes[ext] || 'none'));
}
check('Explorer open-with has no Project route',
  !Object.values(openRoutes).includes('project'),
  'Project formats can only be imported through the Project picker/API');

const acceptMatch = driveHtml.match(/<input type="file" id="file-input"[^>]*accept="([^"]+)"/);
check('Explorer has a file-picker accept filter', !!acceptMatch);
const accept = acceptMatch ? acceptMatch[1] : '';

// -------------------------------------------------------- policy/matrix build

const sets = {
  drive: setOf(DRIVE || []),
  mail: null,
  docs: setOf(DOCS || []),
  sheets: setOf(SHEETS || []),
  slides: setOf(SLIDES || []),
  project: setOf(PROJECT || []),
};
const expectedSets = {
  drive: setOf(EXPECTED.DRIVE),
  mail: null,
  docs: setOf(EXPECTED.DOCS),
  sheets: setOf(EXPECTED.SHEETS),
  slides: setOf(EXPECTED.SLIDES),
  project: setOf(EXPECTED.PROJECT),
};

const ROWS = [
  { label: 'docx', keys: ['docx'] },
  { label: 'doc (legacy)', keys: ['doc'] },
  { label: 'xlsx', keys: ['xlsx'] },
  { label: 'xls (legacy)', keys: ['xls'] },
  { label: 'pptx', keys: ['pptx'] },
  { label: 'ppt (legacy)', keys: ['ppt'] },
  { label: 'mpp', keys: ['mpp'] },
  { label: 'csv', keys: ['csv'] },
  { label: 'tsv', keys: ['tsv'] },
  { label: 'xml', keys: ['xml'] },
  { label: 'json', keys: ['json'] },
  { label: 'odt', keys: ['odt'] },
  { label: 'ods', keys: ['ods'] },
  { label: 'odp', keys: ['odp'] },
  { label: 'rtf', keys: ['rtf'] },
  { label: 'pdf', keys: ['pdf'] },
  { label: 'images (png/jpg/gif/webp/bmp/tif/svg)', keys: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'tif', 'tiff', 'svg'] },
  { label: 'md/markdown', keys: ['md', 'markdown'] },
  { label: 'txt', keys: ['txt'] },
];
const COLS = ['drive', 'mail', 'docs', 'sheets', 'slides', 'project'];

function cell(app, keys, table) {
  if (app === 'mail') return 'Y*';
  const set = table[app];
  const present = keys.filter((key) => set.has(key)).length;
  if (present !== keys.length) return '.';
  return app === 'project' && keys.indexOf('mpp') >= 0 ? 'Y!' : 'Y';
}
function buildMatrix(table) {
  return ROWS.map((row) => ({
    label: row.label,
    cells: COLS.map((app) => cell(app, row.keys, table)),
  }));
}
const expectedMatrix = buildMatrix(expectedSets);
const actualMatrix = buildMatrix(sets);

for (let r = 0; r < ROWS.length; r += 1) {
  for (let c = 0; c < COLS.length; c += 1) {
    check('matrix ' + ROWS[r].label + ' / ' + COLS[c],
      expectedMatrix[r].cells[c] === actualMatrix[r].cells[c],
      'expected=' + expectedMatrix[r].cells[c] + ' actual=' + actualMatrix[r].cells[c]);
  }
}

// -------------------------------------------------------------- output/report

function line(values, widths) {
  return values.map((value, i) => String(value).padEnd(widths[i])).join(' | ');
}
const widths = [45, 15, 5, 5, 7, 7, 8];
console.log('Issue #3736 — offline file-compatibility matrix');
console.log('worktree: ' + ROOT);
console.log('');
console.log(line(['extension', 'Explorer/Drive', 'Mail', 'Docs', 'Sheets', 'Slides', 'Project'], widths));
console.log(line(['-'.repeat(45), '-'.repeat(15), '-'.repeat(5), '-'.repeat(5), '-'.repeat(7), '-'.repeat(7), '-'.repeat(8)], widths));
for (const row of actualMatrix) {
  console.log(line([row.label].concat(row.cells), widths));
}
console.log('');
console.log('Y  = accepted by the shipped extension policy/importer');
console.log('.  = refused (last extension must be on the endpoint allowlist)');
console.log('Y* = Mail has no extension allowlist (any attachment is accepted/relayed)');
console.log('Y! = accepted by the Project policy; the MPP importer returns MPP_NOT_SUPPORTED');
console.log('Docs/Sheets cells are their /api/*/import gates; Explorer "open" uses narrower handlers (see below).');
console.log('');

console.log('Exact policy evidence');
console.log('  Explorer/Drive  ' + loc(POLICY, 'const DRIVE_EXTENSIONS') + ' (DRIVE_EXTENSIONS), ' +
  loc(POLICY, 'static DRIVE_LIMITS') + ' (class), ' +
  loc(POLICY, 'if !extension.is_empty() && !limits.allows_extension') + ' (gate); ' +
  loc(DRIVE_WRITE, 'validate_upload(UploadClass::Drive') + ' (write handler); ' +
  loc(DRIVE_HTML, '<input type="file" id="file-input"') + ' (picker accept)');
console.log('  Mail            ' + loc(MAIL_COMPOSE, 'function attachFile()') + '-' +
  (loc(MAIL_COMPOSE, 'function attachFile()').split(':')[1] * 1 + 13) + ' (no accept=); ' +
  loc(MAIL_SEND, 'for attachment in &request.attachments') + ' (no validate_upload)');
console.log('  Docs            ' + loc(POLICY, 'static DOC_IMPORT_LIMITS') + '-' +
  (loc(POLICY, 'static DOC_IMPORT_LIMITS').split(':')[1] * 1 + 9) + ' (allowlist); ' +
  loc(DOCS_IMPORT, 'let upload = match upload_policy::validate_upload(') + ' (class); ' +
  loc(DOCS_IMPORT, 'let content = match format.as_str()') + ' (dispatch)');
console.log('  Sheets          ' + loc(POLICY, 'static SHEET_IMPORT_LIMITS') + ' (allowlist); ' +
  loc(SHEET_IMPORT, 'let upload = match upload_policy::validate_upload(') + ' (class); ' +
  loc(SHEET_PARSER, 'let mut worksheets = match detected') + ' (dispatch)');
console.log('  Slides          ' + loc(POLICY, 'static SLIDES_IMPORT_LIMITS') + ' (allowlist); ' +
  loc(SLIDES_IMPORT, 'let upload = match upload_policy::validate_upload(') + ' (class); ' +
  loc(SLIDES_IMPORT, 'let slides = match ext.as_str()') + ' (dispatch)');
console.log('  Project         ' + loc(POLICY, 'static PROJECT_IMPORT_LIMITS') + ' (allowlist); ' +
  loc(PROJECT_IMPORT, 'let upload = match upload_policy::validate_upload(') + ' (class); ' +
  loc(PROJECT_IMPORT, 'let format = match explicit_format') + ' (format); ' +
  loc(PROJECT_MPP, 'MPP_NOT_SUPPORTED') + ' (MPP no-op)');
console.log('  Explorer route  ' + loc(DRIVE_OPEN, 'let (app, url) = match ext') + ' (open-with mapping)');
console.log('  Docs open       ' + loc(DOCS_OPEN, 'pub async fn handle_open_from_drive') + ' (no validate_upload); ' +
  loc(DOCS_OPEN, '"docx" | "doc" | "odt" | "rtf"') + ' + ' +
  loc(DOC_GATE, 'pub fn accept_docx') + ' (DOCX magic only)');
console.log('  Sheets open     ' + loc(SHEET_LOAD, 'pub async fn handle_load_from_drive') + ' (no validate_upload); ' +
  loc(SHEET_LOAD, 'let worksheets = match ext.as_str()') + ' (xlsb/xlsm accepted)');
console.log('');

console.log('Missing / divergent policy');
console.log('  - Mail: no extension allowlist exists. The composer creates an <input type="file"> without accept= (' +
  loc(MAIL_COMPOSE, 'function attachFile()') + ') and the send path attaches any filename/MIME (' +
  loc(MAIL_SEND, 'for attachment in &request.attachments') + '). Every row is Y* by design.');
const pickerMissing = ['odt', 'ods', 'odp', 'xml', 'rtf', 'tsv'].filter((ext) => accept.indexOf('.' + ext) < 0);
console.log('  - Explorer picker accept= (' + loc(DRIVE_HTML, '<input type="file" id="file-input') + ') omits ' +
  pickerMissing.join(', ') + '; the server Drive policy accepts them, so only drag/drop/sync reaches them.');
console.log('  - Explorer open-with sends .doc to Docs and .ppt to Slides (' + loc(DRIVE_OPEN, 'let (app, url) = match ext') +
  '), but the Docs allowlist (' + loc(POLICY, 'static DOC_IMPORT_LIMITS') + ') and Slides allowlist (' +
  loc(POLICY, 'static SLIDES_IMPORT_LIMITS') + ') do not contain them: opening those files is refused.');
console.log('  - Explorer open-with has no route to Project (' + loc(DRIVE_OPEN, 'let (app, url) = match ext') +
  '). MPP/XML/CSV/JSON reach Project only through its own picker/API (' +
  loc(PROJECT_HTML, 'id="project-import-input"') + ').');
console.log('  - Drive "open" is not gated by the upload policy: Docs open-from-drive does not call validate_upload and only converts DOCX magic (' +
  loc(DOCS_OPEN, 'pub async fn handle_open_from_drive') + ', ' + loc(DOC_GATE, 'pub fn accept_docx') +
  '), so Explorer opening .odt/.rtf is refused although /api/docs/import accepts them. Sheets load-from-drive also skips validate_upload and accepts .xlsb/.xlsm (' +
  loc(SHEET_LOAD, 'let worksheets = match ext.as_str()') + '), which no UploadClass lists.');
console.log('  - Slides import accepts .md/.json (' + loc(POLICY, 'static SLIDES_IMPORT_LIMITS') +
  '), but Explorer routes .md/.json to the text editor (' + loc(DRIVE_OPEN, 'let (app, url) = match ext') +
  '); only .pptx reaches Slides through Explorer.');
console.log('  - .odp is accepted by Drive and refused by every importer; Slides has no odp arm (' +
  loc(SLIDES_IMPORT, 'let slides = match ext.as_str()') + '). .odp has no open-with route either.');
console.log('  - .mpp is accepted by Project but the importer returns MPP_NOT_SUPPORTED without parsing (' +
  loc(PROJECT_MPP, 'MPP_NOT_SUPPORTED') + ').');
console.log('  - .tsv is accepted only by Sheets; Drive and Project refuse it, and Explorer has no open route.');
console.log('');

for (const item of checks) {
  if (!item.ok) console.log('FAIL  ' + item.name + (item.detail ? ' — ' + item.detail : ''));
}
const passed = checks.filter((item) => item.ok).length;
const failed = checks.length - passed;
console.log('Drift checks: ' + checks.length + ' run, ' + passed + ' passed, ' + failed + ' failed');
if (failed > 0) {
  console.log('');
  console.log('RESULT: DRIFT DETECTED — update the snapshot in this test only for a deliberate policy change.');
  process.exitCode = 1;
} else {
  console.log('RESULT: matrix matches the shipped upload policy and importers.');
}
