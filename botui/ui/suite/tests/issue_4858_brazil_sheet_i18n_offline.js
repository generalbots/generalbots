#!/usr/bin/env node
"use strict";
/* #4858 — Residual adjacent i18n contract for Brazilian tax compliance
   fragments and sheet placeholders: every scoped key resolves in all shipped
   locales, edited topic catalogs stay in parity, and no Portuguese fallback
   copy remains hardcoded in the scoped files. */

const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const root = path.resolve(__dirname, "../../../../");
const read = (rel) => fs.readFileSync(path.join(root, rel), "utf8");

const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const SCOPED_FILES = [
  "botserver/crates/botuifragments/src/ui_fragments/brazil.rs",
  "botserver/crates/botuifragments/src/ui_fragments/brazil_history.html",
  "botui/ui/suite/brazil/brazil.html",
  "botui/ui/suite/brazil/brazil.js",
  "botserver/crates/botsheet/src/ui_fragments/panels.rs",
  "botserver/crates/botsheet/src/ui_fragments/toolbar.rs",
];

const TOPIC_FILES = [
  "suite-apps-extra.ftl",
  "apps.ftl",
  "ui-common.ftl",
  "ui-hardcoded-backlog.ftl",
];

const BRAZIL_KEYS = [
  "brazil-kpi-nfe-issued",
  "brazil-kpi-revenue",
  "brazil-events-title",
  "brazil-alerts-title",
  "brazil-col-series",
  "brazil-col-emitter",
  "brazil-col-recipient",
  "brazil-col-service-code",
  "brazil-col-provider",
  "brazil-col-sender",
  "brazil-col-modality",
  "brazil-col-period",
  "brazil-empty-mdfe",
  "brazil-empty-sped",
  "brazil-sefaz-pr-unstable",
  "brazil-environment-label",
  "brazil-env-production",
  "brazil-certificate-label",
  "brazil-certificate-expires-days",
  "brazil-event-nfe-authorized",
  "brazil-event-cte-issued",
  "brazil-event-nfse-processed",
  "brazil-event-sped-generated",
  "brazil-alert-nfe-pending",
  "brazil-alert-cert-expiring",
  "brazil-alert-sefaz-intermittent",
  "brazil-nfe-created",
  "brazil-nfe-authorized",
  "brazil-cte-created",
  "brazil-nfse-created",
  "brazil-validation-valid",
  "brazil-validation-invalid",
  "brazil-validation-unknown-kind",
  "brazil-validation-cnpj-length",
  "brazil-validation-cnpj-repeated",
  "brazil-validation-cnpj-empty",
  "brazil-validation-valid-value",
  "brazil-validation-cpf-length",
  "brazil-validation-cep-length",
  "brazil-validation-nfe-key-length",
  "brazil-validation-nfe-key-valid",
  "brazil-nfe-count",
  "brazil-history-search-placeholder",
];

const SHEET_KEYS = ["sheet-dv-min", "sheet-dv-max", "sheet-error-missing-id"];

function parseFtl(text) {
  const entries = new Map();
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (match && !entries.has(match[1])) entries.set(match[1], match[2]);
  }
  return entries;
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

function placeholders(value) {
  return Array.from(value.matchAll(/\{\s*\$?\s*([A-Za-z0-9_]+)\s*\}/g))
    .map((match) => match[1])
    .sort()
    .join(",");
}

function stripComments(source) {
  return source
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/<!--[\s\S]*?-->/g, "")
    .replace(/(^|[^:])\/\/[^\n]*/g, "$1");
}

const catalogs = localeCatalogs();

/* Every key referenced by the scoped files must resolve in every locale. */
const referencedKeys = new Set();
for (const rel of SCOPED_FILES) {
  const source = stripComments(read(rel));
  const patterns = [
    /\bdata-i18n(?:-(?:placeholder|title|aria-label))?="([a-z0-9][a-z0-9-]*)"/g,
    /\b(?:tr|gbT)\(\s*"([a-z0-9][a-z0-9-]*)"/g,
    /\bi18n_span\(\s*"([a-z0-9][a-z0-9-]*)"/g,
  ];
  for (const pattern of patterns) {
    for (const match of source.matchAll(pattern)) referencedKeys.add(match[1]);
  }
}
for (const key of [...referencedKeys].sort()) {
  for (const locale of LOCALES) {
    const entry = catalogs.get(locale).get(key);
    assert.ok(entry, `${locale} catalog carries referenced key ${key}`);
    assert.ok(entry.value.trim().length > 0, `${locale} catalog has non-empty ${key}`);
  }
}

/* New keys are carried explicitly by all ten locales with matching placeholders. */
for (const locale of LOCALES) {
  const extra = parseFtl(read(`botlib/locales/${locale}/suite-apps-extra.ftl`));
  const backlog = parseFtl(read(`botlib/locales/${locale}/ui-hardcoded-backlog.ftl`));
  for (const key of BRAZIL_KEYS) {
    assert.ok(extra.has(key), `${locale}/suite-apps-extra.ftl carries ${key}`);
    assert.ok(extra.get(key).trim().length > 0, `${locale}/suite-apps-extra.ftl has non-empty ${key}`);
  }
  for (const key of SHEET_KEYS) {
    assert.ok(backlog.has(key), `${locale}/ui-hardcoded-backlog.ftl carries ${key}`);
    assert.ok(backlog.get(key).trim().length > 0, `${locale}/ui-hardcoded-backlog.ftl has non-empty ${key}`);
  }
}
for (const key of BRAZIL_KEYS) {
  const enValue = parseFtl(read("botlib/locales/en/suite-apps-extra.ftl")).get(key);
  for (const locale of LOCALES.slice(1)) {
    const value = parseFtl(read(`botlib/locales/${locale}/suite-apps-extra.ftl`)).get(key);
    assert.equal(
      placeholders(value),
      placeholders(enValue),
      `${locale}/suite-apps-extra.ftl placeholder parity for ${key}`,
    );
  }
}

/* Edited topic catalogs keep identical key sets and placeholder signatures. */
for (const topic of TOPIC_FILES) {
  const enEntries = parseFtl(read(`botlib/locales/en/${topic}`));
  const enKeys = [...enEntries.keys()].sort();
  for (const locale of LOCALES.slice(1)) {
    const entries = parseFtl(read(`botlib/locales/${locale}/${topic}`));
    assert.deepEqual([...entries.keys()].sort(), enKeys, `${locale}/${topic} key parity`);
    for (const key of enKeys) {
      assert.equal(
        placeholders(entries.get(key)),
        placeholders(enEntries.get(key)),
        `${locale}/${topic} placeholder parity for ${key}`,
      );
    }
  }
}

/* Specific residual findings. */
const brazilRs = read("botserver/crates/botuifragments/src/ui_fragments/brazil.rs");
assert.ok(
  brazilRs.includes('data-i18n="tax-nfe-pending">NF-e saved as pending — authorization is unavailable in this build</p>'),
  "tax-nfe-pending fallback is English",
);
const sheetToolbar = read("botserver/crates/botsheet/src/ui_fragments/toolbar.rs");
assert.ok(sheetToolbar.includes('data-i18n="sheet-dv-min"'), "sheet Min uses data-i18n key");
assert.ok(sheetToolbar.includes('data-i18n="sheet-dv-max"'), "sheet Max uses data-i18n key");
assert.ok(!sheetToolbar.includes(">Min\n"), "sheet toolbar does not hardcode Min label");
assert.ok(!sheetToolbar.includes(">Max\n"), "sheet toolbar does not hardcode Max label");
const sheetPanels = read("botserver/crates/botsheet/src/ui_fragments/panels.rs");
assert.ok(sheetPanels.includes('"sheet-error-missing-id"'), "sheet missing-id error uses catalog key");
assert.ok(sheetPanels.includes('"Missing id"'), "sheet missing-id fallback is English");
assert.ok(!sheetPanels.includes("id ausente"), "sheet missing-id no longer hardcodes Portuguese");

/* No hardcoded Portuguese copy may remain in the scoped files. */
const PORTUGUESE = [
  "Nenhum", "Nenhuma", "Carregando", "Buscar", "Tipo", "Valor", "Data", "Número",
  "Série", "Emissor", "Destinatário", "Remetente", "Modalidade", "Período", "Criado",
  "Produção", "instável", "Ambiente", "Certificado", "vence", "dias", "Atualizar",
  "autorizada", "autorização", "emitida", "emitido", "emitidas", "processada", "gerada",
  "gerado", "pendentes", "agendar", "renovação", "intermitente", "tentar", "novamente",
  "criada", "criado", "aguardando", "desconhecido", "Válido", "Inválido", "Válida",
  "válido", "válida", "dígitos", "recebido", "repetidos", "vazio", "Chave", "acesso",
  "Faturamento", "Eventos", "recentes", "Alertas", "fiscais", "Visão", "Geral",
  "Histórico", "Validadores", "Configurações", "Validador", "rápido", "Validar",
  "Exportar", "Anterior", "Próximo", "Todos", "tipos", "Calendário", "Salvar", "Fechar",
  "Abrir", "Adicionar", "Inserir", "Compartilhar", "Documento", "Título", "Conteúdo",
  "Reunião", "Ata", "Transcrição", "Participante", "Confirmado", "Recusado", "Talvez",
  "Justificativa", "Aprovado", "Concluída", "Atualizado", "Localizar", "Substituir",
  "Pré-visualização", "Escolher", "Tema", "Notas", "Apresentação", "Apresentações",
  "Padrão", "Vídeo", "Gráfico", "Tabela", "Imagem", "Texto", "Forma", "Criar", "Gerar",
  "Aplicar", "Cancelar", "Excluir", "Remover", "Editar", "Imprimir", "Pausa", "Entrada",
  "Saída", "Falta", "Atraso", "Motivo", "Anexo", "Enviar", "Voltar", "Você",
];
const portuguesePattern = new RegExp(
  `(?<![A-Za-zÀ-ÿ])(${PORTUGUESE.map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")).join("|")})(?![A-Za-zÀ-ÿ])`,
);
for (const rel of SCOPED_FILES) {
  const source = stripComments(read(rel));
  for (const [index, line] of source.split(/\r?\n/).entries()) {
    const match = portuguesePattern.exec(line);
    assert.ok(!match, `${rel}:${index + 1} keeps Portuguese literal ${match && match[0]}`);
  }
}

/* English fallback copy stays aligned with the English catalog. */
const en = catalogs.get("en");
for (const [rel, key, fallback] of [
  ["botui/ui/suite/brazil/brazil.html", "brazil-title", "Brazilian tax compliance"],
  ["botui/ui/suite/brazil/brazil.html", "brazil-loading-overview", "Loading overview…"],
  ["botui/ui/suite/brazil/brazil.html", "brazil-validate", "Validate"],
  ["botserver/crates/botuifragments/src/ui_fragments/brazil_history.html", "action-search", "Search"],
  ["botserver/crates/botuifragments/src/ui_fragments/brazil_history.html", "action-next", "Next"],
  ["botui/ui/suite/brazil/brazil.js", "brazil-service-unavailable", "The tax service did not answer. Nothing was submitted."],
]) {
  assert.ok(read(rel).includes(fallback), `${rel} uses English fallback for ${key}`);
  assert.ok(en.has(key), `en catalog carries ${key}`);
}

console.log(
  `issue 4858 brazil/sheet i18n: PASS (${referencedKeys.size} keys, ${LOCALES.length} locales)`,
);
