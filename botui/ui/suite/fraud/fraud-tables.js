"use strict";

window.GBFraudTables = function (t) {
  function cell(value) {
    return escapeHtml(String(value ?? '-'));
  }

  function tableHtml(headers, rows) {
    return '<table><thead><tr>' + headers.map(head => '<th>' + escapeHtml(head) + '</th>').join('') +
      '</tr></thead><tbody>' + rows.join('') + '</tbody></table>';
  }

  function formatCurrency(value) {
    return gbFormatCurrency(value, 'BRL', 'pt-BR');
  }

  function formatDateTime(dateStr) {
    if (!dateStr) return '-';
    return gbFormatDateTime(new Date(dateStr), { locale: 'pt-BR' });
  }

  function score(row) {
    const number = Number(row.risk_score ?? row.score ?? 0);
    return Number.isFinite(number) ? number : 0;
  }

  function getRiskClass(score) {
    if (score >= 70) return 'high';
    if (score >= 40) return 'medium';
    return 'low';
  }

  function getStatusBadge(status) {
    const map = { approved: 'approved', aprovado: 'approved', review: 'review', revisao: 'review', blocked: 'blocked', bloqueado: 'blocked' };
    const normalized = String(status == null ? '' : status).trim().toLowerCase();
    const canonical = map[normalized] || 'review';
    const label = {
      approved: t('fraud-status-approved', 'Approved'),
      review: t('fraud-status-review', 'Review'),
      blocked: t('fraud-status-blocked', 'Blocked')
    };
    return `<span class="status-badge ${canonical}">${cell(label[canonical])}</span>`;
  }

  function transactions(data) {
    return tableHtml(
      [t('fraud-col-id', 'ID'), t('fraud-col-value', 'Value'), t('fraud-col-risk', 'Risk'),
        t('fraud-col-status', 'Status'), t('fraud-col-date', 'Date')],
      data.map(row => '<tr>'
        + '<td>' + cell(row.id) + '</td>'
        + '<td>' + formatCurrency(row.amount ?? row.valor) + '</td>'
        + '<td><div class="risk-bar"><div class="risk-fill ' + getRiskClass(score(row)) +
          '" style="width:' + Math.min(100, Math.max(0, score(row))) + '%"></div></div>' +
          '<span class="risk-text">' + score(row) + '</span></td>'
        + '<td>' + getStatusBadge(row.status) + '</td>'
        + '<td>' + formatDateTime(row.timestamp || row.created_at) + '</td>'
        + '</tr>')
    );
  }

  function rules(data) {
    return tableHtml(
      [t('fraud-col-name', 'Name'), t('fraud-col-condition', 'Condition'), t('fraud-col-action', 'Action'),
        t('fraud-col-priority', 'Priority'), t('fraud-col-active', 'Active')],
      data.map(rule => '<tr>'
        + '<td>' + cell(rule.name ?? rule.nome) + '</td>'
        + '<td><code class="fraud-condition">' +
          cell(rule.condition ?? rule.condicao) + '</code></td>'
        + '<td>' + cell(rule.action ?? rule.acao) + '</td>'
        + '<td>' + cell(rule.priority ?? rule.prioridade) + '</td>'
        + '<td><label class="toggle-switch"><input type="checkbox" ' + (rule.enabled !== false ? 'checked' : '') +
          ' data-rule-id="' + cell(rule.id) + '" aria-label="' + cell(rule.name || rule.nome || t('fraud-col-active', 'Active')) + '" class="rule-toggle"><span class="toggle-slider"></span></label></td>'
        + '</tr>')
    );
  }

  function blocklist(data, pendingBlocklistRemovals) {
    return tableHtml(
      [t('fraud-col-type', 'Type'), t('fraud-col-value', 'Value'), t('fraud-col-reason', 'Reason'),
        t('fraud-col-date', 'Date'), t('fraud-col-actions', 'Actions')],
      data.map(item => {
        const blockId = String(item.id);
        const pending = pendingBlocklistRemovals.has(blockId);
        return '<tr data-blocklist-row="' + escapeHtml(blockId) + '">'
          + '<td>' + cell(item.type ?? item.tipo) + '</td>'
          + '<td>' + cell(item.value ?? item.valor) + '</td>'
          + '<td>' + cell(item.reason ?? item.motivo) + '</td>'
          + '<td>' + formatDateTime(item.created_at || item.timestamp) + '</td>'
          + '<td><button class="btn btn-danger btn-sm" data-delete-block="' + escapeHtml(blockId) + '"' +
            (pending ? ' disabled aria-busy="true"' : '') + '>' + escapeHtml(t('fraud-remove', 'Remove')) + '</button></td>'
          + '</tr>';
      })
    );
  }

  function focusBlocklistAction(root, blockId, index) {
    const container = root.querySelector('#blocklistTableContainer');
    if (!container) return;
    const buttons = Array.from(container.querySelectorAll('[data-delete-block]'));
    if (blockId == null && !Number.isInteger(index)) return;
    const target = buttons.find(button => button.dataset.deleteBlock === String(blockId)) ||
      (Number.isInteger(index) ? buttons[Math.min(index, buttons.length - 1)] : null) ||
      container.querySelector('.empty-state');
    if (!target) return;
    if (target.classList.contains('empty-state')) target.tabIndex = -1;
    target.focus();
  }

  return { tableHtml, transactions, rules, blocklist, focusBlocklistAction };
};
