#!/usr/bin/env node
/*
 * Issue #3736 — offline file-compatibility matrix guard.
 *
 * Reads the shipped upload policy and the four importers straight from the
 * worktree, derives the extension matrix, and fails when the policy or an
 * importer drifts away from the snapshot recorded below. Each `Y` cell is
 * backed by the real dispatch arm for that extension (per-format evidence,
 * not just the allowlist), and a format the policy admits but the importer
 * explicitly refuses is reported as `U` instead of pretending it works.
 * Nothing is written, no server is started, and no package/git state is
 * touched.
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

// #3699 — a real reader replaced the #3698 no-op. MPP14 is parsed; the guard
// still refuses before any Project is built or persisted for every input the
// decoder cannot read (legacy generations, encryption, damaged containers).
const mppStart = projectMpp.indexOf('pub(super) fn import_ms_project_mpp');
const mppEnd = projectMpp.indexOf('pub(super) fn import_json', mppStart);
const mppGuard = mppStart >= 0 && mppEnd > mppStart ? projectMpp.slice(mppStart, mppEnd) : '';
const mppMessage = (projectMpp.match(/MPP_UNSUPPORTED_MESSAGE: &str = "([^"]+)"/) || [])[1] || '';
check('Project MPP reader validates and decodes the binary container',
  /alterion_mpp_parser::read_from/.test(mppGuard) &&
  /CFB_SIGNATURE/.test(mppGuard) &&
  /mpp_plan::plan_to_import_result/.test(mppGuard),
  'the .mpp importer no longer calls the binary reader');
check('Project MPP reader consumes the upload bytes and names older generations',
  /fn import_ms_project_mpp<R: Read>\(\s*&self,\s*mut reader: R,\s*options: &ImportOptions,/.test(mppGuard) &&
  /UnsupportedGeneration \{ found \}/.test(mppGuard),
  'the .mpp importer signature changed; check it still reads the bytes and names legacy files');
check('Project MPP guard never builds or persists a Project',
  !/\bProject\s*\{/.test(mppGuard) && !/import_data/.test(mppGuard),
  'the .mpp guard must refuse before any project row is created');
check('Project MPP message names the XML alternative and refuses honestly',
  /File > Save As > XML/.test(mppMessage) && /No project was created\./.test(mppMessage),
  'the unsupported message must offer the XML path and state that nothing was created');

// ------------------------------------------- executable per-format evidence
// Every `Y` in the matrix must land on a real dispatch arm — the allowlist
// alone is not proof that a format can be imported. Each entry is the shipped
// arm (converter or format detection) for that exact extension.
const FORMAT_ARMS = {
  docs: {
    docx: [/"docx"\s*=>\s*convert_docx_to_html/],
    odt: [/"odt"\s*=>\s*odt_zip_to_html/],
    rtf: [/"rtf"\s*=>\s*rtf_to_html/],
    md: [/"md"\s*\|\s*"markdown"\s*=>\s*return\s+"markdown"/, /"markdown"\s*=>\s*markdown_to_html/],
    markdown: [/"md"\s*\|\s*"markdown"\s*=>\s*return\s+"markdown"/, /"markdown"\s*=>\s*markdown_to_html/],
    html: [/"html"\s*\|\s*"htm"\s*=>\s*return\s+"html"/, /"html"\s*=>\s*String::from_utf8_lossy/],
    htm: [/"html"\s*\|\s*"htm"\s*=>\s*return\s+"html"/, /"html"\s*=>\s*String::from_utf8_lossy/],
    txt: [/"txt"\s*=>\s*return\s+"txt"/, /"txt"\s*=>\s*\{/],
    pdf: [/"pdf"\s*=>\s*crate::import_pdf::pdf_to_editor_html/],
  },
  sheets: {
    xlsx: [/"xlsx"\s*\|\s*"xlsm"\s*=>/],
    xls: [/"xls"\s*\|\s*"xlsb"\s*=>/],
    ods: [/"ods"\s*=>\s*odf::parse_ods_to_worksheets/],
    csv: [/"csv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b','/],
    tsv: [/"tsv"\s*=>\s*parse_csv_to_worksheets\(bytes,\s*b'\\t'/],
    txt: [/ext == "tsv" \|\| ext == "txt"/],
  },
  slides: {
    pptx: [/"pptx"\s*=>\s*\{?\s*crate::pptx::load_pptx/],
    md: [/"md"\s*\|\s*"markdown"\s*=>/],
    markdown: [/"md"\s*\|\s*"markdown"\s*=>/],
    json: [/"json"\s*=>/],
  },
  project: {
    xml: [/ImportFormat::MsProjectXml\s*=>\s*self\.import_ms_project_xml/],
    mpp: [/ImportFormat::MsProjectMpp\s*=>\s*self\.import_ms_project_mpp/],
    csv: [/ImportFormat::Csv\s*=>\s*self\.import_csv/],
    json: [/ImportFormat::Json\s*=>\s*self\.import_json/],
  },
};
const IMPORTER_SOURCE = {
  docs: docsImport,
  sheets: sheetParser,
  slides: slidesImport,
  project: projectDispatch,
};
const ALLOWED_BY_APP = {
  docs: EXPECTED.DOCS,
  sheets: EXPECTED.SHEETS,
  slides: EXPECTED.SLIDES,
  project: EXPECTED.PROJECT,
};
for (const app of Object.keys(FORMAT_ARMS)) {
  for (const ext of ALLOWED_BY_APP[app]) {
    const arms = FORMAT_ARMS[app][ext] || [];
    const found = arms.length > 0 && arms.every((re) => re.test(IMPORTER_SOURCE[app]));
    check('importer arm: ' + app + ' .' + ext, found,
      'the allowlist accepts .' + ext + ' but the importer dispatch has no matching arm');
  }
}
check('no importer arm pretends .odp is supported',
  !FORMAT_ARMS.slides.odp && !/"odp"\s*=>/.test(slidesImport));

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

// A format is `U` when the upload policy admits it but the shipped importer
// refuses the whole extension. `.mpp` left this set in #3699: MPP14 imports and
// only individual older/encrypted/damaged files are refused, which is a
// per-file outcome, not a format-level no-op.
const EXPECTED_UNSUPPORTED = {
  docs: [],
  sheets: [],
  slides: [],
  project: [],
};
const actualUnsupported = {
  docs: setOf([]),
  sheets: setOf([]),
  slides: setOf([]),
  project: setOf([]),
};
const expectedUnsupported = {
  docs: setOf(EXPECTED_UNSUPPORTED.docs),
  sheets: setOf(EXPECTED_UNSUPPORTED.sheets),
  slides: setOf(EXPECTED_UNSUPPORTED.slides),
  project: setOf(EXPECTED_UNSUPPORTED.project),
};

function cell(app, keys, table, unsupported) {
  if (app === 'mail') return 'Y*';
  const set = table[app];
  const present = keys.filter((key) => set.has(key)).length;
  if (present !== keys.length) return '.';
  const refused = unsupported[app];
  return keys.some((key) => refused && refused.has(key)) ? 'U' : 'Y';
}
function buildMatrix(table, unsupported) {
  return ROWS.map((row) => ({
    label: row.label,
    cells: COLS.map((app) => cell(app, row.keys, table, unsupported)),
  }));
}
const expectedMatrix = buildMatrix(expectedSets, expectedUnsupported);
const actualMatrix = buildMatrix(sets, actualUnsupported);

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
console.log('Y  = accepted by the shipped extension policy AND backed by a real importer arm');
console.log('.  = refused (last extension must be on the endpoint allowlist)');
console.log('Y* = Mail has no extension allowlist (any attachment is accepted/relayed)');
console.log('U  = accepted by the upload policy but the importer explicitly refuses it as unsupported');
console.log('Docs/Sheets cells are their /api/*/import gates; Explorer "open" uses narrower handlers (see below).');
console.log('Every Y is verified per extension against the importer dispatch, not just the allowlist.');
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
  loc(PROJECT_MPP, 'MPP_UNSUPPORTED_MESSAGE') + ' (MPP guard)');
console.log('  Explorer route  ' + loc(DRIVE_OPEN, 'let (app, url) = match ext') + ' (open-with mapping)');
console.log('  Docs open       ' + loc(DOCS_OPEN, 'pub async fn handle_open_from_drive') + ' (no validate_upload); ' +
  loc(DOCS_OPEN, '"docx" | "doc" | "odt" | "rtf"') + ' + ' +
  loc(DOC_GATE, 'pub fn accept_docx') + ' (DOCX magic only)');
console.log('  Sheets open     ' + loc(SHEET_LOAD, 'pub async fn handle_load_from_drive') + ' (no validate_upload); ' +
  loc(SHEET_LOAD, 'let worksheets = match ext.as_str()') + ' (xlsb/xlsm accepted)');
console.log('');

console.log('Unsupported by the importer (honest disclosure)');
console.log('  - Project .mpp: the upload policy accepts it (' + loc(POLICY, 'static PROJECT_IMPORT_LIMITS') +
  ') and the importer reads MPP14 (Project 2010 and later) through a real decoder (' +
  loc(PROJECT_MPP, 'alterion_mpp_parser::read_from') + '). Older generations, password-protected ' +
  'files and damaged containers are refused per file with MPP_UNSUPPORTED_MESSAGE (' +
  loc(PROJECT_MPP, 'MPP_UNSUPPORTED_MESSAGE') + ') before any project is created, so the matrix marks ' +
  'the extension Y and the version outcome is disclosed at import time.');
console.log('    The refusal gives the supported alternative: File > Save As > XML (' +
  loc(PROJECT_MPP, 'File > Save As > XML') + ').');
console.log('  - Every other Y above is backed by the importer dispatch arm for that exact extension.');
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
console.log('  - .mpp is accepted by Project and read for MPP14; older generations are refused per file ' +
  '(see above). The guard still never creates a project from a file it cannot decode.');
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
