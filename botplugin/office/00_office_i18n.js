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
      "office-status-csrf-required": "Your session security token is missing or expired. Reload the page, sign in if needed, then try again. Nothing was changed.",
      "office-status-apply-non-undoable": "This editor cannot apply the change with undo support, so nothing was changed. Copy the result instead.",
      "office-options-title": "Docs, Sheets & Slides",
      "office-options-hint": "Adds a selection assistant to Google Docs, Sheets and Slides and General Bots suite docs, sheets and slides. Native Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S and F shortcuts stay untouched. Right-click Grammar and Translate context-menu actions work on selections; clipboard content is never read automatically, and nothing is sent until you choose an action.",
      "office-options-master-label": "Enable office assistant",
      "office-options-master-hint": "Master toggle for Docs, Sheets and Slides",
      "office-options-docs-hint": "Selection assistant on document pages",
      "office-options-sheets-hint": "Selection assistant and spreadsheet helpers",
      "office-options-slides-hint": "Selection assistant and slide helpers",
      "office-options-language-label": "Translation target language",
      "office-options-auth-note": "Suite pages use your browser sign-in on the allowlisted General Bots hosts (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost and 127.0.0.1). Google and external pages use the server URL and token configured in this extension. Custom General Bots origins outside this allowlist are not injected automatically and need an extension manifest update.",
      "office-popup-label": "Office Assistant",
      "office-popup-hint": "Docs, Sheets & Slides selection helper"
    },
    it: {
      "office-status-selection-unreadable": "Questa pagina non espone qui una selezione leggibile. Nulla è stato inviato; copia il testo necessario.",
      "office-status-auth-required": "Accedi su questo sito o configura URL del server e token nelle opzioni dell'estensione, poi riprova. Nulla è stato modificato.",
      "office-status-csrf-required": "Il token di sicurezza della sessione manca o è scaduto. Ricarica la pagina, accedi se necessario e riprova. Nulla è stato modificato.",
      "office-status-apply-non-undoable": "Questo editor non può applicare la modifica con supporto Annulla, quindi nulla è stato modificato. Copia il risultato.",
      "office-options-title": "Documenti, Fogli e Diapositive",
      "office-options-hint": "Aggiunge un assistente di selezione a Google Documenti, Fogli e Diapositive e ai documenti, fogli e diapositive della suite General Bots. Le scorciatoie native Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S e F restano invariate. Le azioni del menu contestuale Grammatica e Traduci funzionano sulle selezioni; gli appunti non vengono mai letti automaticamente e nulla viene inviato finché non scegli un'azione.",
      "office-options-master-label": "Abilita assistente office",
      "office-options-master-hint": "Interruttore principale per Documenti, Fogli e Diapositive",
      "office-options-docs-hint": "Assistente di selezione nelle pagine di documenti",
      "office-options-sheets-hint": "Assistente di selezione e strumenti per fogli",
      "office-options-slides-hint": "Assistente di selezione e strumenti per diapositive",
      "office-options-language-label": "Lingua di destinazione della traduzione",
      "office-options-auth-note": "Le pagine suite usano l'accesso del browser sugli host General Bots consentiti (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost e 127.0.0.1). Le pagine Google ed esterne usano l'URL del server e il token configurati in questa estensione. Le origini General Bots personalizzate fuori da questo elenco non vengono iniettate automaticamente e richiedono un aggiornamento del manifest dell'estensione.",
      "office-popup-label": "Assistente office",
      "office-popup-hint": "Assistente di selezione per Documenti, Fogli e Diapositive"
    },
    ru: {
      "office-status-selection-unreadable": "Эта страница не предоставляет читаемое выделение. Ничего не отправлено; скопируйте нужный текст вручную.",
      "office-status-auth-required": "Войдите на этот сайт или укажите URL сервера и токен в настройках расширения, затем повторите. Ничего не изменено.",
      "office-status-csrf-required": "Токен безопасности сеанса отсутствует или устарел. Перезагрузите страницу, при необходимости войдите снова и повторите. Ничего не изменено.",
      "office-status-apply-non-undoable": "Этот редактор не может применить изменение с поддержкой отмены, поэтому ничего не изменено. Скопируйте результат.",
      "office-options-title": "Документы, Таблицы и Слайды",
      "office-options-hint": "Добавляет помощника выделения в Google Документы, Таблицы и Презентации и в документы, таблицы и слайды пакета General Bots. Стандартные сочетания Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S и F не затрагиваются. Пункты контекстного меню «Грамматика» и «Перевести» работают с выделением; буфер обмена никогда не читается автоматически, и ничего не отправляется без выбранного действия.",
      "office-options-master-label": "Включить офисный помощник",
      "office-options-master-hint": "Общий переключатель для Документов, Таблиц и Слайдов",
      "office-options-docs-hint": "Помощник выделения на страницах документов",
      "office-options-sheets-hint": "Помощник выделения и инструменты для таблиц",
      "office-options-slides-hint": "Помощник выделения и инструменты для слайдов",
      "office-options-language-label": "Целевой язык перевода",
      "office-options-auth-note": "Страницы пакета используют вход браузера на разрешённых хостах General Bots (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost и 127.0.0.1). Страницы Google и внешние страницы используют URL сервера и токен из настроек расширения. Пользовательские домены General Bots вне этого списка не подключаются автоматически и требуют обновления манифеста расширения.",
      "office-popup-label": "Офисный помощник",
      "office-popup-hint": "Помощник выделения для Документов, Таблиц и Слайдов"
    },
    "pt-BR": {
      "office-status-selection-unreadable": "Esta página não expõe uma seleção legível aqui. Nada foi enviado; copie o texto necessário.",
      "office-status-auth-required": "Faça login neste site ou configure a URL do servidor e o token nas opções da extensão e tente novamente. Nada foi alterado.",
      "office-status-csrf-required": "O token de segurança da sessão está ausente ou expirado. Recarregue a página, faça login se necessário e tente novamente. Nada foi alterado.",
      "office-status-apply-non-undoable": "Este editor não pode aplicar a alteração com suporte a desfazer, então nada foi alterado. Copie o resultado.",
      "office-options-title": "Documentos, Planilhas e Slides",
      "office-options-hint": "Adiciona um assistente de seleção ao Google Documentos, Planilhas e Apresentações e aos documentos, planilhas e slides da suíte General Bots. Os atalhos nativos Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S e F ficam intactos. As ações de menu de contexto Gramática e Traduzir funcionam em seleções; a área de transferência nunca é lida automaticamente e nada é enviado até você escolher uma ação.",
      "office-options-master-label": "Ativar assistente office",
      "office-options-master-hint": "Controle mestre para Documentos, Planilhas e Slides",
      "office-options-docs-hint": "Assistente de seleção em páginas de documentos",
      "office-options-sheets-hint": "Assistente de seleção e ferramentas de planilha",
      "office-options-slides-hint": "Assistente de seleção e ferramentas de slides",
      "office-options-language-label": "Idioma de destino da tradução",
      "office-options-auth-note": "Páginas da suíte usam o login do navegador nos hosts General Bots permitidos (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost e 127.0.0.1). Páginas do Google e externas usam a URL do servidor e o token configurados nesta extensão. Origens General Bots personalizadas fora desta lista não são injetadas automaticamente e exigem uma atualização do manifesto da extensão.",
      "office-popup-label": "Assistente office",
      "office-popup-hint": "Assistente de seleção para Documentos, Planilhas e Slides"
    },
    es: {
      "office-status-selection-unreadable": "Esta página no expone una selección legible aquí. No se envió nada; copia el texto que necesites.",
      "office-status-auth-required": "Inicia sesión en este sitio o configura la URL del servidor y el token en las opciones de la extensión y vuelve a intentarlo. No se cambió nada.",
      "office-status-csrf-required": "Falta el token de seguridad de la sesión o caducó. Recarga la página, inicia sesión si es necesario y vuelve a intentarlo. No se cambió nada.",
      "office-status-apply-non-undoable": "Este editor no puede aplicar el cambio con soporte de deshacer, así que no se cambió nada. Copia el resultado.",
      "office-options-title": "Documentos, Hojas y Diapositivas",
      "office-options-hint": "Añade un asistente de selección a Google Documentos, Hojas y Presentaciones y a los documentos, hojas y diapositivas de la suite General Bots. Los atajos nativos Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S y F no se alteran. Las acciones de menú contextual Gramática y Traducir funcionan en las selecciones; el portapapeles nunca se lee automáticamente y no se envía nada hasta que eliges una acción.",
      "office-options-master-label": "Activar asistente office",
      "office-options-master-hint": "Interruptor principal para Documentos, Hojas y Diapositivas",
      "office-options-docs-hint": "Asistente de selección en páginas de documentos",
      "office-options-sheets-hint": "Asistente de selección y herramientas de hoja",
      "office-options-slides-hint": "Asistente de selección y herramientas de diapositiva",
      "office-options-language-label": "Idioma de destino de la traducción",
      "office-options-auth-note": "Las páginas de la suite usan el inicio de sesión del navegador en los hosts General Bots permitidos (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost y 127.0.0.1). Las páginas de Google y externas usan la URL del servidor y el token configurados en esta extensión. Los orígenes General Bots personalizados fuera de esta lista no se inyectan automáticamente y requieren actualizar el manifiesto de la extensión.",
      "office-popup-label": "Asistente office",
      "office-popup-hint": "Asistente de selección para Documentos, Hojas y Diapositivas"
    },
    fr: {
      "office-status-selection-unreadable": "Cette page n'expose pas de sélection lisible ici. Rien n'a été envoyé ; copiez le texte nécessaire.",
      "office-status-auth-required": "Connectez-vous sur ce site ou configurez l'URL du serveur et le jeton dans les options de l'extension, puis réessayez. Rien n'a été modifié.",
      "office-status-csrf-required": "Le jeton de sécurité de session est absent ou a expiré. Rechargez la page, reconnectez-vous si nécessaire, puis réessayez. Rien n'a été modifié.",
      "office-status-apply-non-undoable": "Cet éditeur ne peut pas appliquer la modification avec prise en charge d'Annuler, donc rien n'a été modifié. Copiez le résultat.",
      "office-options-title": "Documents, Feuilles et Diapositives",
      "office-options-hint": "Ajoute un assistant de sélection à Google Docs, Sheets et Slides ainsi qu'aux documents, feuilles et diapositives de la suite General Bots. Les raccourcis natifs Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S et F restent intacts. Les actions de menu contextuel Grammaire et Traduire fonctionnent sur les sélections ; le presse-papiers n'est jamais lu automatiquement et rien n'est envoyé avant que vous choisissiez une action.",
      "office-options-master-label": "Activer l'assistant office",
      "office-options-master-hint": "Interrupteur principal pour Documents, Feuilles et Diapositives",
      "office-options-docs-hint": "Assistant de sélection sur les pages de documents",
      "office-options-sheets-hint": "Assistant de sélection et outils de feuille",
      "office-options-slides-hint": "Assistant de sélection et outils de diapositive",
      "office-options-language-label": "Langue cible de la traduction",
      "office-options-auth-note": "Les pages de la suite utilisent votre connexion navigateur sur les hôtes General Bots autorisés (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost et 127.0.0.1). Les pages Google et externes utilisent l'URL du serveur et le jeton configurés dans cette extension. Les origines General Bots personnalisées hors de cette liste ne sont pas injectées automatiquement et nécessitent une mise à jour du manifeste de l'extension.",
      "office-popup-label": "Assistant office",
      "office-popup-hint": "Assistant de sélection pour Documents, Feuilles et Diapositives"
    },
    de: {
      "office-status-selection-unreadable": "Diese Seite stellt hier keine lesbare Auswahl bereit. Es wurde nichts gesendet; kopieren Sie den benötigten Text.",
      "office-status-auth-required": "Melden Sie sich auf dieser Seite an oder konfigurieren Sie Server-URL und Token in den Erweiterungsoptionen und versuchen Sie es erneut. Nichts wurde geändert.",
      "office-status-csrf-required": "Das Sitzungssicherheitstoken fehlt oder ist abgelaufen. Laden Sie die Seite neu, melden Sie sich bei Bedarf an und versuchen Sie es erneut. Nichts wurde geändert.",
      "office-status-apply-non-undoable": "Dieser Editor kann die Änderung nicht mit Rückgängig-Unterstützung anwenden, daher wurde nichts geändert. Kopieren Sie das Ergebnis.",
      "office-options-title": "Dokumente, Tabellen und Folien",
      "office-options-hint": "Fügt einen Auswahlassistenten zu Google Docs, Sheets und Slides sowie zu Dokumenten, Tabellen und Folien der General Bots Suite hinzu. Native Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S und F Kürzel bleiben unverändert. Die Kontextmenü-Aktionen Grammatik und Übersetzen funktionieren für Auswahlen; die Zwischenablage wird nie automatisch gelesen und nichts wird gesendet, bis Sie eine Aktion wählen.",
      "office-options-master-label": "Office-Assistent aktivieren",
      "office-options-master-hint": "Hauptschalter für Dokumente, Tabellen und Folien",
      "office-options-docs-hint": "Auswahlassistent auf Dokumentseiten",
      "office-options-sheets-hint": "Auswahlassistent und Tabellenwerkzeuge",
      "office-options-slides-hint": "Auswahlassistent und Folienwerkzeuge",
      "office-options-language-label": "Zielsprache der Übersetzung",
      "office-options-auth-note": "Suite-Seiten verwenden Ihre Browser-Anmeldung auf den zulässigen General Bots Hosts (*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost und 127.0.0.1). Google- und externe Seiten verwenden Server-URL und Token aus dieser Erweiterung. Benutzerdefinierte General Bots Ursprünge außerhalb dieser Liste werden nicht automatisch injiziert und erfordern eine Aktualisierung des Erweiterungsmanifests.",
      "office-popup-label": "Office-Assistent",
      "office-popup-hint": "Auswahlassistent für Dokumente, Tabellen und Folien"
    },
    ja: {
      "office-status-selection-unreadable": "このページでは選択範囲を読み取れません。何も送信されていません。必要なテキストをコピーしてください。",
      "office-status-auth-required": "このサイトにサインインするか、拡張機能のオプションでサーバー URL とトークンを設定してから再試行してください。何も変更されていません。",
      "office-status-csrf-required": "セッションのセキュリティトークンがありません、または期限切れです。ページを再読み込みし、必要ならサインインしてから再試行してください。何も変更されていません。",
      "office-status-apply-non-undoable": "このエディターでは元に戻せる形で変更を適用できないため、何も変更されていません。結果をコピーしてください。",
      "office-options-title": "ドキュメント、スプレッドシート、スライド",
      "office-options-hint": "Google ドキュメント、スプレッドシート、スライドと General Bots スイートのドキュメント、シート、スライドに選択アシスタントを追加します。ネイティブの Ctrl/Cmd+C、V、X、A、Z/Shift+Z/Y、S、F ショートカットはそのままです。右クリックのコンテキストメニューの文法修正と翻訳が選択範囲に作用します。クリップボードは自動では読み取らず、操作を選ぶまで何も送信しません。",
      "office-options-master-label": "オフィスアシスタントを有効にする",
      "office-options-master-hint": "ドキュメント、スプレッドシート、スライドの一括切り替え",
      "office-options-docs-hint": "ドキュメントページの選択アシスタント",
      "office-options-sheets-hint": "選択アシスタントとスプレッドシート補助",
      "office-options-slides-hint": "選択アシスタントとスライド補助",
      "office-options-language-label": "翻訳先の言語",
      "office-options-auth-note": "Suite ページは許可された General Bots ホスト (*.generalbots.org、*.generalbots.com、*.pragmatismo.com.br、localhost、127.0.0.1) でブラウザーのサインインを使用します。Google および外部ページはこの拡張機能で設定したサーバー URL とトークンを使用します。この許可リスト外のカスタム General Bots オリジンは自動的に注入されず、拡張機能のマニフェスト更新が必要です。",
      "office-popup-label": "オフィスアシスタント",
      "office-popup-hint": "ドキュメント、スプレッドシート、スライドの選択ヘルパー"
    },
    ko: {
      "office-status-selection-unreadable": "이 페이지에서는 선택 내용을 읽을 수 없습니다. 아무것도 전송되지 않았습니다. 필요한 텍스트를 복사하세요.",
      "office-status-auth-required": "이 사이트에 로그인하거나 확장 프로그램 옵션에서 서버 URL과 토큰을 설정한 후 다시 시도하세요. 아무것도 변경되지 않았습니다.",
      "office-status-csrf-required": "세션 보안 토큰이 없거나 만료되었습니다. 페이지를 새로고침하고 필요하면 로그인한 뒤 다시 시도하세요. 아무것도 변경되지 않았습니다.",
      "office-status-apply-non-undoable": "이 편집기에서는 실행 취소를 지원하는 방식으로 변경을 적용할 수 없어 아무것도 변경되지 않았습니다. 결과를 복사하세요.",
      "office-options-title": "문서, 스프레드시트, 슬라이드",
      "office-options-hint": "Google 문서, 스프레드시트, 슬라이드 및 General Bots Suite의 문서, 시트, 슬라이드에 선택 도우미를 추가합니다. 기본 Ctrl/Cmd+C, V, X, A, Z/Shift+Z/Y, S, F 단축키는 그대로 유지됩니다. 마우스 오른쪽 버튼 메뉴의 문법 및 번역 작업이 선택 영역에서 작동합니다. 클립보드는 자동으로 읽지 않으며 작업을 선택할 때까지 아무것도 전송하지 않습니다.",
      "office-options-master-label": "오피스 어시스턴트 활성화",
      "office-options-master-hint": "문서, 스프레드시트, 슬라이드 전체 전환",
      "office-options-docs-hint": "문서 페이지의 선택 어시스턴트",
      "office-options-sheets-hint": "선택 어시스턴트 및 스프레드시트 도우미",
      "office-options-slides-hint": "선택 어시스턴트 및 슬라이드 도우미",
      "office-options-language-label": "번역 대상 언어",
      "office-options-auth-note": "Suite 페이지는 허용된 General Bots 호스트(*.generalbots.org, *.generalbots.com, *.pragmatismo.com.br, localhost 및 127.0.0.1)에서 브라우저 로그인을 사용합니다. Google 및 외부 페이지는 이 확장 프로그램에 설정된 서버 URL과 토큰을 사용합니다. 이 허용 목록 밖의 사용자 지정 General Bots 원본은 자동으로 주입되지 않으며 확장 프로그램 매니페스트 업데이트가 필요합니다.",
      "office-popup-label": "오피스 어시스턴트",
      "office-popup-hint": "문서, 스프레드시트, 슬라이드 선택 도우미"
    },
    "zh-CN": {
      "office-status-selection-unreadable": "此页面无法在此处读取选区。未发送任何内容；请复制所需的文本。",
      "office-status-auth-required": "请在此站点登录，或在扩展选项里配置服务器 URL 和令牌后重试。未做任何更改。",
      "office-status-csrf-required": "会话安全令牌缺失或已过期。请重新加载页面，必要时登录后重试。未做任何更改。",
      "office-status-apply-non-undoable": "此编辑器无法以支持撤销的方式应用更改，因此未做任何更改。请复制结果。",
      "office-options-title": "文档、表格和幻灯片",
      "office-options-hint": "为 Google 文档、表格和幻灯片以及 General Bots 套件的文档、表格和幻灯片添加选区助手。原生 Ctrl/Cmd+C、V、X、A、Z/Shift+Z/Y、S 和 F 快捷键保持不变。右键上下文菜单中的语法修正和翻译操作适用于选区；绝不会自动读取剪贴板，选择操作前不会发送任何内容。",
      "office-options-master-label": "启用办公助手",
      "office-options-master-hint": "文档、表格和幻灯片的总开关",
      "office-options-docs-hint": "文档页面上的选区助手",
      "office-options-sheets-hint": "选区助手和电子表格辅助功能",
      "office-options-slides-hint": "选区助手和幻灯片辅助功能",
      "office-options-language-label": "翻译目标语言",
      "office-options-auth-note": "Suite 页面在允许的 General Bots 主机（*.generalbots.org、*.generalbots.com、*.pragmatismo.com.br、localhost 和 127.0.0.1）上使用浏览器登录状态。Google 和外部页面使用此扩展中配置的服务器 URL 和令牌。此允许列表之外的自定义 General Bots 源不会自动注入，需要更新扩展程序清单。",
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
