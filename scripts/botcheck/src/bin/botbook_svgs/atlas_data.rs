//! Screen-atlas label additions merged into labels.json.

pub const LOCALES: [&str; 10] = ["en", "pt", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-cn"];

/// Tab-separated rows: key, then one value per locale in `LOCALES` order.
pub const TABLE: &str = r##"ld.title	GB Lite Drive screen	Tela do Drive do GB Lite	Pantalla de Drive de GB Lite	Écran Drive de GB Lite	GB-Lite-Drive-Ansicht	Schermata Drive di GB Lite	GB Liteのドライブ画面	GB Lite 드라이브 화면	Экран Drive в GB Lite	GB Lite 云盘界面
ld.desc	Wireframe of the GB Lite Drive file view.	Estrutura da visualização de arquivos do GB Lite.	Esquema de la vista de archivos de GB Lite.	Structure de la vue des fichiers de GB Lite.	 Drahtgittermodell der Dateiansicht in GB Lite.	Struttura della vista file di GB Lite.	GB Liteのファイルビューのワイヤーフレーム。	GB Lite 파일 보기 와이어프레임.	Каркас окна файлов GB Lite.	GB Lite 文件视图线框图。
ld.id	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive	lite-drive
ld.navChat	Chat	Chat	Chat	Chat	Chat	Chat	チャット	채팅	Чат	聊天
ld.navDrive	Drive	Drive	Drive	Drive	Drive	Drive	ドライブ	드라이브	Drive	云盘
ld.navSettings	Settings	Configurações	Configuración	Paramètres	Einstellungen	Impostazioni	設定	설정	Настройки	设置
ld.newChat	New chat	Novo chat	Nuevo chat	Nouveau chat	Neuer Chat	Nuova chat	新しいチャット	새 채팅	Новый чат	新聊天
ld.today	Today	Hoje	Hoy	Aujourd'hui	Heute	Oggi	今日	오늘	Сегодня	今天
ld.myFiles	My files	Meus arquivos	Mis archivos	Mes fichiers	Meine Dateien	I miei file	マイファイル	내 파일	Мои файлы	我的文件
ld.attachments	Chat attachments	Anexos do chat	Adjuntos del chat	Pièces jointes du chat	Chat-Anhänge	Allegati della chat	チャットの添付ファイル	채팅 첨부 파일	Вложения чата	聊天附件
ld.upload	Upload	Enviar	Subir	Importer	Hochladen	Carica	アップロード	업로드	Загрузить	上传
ld.newFolder	New folder	Nova pasta	Nueva carpeta	Nouveau dossier	Neuer Ordner	Nuova cartella	新しいフォルダー	새 폴더	Новая папка	新建文件夹
ld.recent	Recent	Recentes	Recientes	Récents	Neueste	Recenti	最近	최근	Недавние	最近
ld.starred	Starred	Favoritados	Destacados	Favoris	Mit Stern	Preferiti	スター付き	중요 표시	Избранное	已加星标
ld.trash	Trash	Lixeira	Papelera	Corbeille	Papierkorb	Cestino	ゴミ箱	휴지통	Корзина	回收站
ls.title	GB Lite settings screen	Tela de configurações do GB Lite	Pantalla de configuración de GB Lite	Écran des paramètres de GB Lite	GB-Lite-Einstellungen	Schermata impostazioni di GB Lite	GB Liteの設定画面	GB Lite 설정 화면	Экран настроек GB Lite	GB Lite 设置界面
ls.desc	Wireframe of the GB Lite settings view.	Estrutura da tela de configurações do GB Lite.	Esquema de la vista de configuración de GB Lite.	Structure de la vue des paramètres de GB Lite.	Drahtgittermodell der Einstellungsansicht in GB Lite.	Struttura della vista impostazioni di GB Lite.	GB Liteの設定ビューのワイヤーフレーム。	GB Lite 설정 보기 와이어프레임.	Каркас окна настроек GB Lite.	GB Lite 设置视图线框图。
ls.id	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings	lite-settings
ls.settings	Settings	Configurações	Configuración	Paramètres	Einstellungen	Impostazioni	設定	설정	Настройки	设置
ls.appearance	Appearance	Aparência	Apariencia	Apparence	Erscheinungsbild	Aspetto	外観	모양	Оформление	外观
ls.language	Language	Idioma	Idioma	Langue	Sprache	Lingua	言語	언어	Язык	语言
ls.save	Save	Salvar	Guardar	Enregistrer	Speichern	Salva	保存	저장	Сохранить	保存
ls.search	Search…	Pesquisar…	Buscar…	Rechercher…	Suchen…	Cerca…	検索…	검색…	Поиск…	搜索…
ss.title	General Bots suite shell	Shell da suíte General Bots	Interfaz de la suite General Bots	Coquille de la suite General Bots	General-Bots-Suite-Oberfläche	Shell della suite General Bots	General Botsスイートのシェル	General Bots 스위트 셸	Оболочка набора General Bots	General Bots 套件外壳
ss.desc	Wireframe of the suite desktop with conversations, launcher and settings.	Estrutura da área de trabalho da suíte com conversas, launcher e configurações.	Esquema del escritorio de la suite con conversaciones, lanzador y configuración.	Structure du bureau de la suite avec conversations, lanceur et paramètres.	Drahtgittermodell des Suite-Desktops mit Unterhaltungen, Launcher und Einstellungen.	Struttura del desktop della suite con conversazioni, launcher e impostazioni.	会話・ランチャー・設定を備えたスイートデスクトップのワイヤーフレーム。	대화, 런처, 설정이 있는 스위트 데스크톱 와이어프레임.	Каркас рабочего стола набора: разговоры, запуск, настройки.	套件桌面线框图：会话、启动器与设置。
ss.id	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite	standard-suite
ss.brand	General Bots	General Bots	General Bots	General Bots	General Bots	General Bots	General Bots	General Bots	General Bots	General Bots
ss.newConv	New conversation	Nova conversa	Nueva conversación	Nouvelle conversation	Neue Unterhaltung	Nuova conversazione	新しい会話	새 대화	Новый разговор	新对话
ss.conversations	Conversations	Conversas	Conversaciones	Conversations	Unterhaltungen	Conversazioni	会話	대화	Разговоры	会话
ss.settings	Open settings	Abrir configurações	Abrir configuración	Ouvrir les paramètres	Einstellungen öffnen	Apri impostazioni	設定を開く	설정 열기	Открыть настройки	打开设置
ss.feedback	Feedback	Feedback	Comentarios	Commentaires	Feedback	Feedback	フィードバック	피드백	Отзыв	反馈
ss.appChat	Chat	Chat	Chat	Chat	Chat	Chat	チャット	채팅	Чат	聊天
ss.appDrive	Explorer	Explorer	Explorer	Explorer	Explorer	Explorer	Explorer	Explorer	Explorer	Explorer
ss.appSheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets
ss.appDocs	Docs	Docs	Docs	Docs	Docs	Docs	Docs	Docs	Docs	Docs
ss.appMail	Mail	Mail	Mail	Mail	Mail	Mail	メール	메일	Почта	邮件
ss.appCalendar	Calendar	Calendário	Calendario	Calendrier	Kalender	Calendario	カレンダー	캘린더	Календарь	日历
sc.title	General Bots chat screen	Tela de chat do General Bots	Pantalla de chat de General Bots	Écran de chat de General Bots	General-Bots-Chat-Ansicht	Schermata chat di General Bots	General Botsのチャット画面	General Bots 채팅 화면	Экран чата General Bots	General Bots 聊天界面
sc.desc	Wireframe of the chat conversation view.	Estrutura da visualização da conversa.	Esquema de la vista de conversación.	Structure de la vue de conversation.	Drahtgittermodell der Unterhaltungsansicht.	Struttura della vista conversazione.	会話ビューのワイヤーフレーム。	대화 보기 와이어프레임.	Каркас окна разговора.	对话视图线框图。
sc.id	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat	standard-chat
sc.attach	Attach file	Anexar arquivo	Adjuntar archivo	Joindre un fichier	Datei anhängen	Allega file	ファイルを添付	파일 첨부	Прикрепить файл	附加文件
sc.send	Send	Enviar	Enviar	Envoyer	Senden	Invia	送信	보내기	Отправить	发送
sc.model	Model	Modelo	Modelo	Modèle	Modell	Modello	モデル	모델	Модель	模型
sc.agents	Agents	Agentes	Agentes	Agents	Agenten	Agenti	エージェント	에이전트	Агенты	智能体
sc.today	Today	Hoje	Hoy	Aujourd'hui	Heute	Oggi	今日	오늘	Сегодня	今天
sh.title	Sheets screen	Tela do Sheets	Pantalla de Sheets	Écran de Sheets	Sheets-Ansicht	Schermata di Sheets	Sheetsの画面	Sheets 화면	Экран Sheets	Sheets 界面
sh.desc	Wireframe of the Sheets app with sidebar tabs and formula bar.	Estrutura do app Sheets com abas laterais e barra de fórmulas.	Esquema de la app Sheets con pestañas laterales y barra de fórmulas.	Structure de l'app Sheets avec onglets latéraux et barre de formule.	Drahtgittermodell der Sheets-App mit Seitenreitern und Formelleiste.	Struttura dell'app Sheets con schede laterali e barra delle formule.	サイドバータブと数式バーを備えたSheetsのワイヤーフレーム。	사이드바 탭과 수식 표시줄이 있는 Sheets 와이어프레임.	Каркас приложения Sheets с боковыми вкладками и строкой формул.	带有侧边标签和公式栏的 Sheets 线框图。
sh.id	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet	standard-sheet
sh.app	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets	Sheets
sh.files	Files	Arquivos	Archivos	Fichiers	Dateien	File	ファイル	파일	Файлы	文件
sh.panels	Panels	Painéis	Paneles	Panneaux	Panels	Pannelli	パネル	패널	Панели	面板
sh.charts	Charts	Gráficos	Gráficos	Graphiques	Diagramme	Grafici	グラフ	차트	Диаграммы	图表
sh.named	Named Ranges	Intervalos nomeados	Rangos con nombre	Plages nommées	Benannte Bereiche	Intervalli denominati	名前付き範囲	이름 범위	Именованные диапазоны	命名范围
sh.validations	Validations	Validações	Validaciones	Validations	Validierungen	Convalide	入力規則	유효성 검사	Проверки	数据验证
sh.conditional	Conditional Formatting	Formatação condicional	Formato condicional	Mise en forme conditionnelle	Bedingte Formatierung	Formattazione condizionale	条件付き書式	조건부 서식	Условное форматирование	条件格式
sh.external	External Links	Links externos	Vínculos externos	Liens externes	Externe Verknüpfungen	Collegamenti esterni	外部リンク	외부 링크	Внешние ссылки	外部链接
sh.comments	Comments	Comentários	Comentarios	Commentaires	Kommentare	Commenti	コメント	메모	Комментарии	批注
sh.protection	Protection	Proteção	Protección	Protection	Schutz	Protezione	保護	보호	Защита	保护
osv.title	Services around botserver	Serviços ao redor do botserver	Servicios alrededor de botserver	Services autour de botserver	Dienste um botserver	Servizi attorno a botserver	botserverを取り巻くサービス	botserver 주변 서비스	Службы вокруг botserver	botserver 周边的服务
osv.desc	Diagram of the services a General Bots deployment runs.	Diagrama dos serviços de uma implantação General Bots.	Diagrama de los servicios de un despliegue de General Bots.	Diagramme des services d'un déploiement General Bots.	Diagramm der Dienste einer General-Bots-Bereitstellung.	Diagramma dei servizi di un deployment General Bots.	General Botsデプロイが実行するサービスの図。	General Bots 배포가 실행하는 서비스 다이어그램.	Схема служб развёртывания General Bots.	General Bots 部署所运行服务的示意图。
osv.id	ops-services	ops-services	ops-services	ops-services	ops-services	ops-services	ops-services	ops-services	ops-services	ops-services
osv.botserver	botserver	botserver	botserver	botserver	botserver	botserver	botserver	botserver	botserver	botserver
osv.suite	Suite UI	UI da suíte	UI de la suite	UI de la suite	Suite-UI	UI della suite	スイートUI	스위트 UI	UI набора	套件界面
osv.postgres	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL	PostgreSQL
osv.valkey	Valkey cache	Cache Valkey	Caché Valkey	Cache Valkey	Valkey-Cache	Cache Valkey	Valkeyキャッシュ	Valkey 캐시	Кэш Valkey	Valkey 缓存
osv.qdrant	Qdrant vectors	Vetores Qdrant	Vectores Qdrant	Vecteurs Qdrant	Qdrant-Vektoren	Vettori Qdrant	Qdrantベクトル	Qdrant 벡터	Векторы Qdrant	Qdrant 向量
osv.storage	Object storage	Armazenamento de objetos	Almacenamiento de objetos	Stockage d'objets	Objektspeicher	Archiviazione oggetti	オブジェクトストレージ	오브젝트 스토리지	Хранилище объектов	对象存储
osv.mail	Mail	E-mail	Correo	Messagerie	Mail	Posta	メール	메일	Почта	邮件
osv.channels	Channels	Canais	Canales	Canaux	Kanäle	Canali	チャネル	채널	Каналы	渠道
osv.models	Model providers	Provedores de modelo	Proveedores de modelos	Fournisseurs de modèles	Modellanbieter	Provider di modelli	モデルプロバイダー	모델 공급자	Провайдеры моделей	模型提供商
ob.title	First-boot wizard	Assistente do primeiro boot	Asistente del primer arranque	Assistant de premier démarrage	Erststart-Assistent	Procedura del primo avvio	初回起動ウィザード	첫 부팅 마법사	Мастер первого запуска	首次启动向导
ob.desc	The first-run wizard steps shown after the first boot.	As etapas do assistente exibidas após o primeiro boot.	Los pasos del asistente que aparecen tras el primer arranque.	Les étapes de l'assistant affichées après le premier démarrage.	Die Schritte des Assistenten nach dem ersten Start.	I passaggi della procedura mostrati dopo il primo avvio.	初回起動後に表示されるウィザードのステップ。	첫 부팅 후 표시되는 마법사 단계.	Шаги мастера, показываемые после первого запуска.	首次启动后显示的向导步骤。
ob.id	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot	ops-first-boot
ob.welcome	Welcome to General Bots	Bem-vindo ao General Bots	Bienvenido a General Bots	Bienvenue dans General Bots	Willkommen bei General Bots	Benvenuto in General Bots	General Botsへようこそ	General Bots에 오신 것을 환영합니다	Добро пожаловать в General Bots	欢迎使用 General Bots
ob.s1	LLM Provider	Provedor de LLM	Proveedor de LLM	Fournisseur LLM	LLM-Anbieter	Provider LLM	LLMプロバイダー	LLM 공급자	Провайдер LLM	LLM 提供商
ob.s2	User Profile	Perfil do usuário	Perfil de usuario	Profil utilisateur	Benutzerprofil	Profilo utente	ユーザープロフィール	사용자 프로필	Профиль пользователя	用户资料
ob.s3	Bot Config	Configuração do bot	Configuración del bot	Config du bot	Bot-Konfiguration	Config del bot	ボット設定	봇 구성	Конфигурация бота	机器人配置
ob.s4	Training	Treinamento	Entrenamiento	Formation	Training	Addestramento	トレーニング	학습	Обучение	训练
dp.title	Build and publish pipeline	Pipeline de build e publicação	Flujo de compilación y publicación	Chaîne de build et de publication	Build- und Veröffentlichungspipeline	Pipeline di build e pubblicazione	ビルドと公開のパイプライン	빌드 및 게시 파이프라인	Конвейер сборки и публикации	构建与发布流水线
dp.desc	From source to the published book.	Do código-fonte ao livro publicado.	Del código fuente al libro publicado.	Du code source au livre publié.	Vom Quellcode zum veröffentlichten Buch.	Dal sorgente al libro pubblicato.	ソースから公開されたブックまで。	소스에서 출판된 북까지.	От исходников до опубликованной книги.	从源码到发布的图书。
dp.id	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline	dev-pipeline
dp.src	Source	Código-fonte	Código fuente	Code source	Quellcode	Sorgente	ソース	소스	Исходники	源码
dp.build	cargo build	cargo build	cargo build	cargo build	cargo build	cargo build	cargo build	cargo build	cargo build	cargo build
dp.test	cargo test	cargo test	cargo test	cargo test	cargo test	cargo test	cargo test	cargo test	cargo test	cargo test
dp.gen	Generators	Geradores	Generadores	Générateurs	Generatoren	Generatori	ジェネレーター	제너레이터	Генераторы	生成器
dp.guards	Guards	Guardas	Guardas	Gardes	Guards	Guardie	ガード	가드	Проверки	守卫检查
dp.pub	Publish	Publicar	Publicar	Publier	Veröffentlichen	Pubblica	公開	게시	Публикация	发布
da.title	Suite app anatomy	Anatomia de um app da suíte	Anatomía de una app de la suite	Anatomie d'une app de la suite	Anatomie einer Suite-App	Anatomia di un'app della suite	スイートアプリの構造	스위트 앱 구조	Анатомия приложения набора	套件应用结构
da.desc	How a suite app is wired: registry entry, UI, i18n and deep link.	Como um app da suíte é ligado: registro, UI, i18n e deep link.	Cómo se conecta una app de la suite: registro, UI, i18n y enlace profundo.	Comment une app de la suite est câblée : registre, UI, i18n et lien profond.	Wie eine Suite-App verdrahtet ist: Registry, UI, i18n und Deep Link.	Come è collegata un'app della suite: registro, UI, i18n e deep link.	スイートアプリの接続方法：レジストリ、UI、i18n、ディープリンク。	스위트 앱의 연결 방식: 레지스트리, UI, i18n, 딥 링크.	Как связано приложение набора: реестр, UI, i18n и глубокая ссылка.	套件应用的连接方式：注册表、UI、i18n 与深链接。
da.id	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure	dev-app-structure
da.registry	Registry entry	Entrada do registro	Entrada del registro	Entrée du registre	Registry-Eintrag	Voce del registro	レジストリエントリ	레지스트리 항목	Запись реестра	注册表条目
da.ui	UI (HTML/JS)	UI (HTML/JS)	UI (HTML/JS)	UI (HTML/JS)	UI (HTML/JS)	UI (HTML/JS)	UI（HTML/JS）	UI(HTML/JS)	UI (HTML/JS)	UI（HTML/JS）
da.i18n	i18n catalogs	Catálogos i18n	Catálogos i18n	Catalogues i18n	i18n-Kataloge	Cataloghi i18n	i18nカタログ	i18n 카탈로그	Каталоги i18n	i18n 目录
da.deeplink	Deep link	Deep link	Enlace profundo	Lien profond	Deep Link	Deep link	ディープリンク	딥 링크	Глубокая ссылка	深链接
da.suitepath	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/	botui/ui/suite/<app>/
"##;
