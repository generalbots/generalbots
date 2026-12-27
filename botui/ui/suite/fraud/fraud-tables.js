"use strict";

window.GBFraudTables = function (t) {
  function cell(value) {
    return escapeHtml(String(value ?? '-'));
  }

  function tableHtml(headers, rows) {
    return '<table><thead><tr>' + headers.map(head => '<th>' + escapeHtml(head) + '</th>').join('') +
      '</tr></thead><tbody>' + rows.join('') + '</tbody></table>';
  }

  function formatCurrency(value, currency) {
    const number = Number(value ?? 0);
    if (!Number.isFinite(number)) return cell(value);
    return gbFormatCurrency(number, currency || 'BRL', 'pt-BR');
  }

  function formatDateTime(dateStr) {
    if (!dateStr) return '-';
    return gbFormatDateTime(new Date(dateStr), { locale: 'pt-BR' });
  }

  function score(row) {
    const number = Number(row.risk_score ?? row.score ?? 0);
    return Number.isFinite(number) ? number : 0;
  }

  function getRiskClass(score, level) {
    const normalized = String(level || '').toLowerCase();
    if (normalized === 'critical' || score >= 80) return 'high';
    if (normalized === 'high' || score >= 60) return 'high';
    if (normalized === 'medium' || score >= 30) return 'medium';
    return 'low';
  }

  function normalizeStatus(status) {
    const key = String(status || '').toLowerCase();
    const map = {
      approved: 'approved', aprovado: 'approved', allow: 'approved',
      review: 'review', revisao: 'review', flagged: 'review', flag: 'review', pending: 'review',
      blocked: 'blocked', bloqueado: 'blocked', block: 'blocked'
    };
    return map[key] || 'review';
  }

  function getStatusBadge(status) {
    const cls = normalizeStatus(status);
    const label = {
      approved: t('fraud-status-approved', 'Approved'),
      review: t('fraud-status-review', 'Review'),
      blocked: t('fraud-status-blocked', 'Blocked')
    };
    return `<span class="status-badge ${cls}">${cell(label[cls])}</span>`;
  }

  function conditionText(rule) {
    const cond = rule.condition_json ?? rule.condition ?? rule.condicao;
    if (typeof cond === 'string') return cond;
    if (cond && typeof cond === 'object' && cond.field && cond.op) {
      const value = Array.isArray(cond.value) ? cond.value.join(', ') : String(cond.value ?? '');
      return `${cond.field} ${cond.op} ${value}`;
    }
    return '-';
  }

  function transactions(data) {
    return tableHtml(
      [t('fraud-col-id', 'ID'), t('fraud-col-value', 'Value'), t('fraud-col-risk', 'Risk'),
        t('fraud-col-status', 'Status'), t('fraud-col-date', 'Date')],
      data.map(row => {
        const rowScore = score(row);
        const riskClass = getRiskClass(rowScore, row.risk_level);
        return '<tr>'
          + '<td>' + cell(row.id) + '</td>'
          + '<td>' + formatCurrency(row.amount ?? row.valor, row.currency) + '</td>'
          + '<td><div class="risk-bar"><div class="risk-fill ' + riskClass +
            '" style="width:' + Math.min(100, Math.max(0, rowScore)) + '%"></div></div>' +
            '<span class="risk-text">' + rowScore + '</span></td>'
          + '<td>' + getStatusBadge(row.status) + '</td>'
          + '<td>' + formatDateTime(row.timestamp || row.created_at) + '</td>'
          + '</tr>';
      })
    );
  }

  function rules(data) {
    return tableHtml(
      [t('fraud-col-name', 'Name'), t('fraud-col-condition', 'Condition'), t('fraud-col-action', 'Action'),
        t('fraud-col-priority', 'Priority'), t('fraud-col-active', 'Active')],
      data.map(rule => {
        const active = rule.is_active !== false && rule.enabled !== false;
        const action = rule.action ?? rule.acao ?? '-';
        const priority = rule.severity ?? rule.priority ?? rule.prioridade ?? '-';
        return '<tr>'
          + '<td>' + cell(rule.name ?? rule.nome) + '</td>'
          + '<td><code class="fraud-condition">' + cell(conditionText(rule)) + '</code></td>'
          + '<td>' + cell(action) + '</td>'
          + '<td>' + cell(priority) + '</td>'
          + '<td><label class="toggle-switch"><input type="checkbox" ' + (active ? 'checked' : '') +
            ' data-rule-id="' + cell(rule.id) + '" aria-label="' + cell(rule.name || rule.nome || t('fraud-col-active', 'Active')) + '" class="rule-toggle"><span class="toggle-slider"></span></label></td>'
          + '</tr>';
      })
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
          + '<td>' + cell(item.block_type ?? item.type ?? item.tipo) + '</td>'
          + '<td>' + cell(item.block_value ?? item.value ?? item.valor) + '</td>'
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
