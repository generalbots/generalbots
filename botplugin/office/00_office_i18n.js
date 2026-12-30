/*
 * Additional localized strings for office status, options and popup (#4798).
 * Merged into GBOfficeI18n.CATALOGS at load time. No document content here.
 */
(function (global) {
  "use strict";

  var i18n = global.GBOfficeI18n;
  if (!i18n || !i18n.CATALOGS) return;

  var EXTRA = {
    en: {
      "office-status-selection-unreadable": "This page does not expose a readable selection here. Nothing was sent; copy the text you need instead.",
      "office-status-auth-required": "Sign in on this site or configure the server URL and token in the extension options, then try again. Nothing was changed.",
      "office-status-apply-non-undoable": "This editor cannot apply the change with undo support, so nothing was changed. Copy the result instead.",
      "office-options-title": "Docs, Sheets & Slides",
      "office-options-hint": "Adds a selection assistant to Docs, Sheets and Slides. Native Ctrl/Cmd+C, V, X and editing shortcuts stay untouched. Clipboard content is never read automatically, and nothing is sent until you choose an action.",
      "office-options-master-label": "Enable office assistant",
      "office-options-master-hint": "Master toggle for Docs, Sheets and Slides",
      "office-options-docs-hint": "Selection assistant on document pages",
      "office-options-sheets-hint": "Selection assistant and spreadsheet helpers",
      "office-options-slides-hint": "Selection assistant and slide helpers",
      "office-options-language-label": "Translation target language",
      "office-options-auth-note": "Suite pages use your browser sign-in. External and Google pages use the server URL and token configured in this extension.",
      "office-popup-label": "Office Assistant",
      "office-popup-hint": "Docs, Sheets & Slides selection helper"
    },
    it: {
      "office-status-selection-unreadable": "Questa pagina non espone qui una selezione leggibile. Nulla è stato inviato; copia il testo necessario.",
      "office-status-auth-required": "Accedi su questo sito o configura URL del server e token nelle opzioni dell'estensione, poi riprova. Nulla è stato modificato.",
      "office-status-apply-non-undoable": "Questo editor non può applicare la modifica con supporto Annulla, quindi nulla è stato modificato. Copia il risultato.",
      "office-options-title": "Documenti, Fogli e Diapositive",
      "office-options-hint": "Aggiunge un assistente di selezione a Documenti, Fogli e Diapositive. Le scorciatoie native Ctrl/Cmd+C, V, X e di modifica restano invariate. Gli appunti non vengono mai letti automaticamente e nulla viene inviato finché non scegli un'azione.",
      "office-options-master-label": "Abilita assistente office",
      "office-options-master-hint": "Interruttore principale per Documenti, Fogli e Diapositive",
      "office-options-docs-hint": "Assistente di selezione nelle pagine di documenti",
      "office-options-sheets-hint": "Assistente di selezione e strumenti per fogli",
      "office-options-slides-hint": "Assistente di selezione e strumenti per diapositive",
      "office-options-language-label": "Lingua di destinazione della traduzione",
      "office-options-auth-note": "Le pagine suite usano l'accesso del browser. Le pagine esterne e Google usano l'URL del server e il token configurati in questa estensione.",
      "office-popup-label": "Assistente office",
      "office-popup-hint": "Assistente di selezione per Documenti, Fogli e Diapositive"
    },
    ru: {
      "office-status-selection-unreadable": "Эта страница не предоставляет читаемое выделение. Ничего не отправлено; скопируйте нужный текст вручную.",
      "office-status-auth-required": "Войдите на этот сайт или укажите URL сервера и токен в настройках расширения, затем повторите. Ничего не изменено.",
      "office-status-apply-non-undoable": "Этот редактор не может применить изменение с поддержкой отмены, поэтому ничего не изменено. Скопируйте результат.",
      "office-options-title": "Документы, Таблицы и Слайды",
      "office-options-hint": "Добавляет помощника выделения в Документы, Таблицы и Слайды. Стандартные сочетания Ctrl/Cmd+C, V, X и редактирования не затрагиваются. Буфер обмена никогда не читается автоматически, и ничего не отправляется без выбранного действия.",
      "office-options-master-label": "Включить офисный помощник",
      "office-options-master-hint": "Общий переключатель для Документов, Таблиц и Слайдов",
      "office-options-docs-hint": "Помощник выделения на страницах документов",
      "office-options-sheets-hint": "Помощник выделения и инструменты для таблиц",
      "office-options-slides-hint": "Помощник выделения и инструменты для слайдов",
      "office-options-language-label": "Целевой язык перевода",
      "office-options-auth-note": "Страницы suite используют вход браузера. Внешние страницы и страницы Google используют URL сервера и токен из настроек расширения.",
      "office-popup-label": "Офисный помощник",
      "office-popup-hint": "Помощник выделения для Документов, Таблиц и Слайдов"
    },
    "pt-BR": {
      "office-status-selection-unreadable": "Esta página não expõe uma seleção legível aqui. Nada foi enviado; copie o texto necessário.",
      "office-status-auth-required": "Faça login neste site ou configure a URL do servidor e o token nas opções da extensão e tente novamente. Nada foi alterado.",
      "office-status-apply-non-undoable": "Este editor não pode aplicar a alteração com suporte a desfazer, então nada foi alterado. Copie o resultado.",
      "office-options-title": "Documentos, Planilhas e Slides",
      "office-options-hint": "Adiciona um assistente de seleção a Documentos, Planilhas e Slides. Atalhos nativos Ctrl/Cmd+C, V, X e de edição ficam intactos. A área de transferência nunca é lida automaticamente e nada é enviado até você escolher uma ação.",
      "office-options-master-label": "Ativar assistente office",
      "office-options-master-hint": "Controle mestre para Documentos, Planilhas e Slides",
      "office-options-docs-hint": "Assistente de seleção em páginas de documentos",
      "office-options-sheets-hint": "Assistente de seleção e ferramentas de planilha",
      "office-options-slides-hint": "Assistente de seleção e ferramentas de slides",
      "office-options-language-label": "Idioma de destino da tradução",
      "office-options-auth-note": "Páginas suite usam o login do navegador. Páginas externas e do Google usam a URL do servidor e o token configurados nesta extensão.",
      "office-popup-label": "Assistente office",
      "office-popup-hint": "Assistente de seleção para Documentos, Planilhas e Slides"
    },
    es: {
      "office-status-selection-unreadable": "Esta página no expone una selección legible aquí. No se envió nada; copia el texto que necesites.",
      "office-status-auth-required": "Inicia sesión en este sitio o configura la URL del servidor y el token en las opciones de la extensión y vuelve a intentarlo. No se cambió nada.",
      "office-status-apply-non-undoable": "Este editor no puede aplicar el cambio con soporte de deshacer, así que no se cambió nada. Copia el resultado.",
      "office-options-title": "Documentos, Hojas y Diapositivas",
      "office-options-hint": "Añade un asistente de selección a Documentos, Hojas y Diapositivas. Los atajos nativos Ctrl/Cmd+C, V, X y de edición no se alteran. El portapapeles nunca se lee automáticamente y no se envía nada hasta que eliges una acción.",
      "office-options-master-label": "Activar asistente office",
      "office-options-master-hint": "Interruptor principal para Documentos, Hojas y Diapositivas",
      "office-options-docs-hint": "Asistente de selección en páginas de documentos",
      "office-options-sheets-hint": "Asistente de selección y herramientas de hoja",
      "office-options-slides-hint": "Asistente de selección y herramientas de diapositiva",
      "office-options-language-label": "Idioma de destino de la traducción",
      "office-options-auth-note": "Las páginas suite usan el inicio de sesión del navegador. Las páginas externas y de Google usan la URL del servidor y el token configurados en esta extensión.",
      "office-popup-label": "Asistente office",
      "office-popup-hint": "Asistente de selección para Documentos, Hojas y Diapositivas"
    },
    fr: {
      "office-status-selection-unreadable": "Cette page n'expose pas de sélection lisible ici. Rien n'a été envoyé ; copiez le texte nécessaire.",
      "office-status-auth-required": "Connectez-vous sur ce site ou configurez l'URL du serveur et le jeton dans les options de l'extension, puis réessayez. Rien n'a été modifié.",
      "office-status-apply-non-undoable": "Cet éditeur ne peut pas appliquer la modification avec prise en charge d'Annuler, donc rien n'a été modifié. Copiez le résultat.",
      "office-options-title": "Documents, Feuilles et Diapositives",
      "office-options-hint": "Ajoute un assistant de sélection à Documents, Feuilles et Diapositives. Les raccourcis natifs Ctrl/Cmd+C, V, X et d'édition restent intacts. Le presse-papiers n'est jamais lu automatiquement et rien n'est envoyé avant que vous choisissiez une action.",
      "office-options-master-label": "Activer l'assistant office",
      "office-options-master-hint": "Interrupteur principal pour Documents, Feuilles et Diapositives",
      "office-options-docs-hint": "Assistant de sélection sur les pages de documents",
      "office-options-sheets-hint": "Assistant de sélection et outils de feuille",
      "office-options-slides-hint": "Assistant de sélection et outils de diapositive",
      "office-options-language-label": "Langue cible de la traduction",
      "office-options-auth-note": "Les pages suite utilisent votre connexion navigateur. Les pages externes et Google utilisent l'URL du serveur et le jeton configurés dans cette extension.",
      "office-popup-label": "Assistant office",
      "office-popup-hint": "Assistant de sélection pour Documents, Feuilles et Diapositives"
    },
    de: {
      "office-status-selection-unreadable": "Diese Seite stellt hier keine lesbare Auswahl bereit. Es wurde nichts gesendet; kopieren Sie den benötigten Text.",
      "office-status-auth-required": "Melden Sie sich auf dieser Seite an oder konfigurieren Sie Server-URL und Token in den Erweiterungsoptionen und versuchen Sie es erneut. Nichts wurde geändert.",
      "office-status-apply-non-undoable": "Dieser Editor kann die Änderung nicht mit Rückgängig-Unterstützung anwenden, daher wurde nichts geändert. Kopieren Sie das Ergebnis.",
      "office-options-title": "Dokumente, Tabellen und Folien",
      "office-options-hint": "Fügt einen Auswahlassistenten zu Dokumente, Tabellen und Folien hinzu. Native Ctrl/Cmd+C, V, X und Bearbeitungskürzel bleiben unverändert. Die Zwischenablage wird nie automatisch gelesen und nichts wird gesendet, bis Sie eine Aktion wählen.",
      "office-options-master-label": "Office-Assistent aktivieren",
      "office-options-master-hint": "Hauptschalter für Dokumente, Tabellen und Folien",
      "office-options-docs-hint": "Auswahlassistent auf Dokumentseiten",
      "office-options-sheets-hint": "Auswahlassistent und Tabellenwerkzeuge",
      "office-options-slides-hint": "Auswahlassistent und Folienwerkzeuge",
      "office-options-language-label": "Zielsprache der Übersetzung",
      "office-options-auth-note": "Suite-Seiten verwenden Ihre Browser-Anmeldung. Externe und Google-Seiten verwenden Server-URL und Token aus dieser Erweiterung.",
      "office-popup-label": "Office-Assistent",
      "office-popup-hint": "Auswahlassistent für Dokumente, Tabellen und Folien"
    },
    ja: {
      "office-status-selection-unreadable": "このページでは選択範囲を読み取れません。何も送信されていません。必要なテキストをコピーしてください。",
      "office-status-auth-required": "このサイトにサインインするか、拡張機能のオプションでサーバー URL とトークンを設定してから再試行してください。何も変更されていません。",
      "office-status-apply-non-undoable": "このエディターでは元に戻せる形で変更を適用できないため、何も変更されていません。結果をコピーしてください。",
      "office-options-title": "ドキュメント、スプレッドシート、スライド",
      "office-options-hint": "ドキュメント、スプレッドシート、スライドに選択アシスタントを追加します。ネイティブの Ctrl/Cmd+C、V、X と編集ショートカットはそのままです。クリップボードは自動では読み取らず、操作を選ぶまで何も送信しません。",
      "office-options-master-label": "オフィスアシスタントを有効にする",
      "office-options-master-hint": "ドキュメント、スプレッドシート、スライドの一括切り替え",
      "office-options-docs-hint": "ドキュメントページの選択アシスタント",
      "office-options-sheets-hint": "選択アシスタントとスプレッドシート補助",
      "office-options-slides-hint": "選択アシスタントとスライド補助",
      "office-options-language-label": "翻訳先の言語",
      "office-options-auth-note": "Suite ページはブラウザーのサインインを使用します。外部および Google ページは、この拡張機能で設定したサーバー URL とトークンを使用します。",
      "office-popup-label": "オフィスアシスタント",
      "office-popup-hint": "ドキュメント、スプレッドシート、スライドの選択ヘルパー"
    },
    ko: {
      "office-status-selection-unreadable": "이 페이지에서는 선택 내용을 읽을 수 없습니다. 아무것도 전송되지 않았습니다. 필요한 텍스트를 복사하세요.",
      "office-status-auth-required": "이 사이트에 로그인하거나 확장 프로그램 옵션에서 서버 URL과 토큰을 설정한 후 다시 시도하세요. 아무것도 변경되지 않았습니다.",
      "office-status-apply-non-undoable": "이 편집기에서는 실행 취소를 지원하는 방식으로 변경을 적용할 수 없어 아무것도 변경되지 않았습니다. 결과를 복사하세요.",
      "office-options-title": "문서, 스프레드시트, 슬라이드",
      "office-options-hint": "문서, 스프레드시트, 슬라이드에 선택 도우미를 추가합니다. 기본 Ctrl/Cmd+C, V, X 및 편집 단축키는 그대로 유지됩니다. 클립보드는 자동으로 읽지 않으며 작업을 선택할 때까지 아무것도 전송하지 않습니다.",
      "office-options-master-label": "오피스 어시스턴트 활성화",
      "office-options-master-hint": "문서, 스프레드시트, 슬라이드 전체 전환",
      "office-options-docs-hint": "문서 페이지의 선택 어시스턴트",
      "office-options-sheets-hint": "선택 어시스턴트 및 스프레드시트 도우미",
      "office-options-slides-hint": "선택 어시스턴트 및 슬라이드 도우미",
      "office-options-language-label": "번역 대상 언어",
      "office-options-auth-note": "Suite 페이지는 브라우저 로그인을 사용합니다. 외부 및 Google 페이지는 이 확장 프로그램에 설정된 서버 URL과 토큰을 사용합니다.",
      "office-popup-label": "오피스 어시스턴트",
      "office-popup-hint": "문서, 스프레드시트, 슬라이드 선택 도우미"
    },
    "zh-CN": {
      "office-status-selection-unreadable": "此页面无法在此处读取选区。未发送任何内容；请复制所需的文本。",
      "office-status-auth-required": "请在此站点登录，或在扩展选项里配置服务器 URL 和令牌后重试。未做任何更改。",
      "office-status-apply-non-undoable": "此编辑器无法以支持撤销的方式应用更改，因此未做任何更改。请复制结果。",
      "office-options-title": "文档、表格和幻灯片",
      "office-options-hint": "为文档、表格和幻灯片添加选区助手。原生 Ctrl/Cmd+C、V、X 和编辑快捷键保持不变。绝不会自动读取剪贴板，选择操作前不会发送任何内容。",
      "office-options-master-label": "启用办公助手",
      "office-options-master-hint": "文档、表格和幻灯片的总开关",
      "office-options-docs-hint": "文档页面上的选区助手",
      "office-options-sheets-hint": "选区助手和电子表格辅助功能",
      "office-options-slides-hint": "选区助手和幻灯片辅助功能",
      "office-options-language-label": "翻译目标语言",
      "office-options-auth-note": "Suite 页面使用浏览器登录状态。外部和 Google 页面使用此扩展中配置的服务器 URL 和令牌。",
      "office-popup-label": "办公助手",
      "office-popup-hint": "文档、表格和幻灯片选区助手"
    }
  };

  Object.keys(EXTRA).forEach(function (locale) {
    var table = i18n.CATALOGS[locale] || (i18n.CATALOGS[locale] = {});
    Object.keys(EXTRA[locale]).forEach(function (key) {
      table[key] = EXTRA[locale][key];
    });
  });
})(globalThis);
