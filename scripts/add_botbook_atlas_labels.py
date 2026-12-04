#!/usr/bin/env python3
"""One-time merge of the 2026-12 screen-atlas label additions into labels.json.

Labels are UI strings taken from the real screens:
  - botui/ui/suite/assistant/i18n/en.js      (assistant shell, drive, settings)
  - botui/ui/suite/drive/drive.html          (Drive fallback strings)
  - botui/ui/suite/desktop.html              (suite desktop, first-run wizard)
  - botui/ui/suite/sheet/sheet.html          (Sheets tabs)
  - botserver/src/apps/registry/entries*.rs  (registry titles)
  - botserver/3rdparty.toml                  (bundled service names)
Diagrams describe shipped components, not invented ones.
"""
from __future__ import annotations

import json
from pathlib import Path

ATLAS = Path(__file__).resolve().parents[1] / "botbook/src/common/screen-atlas/labels.json"

# key -> {locale: text}
T: dict[str, dict[str, str]] = {
    # ---- lite-drive ------------------------------------------------------
    "ld.title": {"en": "GB Lite Drive screen", "pt": "Tela do Drive do GB Lite", "es": "Pantalla de Drive de GB Lite", "fr": "Écran Drive de GB Lite", "de": "GB-Lite-Drive-Ansicht", "it": "Schermata Drive di GB Lite", "ja": "GB Liteのドライブ画面", "ko": "GB Lite 드라이브 화면", "ru": "Экран Drive в GB Lite", "zh-cn": "GB Lite 云盘界面"},
    "ld.desc": {"en": "Wireframe of the GB Lite Drive file view.", "pt": "Estrutura da visualização de arquivos do GB Lite.", "es": "Esquema de la vista de archivos de GB Lite.", "fr": "Structure de la vue des fichiers de GB Lite.", "de": " Drahtgittermodell der Dateiansicht in GB Lite.", "it": "Struttura della vista file di GB Lite.", "ja": "GB Liteのファイルビューのワイヤーフレーム。", "ko": "GB Lite 파일 보기 와이어프레임.", "ru": "Каркас окна файлов GB Lite.", "zh-cn": "GB Lite 文件视图线框图。"},
    "ld.id": {l: "lite-drive" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "ld.navChat": {"en": "Chat", "pt": "Chat", "es": "Chat", "fr": "Chat", "de": "Chat", "it": "Chat", "ja": "チャット", "ko": "채팅", "ru": "Чат", "zh-cn": "聊天"},
    "ld.navDrive": {"en": "Drive", "pt": "Drive", "es": "Drive", "fr": "Drive", "de": "Drive", "it": "Drive", "ja": "ドライブ", "ko": "드라이브", "ru": "Drive", "zh-cn": "云盘"},
    "ld.navSettings": {"en": "Settings", "pt": "Configurações", "es": "Configuración", "fr": "Paramètres", "de": "Einstellungen", "it": "Impostazioni", "ja": "設定", "ko": "설정", "ru": "Настройки", "zh-cn": "设置"},
    "ld.newChat": {"en": "New chat", "pt": "Novo chat", "es": "Nuevo chat", "fr": "Nouveau chat", "de": "Neuer Chat", "it": "Nuova chat", "ja": "新しいチャット", "ko": "새 채팅", "ru": "Новый чат", "zh-cn": "新聊天"},
    "ld.today": {"en": "Today", "pt": "Hoje", "es": "Hoy", "fr": "Aujourd'hui", "de": "Heute", "it": "Oggi", "ja": "今日", "ko": "오늘", "ru": "Сегодня", "zh-cn": "今天"},
    "ld.myFiles": {"en": "My files", "pt": "Meus arquivos", "es": "Mis archivos", "fr": "Mes fichiers", "de": "Meine Dateien", "it": "I miei file", "ja": "マイファイル", "ko": "내 파일", "ru": "Мои файлы", "zh-cn": "我的文件"},
    "ld.attachments": {"en": "Chat attachments", "pt": "Anexos do chat", "es": "Adjuntos del chat", "fr": "Pièces jointes du chat", "de": "Chat-Anhänge", "it": "Allegati della chat", "ja": "チャットの添付ファイル", "ko": "채팅 첨부 파일", "ru": "Вложения чата", "zh-cn": "聊天附件"},
    "ld.upload": {"en": "Upload", "pt": "Enviar", "es": "Subir", "fr": "Importer", "de": "Hochladen", "it": "Carica", "ja": "アップロード", "ko": "업로드", "ru": "Загрузить", "zh-cn": "上传"},
    "ld.newFolder": {"en": "New folder", "pt": "Nova pasta", "es": "Nueva carpeta", "fr": "Nouveau dossier", "de": "Neuer Ordner", "it": "Nuova cartella", "ja": "新しいフォルダー", "ko": "새 폴더", "ru": "Новая папка", "zh-cn": "新建文件夹"},
    "ld.recent": {"en": "Recent", "pt": "Recentes", "es": "Recientes", "fr": "Récents", "de": "Neueste", "it": "Recenti", "ja": "最近", "ko": "최근", "ru": "Недавние", "zh-cn": "最近"},
    "ld.starred": {"en": "Starred", "pt": "Favoritados", "es": "Destacados", "fr": "Favoris", "de": "Mit Stern", "it": "Preferiti", "ja": "スター付き", "ko": "중요 표시", "ru": "Избранное", "zh-cn": "已加星标"},
    "ld.trash": {"en": "Trash", "pt": "Lixeira", "es": "Papelera", "fr": "Corbeille", "de": "Papierkorb", "it": "Cestino", "ja": "ゴミ箱", "ko": "휴지통", "ru": "Корзина", "zh-cn": "回收站"},
    # ---- lite-settings ---------------------------------------------------
    "ls.title": {"en": "GB Lite settings screen", "pt": "Tela de configurações do GB Lite", "es": "Pantalla de configuración de GB Lite", "fr": "Écran des paramètres de GB Lite", "de": "GB-Lite-Einstellungen", "it": "Schermata impostazioni di GB Lite", "ja": "GB Liteの設定画面", "ko": "GB Lite 설정 화면", "ru": "Экран настроек GB Lite", "zh-cn": "GB Lite 设置界面"},
    "ls.desc": {"en": "Wireframe of the GB Lite settings view.", "pt": "Estrutura da tela de configurações do GB Lite.", "es": "Esquema de la vista de configuración de GB Lite.", "fr": "Structure de la vue des paramètres de GB Lite.", "de": "Drahtgittermodell der Einstellungsansicht in GB Lite.", "it": "Struttura della vista impostazioni di GB Lite.", "ja": "GB Liteの設定ビューのワイヤーフレーム。", "ko": "GB Lite 설정 보기 와이어프레임.", "ru": "Каркас окна настроек GB Lite.", "zh-cn": "GB Lite 设置视图线框图。"},
    "ls.id": {l: "lite-settings" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "ls.settings": {"en": "Settings", "pt": "Configurações", "es": "Configuración", "fr": "Paramètres", "de": "Einstellungen", "it": "Impostazioni", "ja": "設定", "ko": "설정", "ru": "Настройки", "zh-cn": "设置"},
    "ls.appearance": {"en": "Appearance", "pt": "Aparência", "es": "Apariencia", "fr": "Apparence", "de": "Erscheinungsbild", "it": "Aspetto", "ja": "外観", "ko": "모양", "ru": "Оформление", "zh-cn": "外观"},
    "ls.language": {"en": "Language", "pt": "Idioma", "es": "Idioma", "fr": "Langue", "de": "Sprache", "it": "Lingua", "ja": "言語", "ko": "언어", "ru": "Язык", "zh-cn": "语言"},
    "ls.save": {"en": "Save", "pt": "Salvar", "es": "Guardar", "fr": "Enregistrer", "de": "Speichern", "it": "Salva", "ja": "保存", "ko": "저장", "ru": "Сохранить", "zh-cn": "保存"},
    "ls.search": {"en": "Search…", "pt": "Pesquisar…", "es": "Buscar…", "fr": "Rechercher…", "de": "Suchen…", "it": "Cerca…", "ja": "検索…", "ko": "검색…", "ru": "Поиск…", "zh-cn": "搜索…"},
    # ---- standard-suite --------------------------------------------------
    "ss.title": {"en": "General Bots suite shell", "pt": "Shell da suíte General Bots", "es": "Interfaz de la suite General Bots", "fr": "Coquille de la suite General Bots", "de": "General-Bots-Suite-Oberfläche", "it": "Shell della suite General Bots", "ja": "General Botsスイートのシェル", "ko": "General Bots 스위트 셸", "ru": "Оболочка набора General Bots", "zh-cn": "General Bots 套件外壳"},
    "ss.desc": {"en": "Wireframe of the suite desktop with conversations, launcher and settings.", "pt": "Estrutura da área de trabalho da suíte com conversas, launcher e configurações.", "es": "Esquema del escritorio de la suite con conversaciones, lanzador y configuración.", "fr": "Structure du bureau de la suite avec conversations, lanceur et paramètres.", "de": "Drahtgittermodell des Suite-Desktops mit Unterhaltungen, Launcher und Einstellungen.", "it": "Struttura del desktop della suite con conversazioni, launcher e impostazioni.", "ja": "会話・ランチャー・設定を備えたスイートデスクトップのワイヤーフレーム。", "ko": "대화, 런처, 설정이 있는 스위트 데스크톱 와이어프레임.", "ru": "Каркас рабочего стола набора: разговоры, запуск, настройки.", "zh-cn": "套件桌面线框图：会话、启动器与设置。"},
    "ss.id": {l: "standard-suite" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "ss.brand": {"en": "General Bots", "pt": "General Bots", "es": "General Bots", "fr": "General Bots", "de": "General Bots", "it": "General Bots", "ja": "General Bots", "ko": "General Bots", "ru": "General Bots", "zh-cn": "General Bots"},
    "ss.newConv": {"en": "New conversation", "pt": "Nova conversa", "es": "Nueva conversación", "fr": "Nouvelle conversation", "de": "Neue Unterhaltung", "it": "Nuova conversazione", "ja": "新しい会話", "ko": "새 대화", "ru": "Новый разговор", "zh-cn": "新对话"},
    "ss.conversations": {"en": "Conversations", "pt": "Conversas", "es": "Conversaciones", "fr": "Conversations", "de": "Unterhaltungen", "it": "Conversazioni", "ja": "会話", "ko": "대화", "ru": "Разговоры", "zh-cn": "会话"},
    "ss.settings": {"en": "Open settings", "pt": "Abrir configurações", "es": "Abrir configuración", "fr": "Ouvrir les paramètres", "de": "Einstellungen öffnen", "it": "Apri impostazioni", "ja": "設定を開く", "ko": "설정 열기", "ru": "Открыть настройки", "zh-cn": "打开设置"},
    "ss.feedback": {"en": "Feedback", "pt": "Feedback", "es": "Comentarios", "fr": "Commentaires", "de": "Feedback", "it": "Feedback", "ja": "フィードバック", "ko": "피드백", "ru": "Отзыв", "zh-cn": "反馈"},
    "ss.appChat": {"en": "Chat", "pt": "Chat", "es": "Chat", "fr": "Chat", "de": "Chat", "it": "Chat", "ja": "チャット", "ko": "채팅", "ru": "Чат", "zh-cn": "聊天"},
    "ss.appDrive": {"en": "Explorer", "pt": "Explorer", "es": "Explorer", "fr": "Explorer", "de": "Explorer", "it": "Explorer", "ja": "Explorer", "ko": "Explorer", "ru": "Explorer", "zh-cn": "Explorer"},
    "ss.appSheets": {"en": "Sheets", "pt": "Sheets", "es": "Sheets", "fr": "Sheets", "de": "Sheets", "it": "Sheets", "ja": "Sheets", "ko": "Sheets", "ru": "Sheets", "zh-cn": "Sheets"},
    "ss.appDocs": {"en": "Docs", "pt": "Docs", "es": "Docs", "fr": "Docs", "de": "Docs", "it": "Docs", "ja": "Docs", "ko": "Docs", "ru": "Docs", "zh-cn": "Docs"},
    "ss.appMail": {"en": "Mail", "pt": "Mail", "es": "Mail", "fr": "Mail", "de": "Mail", "it": "Mail", "ja": "メール", "ko": "메일", "ru": "Почта", "zh-cn": "邮件"},
    "ss.appCalendar": {"en": "Calendar", "pt": "Calendário", "es": "Calendario", "fr": "Calendrier", "de": "Kalender", "it": "Calendario", "ja": "カレンダー", "ko": "캘린더", "ru": "Календарь", "zh-cn": "日历"},
    # ---- standard-chat ---------------------------------------------------
    "sc.title": {"en": "General Bots chat screen", "pt": "Tela de chat do General Bots", "es": "Pantalla de chat de General Bots", "fr": "Écran de chat de General Bots", "de": "General-Bots-Chat-Ansicht", "it": "Schermata chat di General Bots", "ja": "General Botsのチャット画面", "ko": "General Bots 채팅 화면", "ru": "Экран чата General Bots", "zh-cn": "General Bots 聊天界面"},
    "sc.desc": {"en": "Wireframe of the chat conversation view.", "pt": "Estrutura da visualização da conversa.", "es": "Esquema de la vista de conversación.", "fr": "Structure de la vue de conversation.", "de": "Drahtgittermodell der Unterhaltungsansicht.", "it": "Struttura della vista conversazione.", "ja": "会話ビューのワイヤーフレーム。", "ko": "대화 보기 와이어프레임.", "ru": "Каркас окна разговора.", "zh-cn": "对话视图线框图。"},
    "sc.id": {l: "standard-chat" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "sc.attach": {"en": "Attach file", "pt": "Anexar arquivo", "es": "Adjuntar archivo", "fr": "Joindre un fichier", "de": "Datei anhängen", "it": "Allega file", "ja": "ファイルを添付", "ko": "파일 첨부", "ru": "Прикрепить файл", "zh-cn": "附加文件"},
    "sc.send": {"en": "Send", "pt": "Enviar", "es": "Enviar", "fr": "Envoyer", "de": "Senden", "it": "Invia", "ja": "送信", "ko": "보내기", "ru": "Отправить", "zh-cn": "发送"},
    "sc.model": {"en": "Model", "pt": "Modelo", "es": "Modelo", "fr": "Modèle", "de": "Modell", "it": "Modello", "ja": "モデル", "ko": "모델", "ru": "Модель", "zh-cn": "模型"},
    "sc.agents": {"en": "Agents", "pt": "Agentes", "es": "Agentes", "fr": "Agents", "de": "Agenten", "it": "Agenti", "ja": "エージェント", "ko": "에이전트", "ru": "Агенты", "zh-cn": "智能体"},
    "sc.today": {"en": "Today", "pt": "Hoje", "es": "Hoy", "fr": "Aujourd'hui", "de": "Heute", "it": "Oggi", "ja": "今日", "ko": "오늘", "ru": "Сегодня", "zh-cn": "今天"},
    # ---- standard-sheet --------------------------------------------------
    "sh.title": {"en": "Sheets screen", "pt": "Tela do Sheets", "es": "Pantalla de Sheets", "fr": "Écran de Sheets", "de": "Sheets-Ansicht", "it": "Schermata di Sheets", "ja": "Sheetsの画面", "ko": "Sheets 화면", "ru": "Экран Sheets", "zh-cn": "Sheets 界面"},
    "sh.desc": {"en": "Wireframe of the Sheets app with sidebar tabs and formula bar.", "pt": "Estrutura do app Sheets com abas laterais e barra de fórmulas.", "es": "Esquema de la app Sheets con pestañas laterales y barra de fórmulas.", "fr": "Structure de l'app Sheets avec onglets latéraux et barre de formule.", "de": "Drahtgittermodell der Sheets-App mit Seitenreitern und Formelleiste.", "it": "Struttura dell'app Sheets con schede laterali e barra delle formule.", "ja": "サイドバータブと数式バーを備えたSheetsのワイヤーフレーム。", "ko": "사이드바 탭과 수식 표시줄이 있는 Sheets 와이어프레임.", "ru": "Каркас приложения Sheets с боковыми вкладками и строкой формул.", "zh-cn": "带有侧边标签和公式栏的 Sheets 线框图。"},
    "sh.id": {l: "standard-sheet" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "sh.app": {"en": "Sheets", "pt": "Sheets", "es": "Sheets", "fr": "Sheets", "de": "Sheets", "it": "Sheets", "ja": "Sheets", "ko": "Sheets", "ru": "Sheets", "zh-cn": "Sheets"},
    "sh.files": {"en": "Files", "pt": "Arquivos", "es": "Archivos", "fr": "Fichiers", "de": "Dateien", "it": "File", "ja": "ファイル", "ko": "파일", "ru": "Файлы", "zh-cn": "文件"},
    "sh.panels": {"en": "Panels", "pt": "Painéis", "es": "Paneles", "fr": "Panneaux", "de": "Panels", "it": "Pannelli", "ja": "パネル", "ko": "패널", "ru": "Панели", "zh-cn": "面板"},
    "sh.charts": {"en": "Charts", "pt": "Gráficos", "es": "Gráficos", "fr": "Graphiques", "de": "Diagramme", "it": "Grafici", "ja": "グラフ", "ko": "차트", "ru": "Диаграммы", "zh-cn": "图表"},
    "sh.named": {"en": "Named Ranges", "pt": "Intervalos nomeados", "es": "Rangos con nombre", "fr": "Plages nommées", "de": "Benannte Bereiche", "it": "Intervalli denominati", "ja": "名前付き範囲", "ko": "이름 범위", "ru": "Именованные диапазоны", "zh-cn": "命名范围"},
    "sh.validations": {"en": "Validations", "pt": "Validações", "es": "Validaciones", "fr": "Validations", "de": "Validierungen", "it": "Convalide", "ja": "入力規則", "ko": "유효성 검사", "ru": "Проверки", "zh-cn": "数据验证"},
    "sh.conditional": {"en": "Conditional Formatting", "pt": "Formatação condicional", "es": "Formato condicional", "fr": "Mise en forme conditionnelle", "de": "Bedingte Formatierung", "it": "Formattazione condizionale", "ja": "条件付き書式", "ko": "조건부 서식", "ru": "Условное форматирование", "zh-cn": "条件格式"},
    "sh.external": {"en": "External Links", "pt": "Links externos", "es": "Vínculos externos", "fr": "Liens externes", "de": "Externe Verknüpfungen", "it": "Collegamenti esterni", "ja": "外部リンク", "ko": "외부 링크", "ru": "Внешние ссылки", "zh-cn": "外部链接"},
    "sh.comments": {"en": "Comments", "pt": "Comentários", "es": "Comentarios", "fr": "Commentaires", "de": "Kommentare", "it": "Commenti", "ja": "コメント", "ko": "메모", "ru": "Комментарии", "zh-cn": "批注"},
    "sh.protection": {"en": "Protection", "pt": "Proteção", "es": "Protección", "fr": "Protection", "de": "Schutz", "it": "Protezione", "ja": "保護", "ko": "보호", "ru": "Защита", "zh-cn": "保护"},
    # ---- ops-services ----------------------------------------------------
    "osv.title": {"en": "Services around botserver", "pt": "Serviços ao redor do botserver", "es": "Servicios alrededor de botserver", "fr": "Services autour de botserver", "de": "Dienste um botserver", "it": "Servizi attorno a botserver", "ja": "botserverを取り巻くサービス", "ko": "botserver 주변 서비스", "ru": "Службы вокруг botserver", "zh-cn": "botserver 周边的服务"},
    "osv.desc": {"en": "Diagram of the services a General Bots deployment runs.", "pt": "Diagrama dos serviços de uma implantação General Bots.", "es": "Diagrama de los servicios de un despliegue de General Bots.", "fr": "Diagramme des services d'un déploiement General Bots.", "de": "Diagramm der Dienste einer General-Bots-Bereitstellung.", "it": "Diagramma dei servizi di un deployment General Bots.", "ja": "General Botsデプロイが実行するサービスの図。", "ko": "General Bots 배포가 실행하는 서비스 다이어그램.", "ru": "Схема служб развёртывания General Bots.", "zh-cn": "General Bots 部署所运行服务的示意图。"},
    "osv.id": {l: "ops-services" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "osv.botserver": {l: "botserver" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "osv.suite": {"en": "Suite UI", "pt": "UI da suíte", "es": "UI de la suite", "fr": "UI de la suite", "de": "Suite-UI", "it": "UI della suite", "ja": "スイートUI", "ko": "스위트 UI", "ru": "UI набора", "zh-cn": "套件界面"},
    "osv.postgres": {"en": "PostgreSQL", "pt": "PostgreSQL", "es": "PostgreSQL", "fr": "PostgreSQL", "de": "PostgreSQL", "it": "PostgreSQL", "ja": "PostgreSQL", "ko": "PostgreSQL", "ru": "PostgreSQL", "zh-cn": "PostgreSQL"},
    "osv.valkey": {"en": "Valkey cache", "pt": "Cache Valkey", "es": "Caché Valkey", "fr": "Cache Valkey", "de": "Valkey-Cache", "it": "Cache Valkey", "ja": "Valkeyキャッシュ", "ko": "Valkey 캐시", "ru": "Кэш Valkey", "zh-cn": "Valkey 缓存"},
    "osv.qdrant": {"en": "Qdrant vectors", "pt": "Vetores Qdrant", "es": "Vectores Qdrant", "fr": "Vecteurs Qdrant", "de": "Qdrant-Vektoren", "it": "Vettori Qdrant", "ja": "Qdrantベクトル", "ko": "Qdrant 벡터", "ru": "Векторы Qdrant", "zh-cn": "Qdrant 向量"},
    "osv.storage": {"en": "Object storage", "pt": "Armazenamento de objetos", "es": "Almacenamiento de objetos", "fr": "Stockage d'objets", "de": "Objektspeicher", "it": "Archiviazione oggetti", "ja": "オブジェクトストレージ", "ko": "오브젝트 스토리지", "ru": "Хранилище объектов", "zh-cn": "对象存储"},
    "osv.mail": {"en": "Mail", "pt": "E-mail", "es": "Correo", "fr": "Messagerie", "de": "Mail", "it": "Posta", "ja": "メール", "ko": "메일", "ru": "Почта", "zh-cn": "邮件"},
    "osv.channels": {"en": "Channels", "pt": "Canais", "es": "Canales", "fr": "Canaux", "de": "Kanäle", "it": "Canali", "ja": "チャネル", "ko": "채널", "ru": "Каналы", "zh-cn": "渠道"},
    "osv.models": {"en": "Model providers", "pt": "Provedores de modelo", "es": "Proveedores de modelos", "fr": "Fournisseurs de modèles", "de": "Modellanbieter", "it": "Provider di modelli", "ja": "モデルプロバイダー", "ko": "모델 공급자", "ru": "Провайдеры моделей", "zh-cn": "模型提供商"},
    # ---- ops-first-boot --------------------------------------------------
    "ob.title": {"en": "First-boot wizard", "pt": "Assistente do primeiro boot", "es": "Asistente del primer arranque", "fr": "Assistant de premier démarrage", "de": "Erststart-Assistent", "it": "Procedura del primo avvio", "ja": "初回起動ウィザード", "ko": "첫 부팅 마법사", "ru": "Мастер первого запуска", "zh-cn": "首次启动向导"},
    "ob.desc": {"en": "The first-run wizard steps shown after the first boot.", "pt": "As etapas do assistente exibidas após o primeiro boot.", "es": "Los pasos del asistente que aparecen tras el primer arranque.", "fr": "Les étapes de l'assistant affichées après le premier démarrage.", "de": "Die Schritte des Assistenten nach dem ersten Start.", "it": "I passaggi della procedura mostrati dopo il primo avvio.", "ja": "初回起動後に表示されるウィザードのステップ。", "ko": "첫 부팅 후 표시되는 마법사 단계.", "ru": "Шаги мастера, показываемые после первого запуска.", "zh-cn": "首次启动后显示的向导步骤。"},
    "ob.id": {l: "ops-first-boot" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "ob.welcome": {"en": "Welcome to General Bots", "pt": "Bem-vindo ao General Bots", "es": "Bienvenido a General Bots", "fr": "Bienvenue dans General Bots", "de": "Willkommen bei General Bots", "it": "Benvenuto in General Bots", "ja": "General Botsへようこそ", "ko": "General Bots에 오신 것을 환영합니다", "ru": "Добро пожаловать в General Bots", "zh-cn": "欢迎使用 General Bots"},
    "ob.s1": {"en": "LLM Provider", "pt": "Provedor de LLM", "es": "Proveedor de LLM", "fr": "Fournisseur LLM", "de": "LLM-Anbieter", "it": "Provider LLM", "ja": "LLMプロバイダー", "ko": "LLM 공급자", "ru": "Провайдер LLM", "zh-cn": "LLM 提供商"},
    "ob.s2": {"en": "User Profile", "pt": "Perfil do usuário", "es": "Perfil de usuario", "fr": "Profil utilisateur", "de": "Benutzerprofil", "it": "Profilo utente", "ja": "ユーザープロフィール", "ko": "사용자 프로필", "ru": "Профиль пользователя", "zh-cn": "用户资料"},
    "ob.s3": {"en": "Bot Config", "pt": "Configuração do bot", "es": "Configuración del bot", "fr": "Config du bot", "de": "Bot-Konfiguration", "it": "Config del bot", "ja": "ボット設定", "ko": "봇 구성", "ru": "Конфигурация бота", "zh-cn": "机器人配置"},
    "ob.s4": {"en": "Training", "pt": "Treinamento", "es": "Entrenamiento", "fr": "Formation", "de": "Training", "it": "Addestramento", "ja": "トレーニング", "ko": "학습", "ru": "Обучение", "zh-cn": "训练"},
    # ---- dev-pipeline ----------------------------------------------------
    "dp.title": {"en": "Build and publish pipeline", "pt": "Pipeline de build e publicação", "es": "Flujo de compilación y publicación", "fr": "Chaîne de build et de publication", "de": "Build- und Veröffentlichungspipeline", "it": "Pipeline di build e pubblicazione", "ja": "ビルドと公開のパイプライン", "ko": "빌드 및 게시 파이프라인", "ru": "Конвейер сборки и публикации", "zh-cn": "构建与发布流水线"},
    "dp.desc": {"en": "From source to the published book.", "pt": "Do código-fonte ao livro publicado.", "es": "Del código fuente al libro publicado.", "fr": "Du code source au livre publié.", "de": "Vom Quellcode zum veröffentlichten Buch.", "it": "Dal sorgente al libro pubblicato.", "ja": "ソースから公開されたブックまで。", "ko": "소스에서 출판된 북까지.", "ru": "От исходников до опубликованной книги.", "zh-cn": "从源码到发布的图书。"},
    "dp.id": {l: "dev-pipeline" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "dp.src": {"en": "Source", "pt": "Código-fonte", "es": "Código fuente", "fr": "Code source", "de": "Quellcode", "it": "Sorgente", "ja": "ソース", "ko": "소스", "ru": "Исходники", "zh-cn": "源码"},
    "dp.build": {"en": "cargo build", "pt": "cargo build", "es": "cargo build", "fr": "cargo build", "de": "cargo build", "it": "cargo build", "ja": "cargo build", "ko": "cargo build", "ru": "cargo build", "zh-cn": "cargo build"},
    "dp.test": {"en": "cargo test", "pt": "cargo test", "es": "cargo test", "fr": "cargo test", "de": "cargo test", "it": "cargo test", "ja": "cargo test", "ko": "cargo test", "ru": "cargo test", "zh-cn": "cargo test"},
    "dp.gen": {"en": "Generators", "pt": "Geradores", "es": "Generadores", "fr": "Générateurs", "de": "Generatoren", "it": "Generatori", "ja": "ジェネレーター", "ko": "제너레이터", "ru": "Генераторы", "zh-cn": "生成器"},
    "dp.guards": {"en": "Guards", "pt": "Guardas", "es": "Guardas", "fr": "Gardes", "de": "Guards", "it": "Guardie", "ja": "ガード", "ko": "가드", "ru": "Проверки", "zh-cn": "守卫检查"},
    "dp.pub": {"en": "Publish", "pt": "Publicar", "es": "Publicar", "fr": "Publier", "de": "Veröffentlichen", "it": "Pubblica", "ja": "公開", "ko": "게시", "ru": "Публикация", "zh-cn": "发布"},
    # ---- dev-app-structure -----------------------------------------------
    "da.title": {"en": "Suite app anatomy", "pt": "Anatomia de um app da suíte", "es": "Anatomía de una app de la suite", "fr": "Anatomie d'une app de la suite", "de": "Anatomie einer Suite-App", "it": "Anatomia di un'app della suite", "ja": "スイートアプリの構造", "ko": "스위트 앱 구조", "ru": "Анатомия приложения набора", "zh-cn": "套件应用结构"},
    "da.desc": {"en": "How a suite app is wired: registry entry, UI, i18n and deep link.", "pt": "Como um app da suíte é ligado: registro, UI, i18n e deep link.", "es": "Cómo se conecta una app de la suite: registro, UI, i18n y enlace profundo.", "fr": "Comment une app de la suite est câblée : registre, UI, i18n et lien profond.", "de": "Wie eine Suite-App verdrahtet ist: Registry, UI, i18n und Deep Link.", "it": "Come è collegata un'app della suite: registro, UI, i18n e deep link.", "ja": "スイートアプリの接続方法：レジストリ、UI、i18n、ディープリンク。", "ko": "스위트 앱의 연결 방식: 레지스트리, UI, i18n, 딥 링크.", "ru": "Как связано приложение набора: реестр, UI, i18n и глубокая ссылка.", "zh-cn": "套件应用的连接方式：注册表、UI、i18n 与深链接。"},
    "da.id": {l: "dev-app-structure" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
    "da.registry": {"en": "Registry entry", "pt": "Entrada do registro", "es": "Entrada del registro", "fr": "Entrée du registre", "de": "Registry-Eintrag", "it": "Voce del registro", "ja": "レジストリエントリ", "ko": "레지스트리 항목", "ru": "Запись реестра", "zh-cn": "注册表条目"},
    "da.ui": {"en": "UI (HTML/JS)", "pt": "UI (HTML/JS)", "es": "UI (HTML/JS)", "fr": "UI (HTML/JS)", "de": "UI (HTML/JS)", "it": "UI (HTML/JS)", "ja": "UI（HTML/JS）", "ko": "UI(HTML/JS)", "ru": "UI (HTML/JS)", "zh-cn": "UI（HTML/JS）"},
    "da.i18n": {"en": "i18n catalogs", "pt": "Catálogos i18n", "es": "Catálogos i18n", "fr": "Catalogues i18n", "de": "i18n-Kataloge", "it": "Cataloghi i18n", "ja": "i18nカタログ", "ko": "i18n 카탈로그", "ru": "Каталоги i18n", "zh-cn": "i18n 目录"},
    "da.deeplink": {"en": "Deep link", "pt": "Deep link", "es": "Enlace profundo", "fr": "Lien profond", "de": "Deep Link", "it": "Deep link", "ja": "ディープリンク", "ko": "딥 링크", "ru": "Глубокая ссылка", "zh-cn": "深链接"},
    "da.suitepath": {l: "botui/ui/suite/<app>/" for l in ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]},
}

LOCALES = ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"]


def main() -> int:
    data = json.loads(ATLAS.read_text(encoding="utf-8"))
    labels = data["labels"]
    for locale in LOCALES:
        labels.setdefault(locale, {})
    added = 0
    for key, values in T.items():
        assert set(values) == set(LOCALES), f"{key} missing locales: {set(LOCALES) - set(values)}"
        for locale, text in values.items():
            labels[locale][key] = text
        added += 1
    ATLAS.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"add_botbook_atlas_labels: merged {added} label keys ({len(labels)} total)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
