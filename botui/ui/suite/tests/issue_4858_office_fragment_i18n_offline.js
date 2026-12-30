#!/usr/bin/env node
"use strict";
/* #4858 — Office HTMX fragments must use catalog keys + English fallbacks
   instead of hardcoded Portuguese strings, and every referenced key must be
   present in all shipped locales. */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const FRAGMENT_FILES = [
  "botserver/crates/botuifragments/src/ui_fragments/minutes_app.rs",
  "botserver/crates/botuifragments/src/ui_fragments/minutes_app_forms.rs",
  "botserver/crates/botuifragments/src/ui_fragments/minutes_meeting.rs",
  "botserver/crates/botuifragments/src/ui_fragments/timeclock.rs",
  "botserver/crates/botdocs/src/ui_fragments/mod.rs",
  "botserver/crates/botdocs/src/ui_fragments/modals.rs",
  "botserver/crates/botdocs/src/ui_fragments/sidebars.rs",
  "botserver/crates/botdocs/src/ui_fragments/toolbar.rs",
  "botserver/crates/botdocs/src/ui_fragments/panels/ai.rs",
  "botserver/crates/botdocs/src/ui_fragments/panels/notes_styles.rs",
  "botserver/crates/botdocs/src/ui_fragments/panels/review.rs",
  "botserver/crates/botdocs/src/ui_fragments/panels/toc_outline.rs",
  "botserver/crates/botslides/src/ui_fragments/mod.rs",
  "botserver/crates/botslides/src/ui_fragments/modals.rs",
  "botserver/crates/botslides/src/ui_fragments/sidebars.rs",
  "botserver/crates/botslides/src/ui_fragments/panels.rs",
  "botserver/crates/botslides/src/ui_fragments/themes.rs",
  "botserver/crates/botslides/src/ui_fragments/toolbar/slide_forms.rs",
  "botserver/crates/botslides/src/ui_fragments/toolbar/element_forms.rs",
];

const TOPIC_FILES = [
  "ui-common.ftl",
  "minutes.ftl",
  "timeclock.ftl",
  "docs-nav.ftl",
  "docs-review.ftl",
  "docs-layout.ftl",
  "slides-persistence.ftl",
  "slides-share.ftl",
  "slides-insert.ftl",
  "slides-animation.ftl",
  "slides-masters.ftl",
  "slides-outline.ftl",
];

function parseFtl(text) {
  const entries = [];
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (match) entries.push([match[1], match[2]]);
  }
  return new Map(entries);
}

function localeCatalogs() {
  const byLocale = new Map();
  for (const locale of LOCALES) {
    const dir = path.join(root, "botlib/locales", locale);
    const files = fs.readdirSync(dir).filter((name) => name.endsWith(".ftl")).sort();
    const entries = new Map();
    for (const file of files) {
      const parsed = parseFtl(fs.readFileSync(path.join(dir, file), "utf8"));
      for (const [key, value] of parsed) {
        if (!entries.has(key)) entries.set(key, { value, file });
      }
    }
    byLocale.set(locale, entries);
  }
  return byLocale;
}

const catalogs = localeCatalogs();
const en = catalogs.get("en");

function placeholders(value) {
  return Array.from(value.matchAll(/\{\s*\$?\s*([A-Za-z0-9_]+)\s*\}/g))
    .map((match) => match[1])
    .sort()
    .join(",");
}

/* The five slides export keys were referenced by the export form but absent
   from every locale catalog before #4858. */
const EXPORT_KEYS = [
  "slides-export-title",
  "slides-export-filename",
  "slides-export-filename-placeholder",
  "slides-export-format",
  "slides-export-download",
];
for (const locale of LOCALES) {
  const persistence = parseFtl(read(`botlib/locales/${locale}/slides-persistence.ftl`));
  for (const key of EXPORT_KEYS) {
    assert.ok(
      persistence.has(key) && persistence.get(key).trim().length > 0,
      `${locale}/slides-persistence.ftl carries non-empty ${key}`,
    );
  }
  for (const key of [
    "slides-save-continue-title",
    "slides-save-continue-body",
    "slides-save-and-continue",
  ]) {
    assert.ok(persistence.has(key), `${locale}/slides-persistence.ftl preserves #4776 key ${key}`);
  }
}
for (const key of EXPORT_KEYS) {
  assert.ok(en.has(key), `en catalog carries ${key}`);
}

/* Every static data-i18n attribute emitted by the scoped fragments must
   resolve in every locale. */
const dataI18nPattern = /\bdata-i18n(?:-(?!params\b)[a-z-]+)?="([a-z0-9][a-z0-9-]*)"/g;
const referencedKeys = new Set();
for (const rel of FRAGMENT_FILES) {
  const source = read(rel);
  for (const match of source.matchAll(dataI18nPattern)) {
    referencedKeys.add(match[1]);
  }
}
assert.ok(referencedKeys.size > 250, `scoped fragments reference the catalog (${referencedKeys.size} keys)`);
for (const key of Array.from(referencedKeys).sort()) {
  for (const locale of LOCALES) {
    const entry = catalogs.get(locale).get(key);
    assert.ok(entry, `${locale} catalog carries data-i18n key ${key}`);
    assert.ok(entry.value.trim().length > 0, `${locale} catalog has non-empty ${key}`);
  }
}

/* Keyed Rust helpers (`i18n_span`, `form_field_keyed`, `err_fragment_keyed`,
   dynamic AI action maps) pass catalog keys as string literals instead of
   markup attributes. Resolve every catalog-shaped literal in the scoped files,
   ignoring non-translation DOM ids/classes that share the app prefixes. */
const NON_CATALOG_STRINGS = new Set([
  "docs-ai-action",
  "docs-ai-form-host",
  "docs-ai-result",
  "slides-canvas-container",
  "slides-view",
]);
const literalKeyPattern = /"((?:docs|slides|minutes|timeclock|common|action|label)-[a-z0-9][a-z0-9-]*)"/g;
const helperKeys = new Set();
for (const rel of FRAGMENT_FILES) {
  const stripped = stripComments(read(rel));
  for (const match of stripped.matchAll(literalKeyPattern)) {
    if (!NON_CATALOG_STRINGS.has(match[1])) helperKeys.add(match[1]);
  }
}
assert.ok(helperKeys.size > 250, `scoped fragments reference helper keys (${helperKeys.size} keys)`);
for (const key of Array.from(helperKeys).sort()) {
  for (const locale of LOCALES) {
    const entry = catalogs.get(locale).get(key);
    assert.ok(entry, `${locale} catalog carries helper key ${key}`);
    assert.ok(entry.value.trim().length > 0, `${locale} catalog has non-empty ${key}`);
  }
}

/* Keyed helper calls take the same catalog keys through Rust string
   arguments; spot-check the shared error prefix and newly added keyed keys. */
const shells = read("botserver/crates/botuifragments/src/ui_fragments/shells.rs");
for (const helper of [
  "pub fn i18n_span(",
  "pub fn error_box_keyed(",
  "pub fn error_box_message_keyed(",
  "pub fn form_field_keyed(",
]) {
  assert.ok(shells.includes(helper), `botuifragments exposes ${helper}`);
}
for (const locale of LOCALES) {
  assert.ok(catalogs.get(locale).has("common-error-prefix"), `${locale} carries common-error-prefix`);
}

/* New keys were added to parity-clean topic catalogs; each edited topic file
   must keep identical key sets and placeholder signatures across locales. */
for (const topic of TOPIC_FILES) {
  const enEntries = parseFtl(read(`botlib/locales/en/${topic}`));
  const enKeys = Array.from(enEntries.keys()).sort();
  for (const locale of LOCALES.slice(1)) {
    const entries = parseFtl(read(`botlib/locales/${locale}/${topic}`));
    const keys = Array.from(entries.keys()).sort();
    assert.deepEqual(keys, enKeys, `${locale}/${topic} key parity`);
    for (const key of enKeys) {
      assert.equal(
        placeholders(entries.get(key)),
        placeholders(enEntries.get(key)),
        `${locale}/${topic} placeholder parity for ${key}`,
      );
    }
  }
}

/* No hardcoded Portuguese user-facing copy may remain in the scoped Rust
   fragments (comments and HTML comments are stripped first). */
function stripComments(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

const PORTUGUESE = [
  "Nenhum",
  "Nenhuma",
  "Erro:",
  "Salvar",
  "Fechar",
  "Abrir",
  "Adicionar",
  "Inserir",
  "Exportar",
  "Compartilhar",
  "Documento",
  "Título",
  "Conteúdo",
  "Reunião",
  "Ata",
  "Transcrição",
  "Participante",
  "Confirmado",
  "Recusado",
  "Talvez",
  "Justificativa",
  "Aprovado",
  "Concluída",
  "Atualizado",
  "Buscar",
  "Localizar",
  "Substituir",
  "Pré-visualização",
  "Escolher",
  "Tema",
  "Notas",
  "Apresentação",
  "Apresentações",
  "Padrão",
  "Pôr do Sol",
  "Meia-noite",
  "Vídeo",
  "Gráfico",
  "Tabela",
  "Imagem",
  "Texto",
  "Forma",
  "Criar",
  "Gerar",
  "Aplicar",
  "Cancelar",
  "Excluir",
  "Remover",
  "Editar",
  "Imprimir",
  "Pausa",
  "Entrada",
  "Saída",
  "Falta",
  "Atraso",
  "Motivo",
  "Anexo",
  "Enviar",
  "Voltar",
  "Próximo",
  "Anterior",
  "Você",
];
const portuguesePattern = new RegExp(
  `(?<![A-Za-zÀ-ÿ])(${PORTUGUESE.map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(?![A-Za-zÀ-ÿ])`,
);
for (const rel of FRAGMENT_FILES) {
  const source = stripComments(read(rel));
  for (const [index, line] of source.split(/\r?\n/).entries()) {
    const match = portuguesePattern.exec(line);
    assert.ok(!match, `${rel}:${index + 1} keeps Portuguese literal ${match && match[0]}`);
  }
}

/* Sheet server-side placeholders used to be hardcoded Portuguese in the
   toolbar fragment; they now come from the per-language sheet catalog. */
const sheetToolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
for (const literal of ["usuario@empresa.com", "Sim,Não,Talvez", "usuario@empresa", "Sim,Não"]) {
  assert.ok(!sheetToolbar.includes(literal), `sheet toolbar no longer hardcodes ${literal}`);
}
assert.ok(sheetToolbar.includes('form.share.email_placeholder'), "sheet toolbar uses email placeholder key");
assert.ok(sheetToolbar.includes('form.dv.values_placeholder'), "sheet toolbar uses values placeholder key");
const sheetI18n = read("botserver/crates/botsheet/src/ui_fragments/i18n.rs");
for (const key of ["form.share.email_placeholder", "form.dv.values_placeholder"]) {
  const occurrences = sheetI18n.split(`"${key}"`).length - 1;
  assert.ok(occurrences >= 2, `sheet EN/PT catalogs both carry ${key}`);
}

console.log(
  `issue 4858 office fragment i18n: PASS (${referencedKeys.size} keys, ${LOCALES.length} locales)`,
);
