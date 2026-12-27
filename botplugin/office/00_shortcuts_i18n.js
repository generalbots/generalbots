/*
 * Localized clipboard/shortcut status strings for the office assistant (#4800).
 * Merged into GBOfficeI18n.CATALOGS at content-script load time.
 */
(function (global) {
  "use strict";

  var i18n = global.GBOfficeI18n;
  if (!i18n || !i18n.CATALOGS) return;

  var EXTRA = {
    en: {
      "office-status-cut": "Selection cut.",
      "office-status-pasted": "Pasted into the selection.",
      "office-status-paste-failed": "Could not paste here. Native paste was left unchanged.",
      "office-status-shortcut-unavailable": "This shortcut is not available for this action."
    },
    it: {
      "office-status-cut": "Selezione tagliata.",
      "office-status-pasted": "Incollato nella selezione.",
      "office-status-paste-failed": "Impossibile incollare qui. L'incolla nativo è rimasto invariato.",
      "office-status-shortcut-unavailable": "Questa scorciatoia non è disponibile per questa azione."
    },
    ru: {
      "office-status-cut": "Выделение вырезано.",
      "office-status-pasted": "Вставлено в выделение.",
      "office-status-paste-failed": "Не удалось вставить сюда. Обычная вставка осталась без изменений.",
      "office-status-shortcut-unavailable": "Этот ярлык недоступен для этого действия."
    },
    "pt-BR": {
      "office-status-cut": "Seleção cortada.",
      "office-status-pasted": "Colado na seleção.",
      "office-status-paste-failed": "Não foi possível colar aqui. A colagem nativa não foi alterada.",
      "office-status-shortcut-unavailable": "Este atalho não está disponível para esta ação."
    },
    es: {
      "office-status-cut": "Selección cortada.",
      "office-status-pasted": "Pegado en la selección.",
      "office-status-paste-failed": "No se pudo pegar aquí. El pegado nativo no se modificó.",
      "office-status-shortcut-unavailable": "Este atajo no está disponible para esta acción."
    },
    fr: {
      "office-status-cut": "Sélection coupée.",
      "office-status-pasted": "Collé dans la sélection.",
      "office-status-paste-failed": "Impossible de coller ici. Le collage natif reste inchangé.",
      "office-status-shortcut-unavailable": "Ce raccourci n'est pas disponible pour cette action."
    },
    de: {
      "office-status-cut": "Auswahl ausgeschnitten.",
      "office-status-pasted": "In die Auswahl eingefügt.",
      "office-status-paste-failed": "Hier konnte nicht eingefügt werden. Das native Einfügen blieb unverändert.",
      "office-status-shortcut-unavailable": "Diese Tastenkombination ist für diese Aktion nicht verfügbar."
    },
    ja: {
      "office-status-cut": "選択範囲を切り取りました。",
      "office-status-pasted": "選択範囲に貼り付けました。",
      "office-status-paste-failed": "ここに貼り付けできませんでした。ネイティブの貼り付けはそのままです。",
      "office-status-shortcut-unavailable": "このショートカットはこの操作では使用できません。"
    },
    ko: {
      "office-status-cut": "선택 내용을 잘라냈습니다.",
      "office-status-pasted": "선택 영역에 붙여넣었습니다.",
      "office-status-paste-failed": "여기에 붙여넣을 수 없습니다. 기본 붙여넣기는 그대로 유지됩니다.",
      "office-status-shortcut-unavailable": "이 단축키는 이 작업에 사용할 수 없습니다."
    },
    "zh-CN": {
      "office-status-cut": "已剪切选区。",
      "office-status-pasted": "已粘贴到选区。",
      "office-status-paste-failed": "无法在此粘贴。原生粘贴保持不变。",
      "office-status-shortcut-unavailable": "此快捷键不可用于该操作。"
    }
  };

  Object.keys(EXTRA).forEach(function (locale) {
    var table = i18n.CATALOGS[locale] || (i18n.CATALOGS[locale] = {});
    Object.keys(EXTRA[locale]).forEach(function (key) {
      table[key] = EXTRA[locale][key];
    });
  });
})(globalThis);
