# =============================================================================
# General Bots — ja — 翻訳ワークスペース (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# 画面構成
# -----------------------------------------------------------------------------
translation-title = 翻訳
translation-subtitle = 文書を翻訳し、各セグメントを確認してバージョンを承認します。
translation-refresh = 更新
translation-new-draft = 新しい下書き
translation-review = レビュー
translation-drafts = 下書き
translation-drafts-empty = 下書きはまだありません。
translation-segments = セグメント
translation-segments-empty = この下書きにはセグメントがありません。
translation-segments-count = セグメント: { $count }
translation-review-empty = 下書きを開始するか、一覧から選択してください。
translation-versions = バージョン
translation-versions-empty = 承認済みのバージョンはまだありません。
translation-export-empty = 書き出せる内容がまだありません。

# -----------------------------------------------------------------------------
# 入力パネル
# -----------------------------------------------------------------------------
translation-field-title = タイトル
translation-field-title-placeholder = 無題の下書き
translation-field-source = 原文
translation-field-source-placeholder = 翻訳するテキストを貼り付け
translation-field-source-language = 原文の言語
translation-field-target-language = 訳文の言語
translation-field-strategy = 戦略
translation-field-mode = モード
translation-field-glossaries = 用語集
translation-field-glossary-name = 用語集の名前
translation-field-glossary-terms = 用語
translation-field-glossary-terms-placeholder = 1行に1用語: 原文 = 訳文
translation-mode-fast = 高速
translation-mode-faithful = 厳密
translation-mode-hint = 高速は1回の処理で翻訳します。厳密は各セグメントに用語集を適用します。
translation-glossary-new = 用語を追加
translation-glossary-none = 用語集はまだありません。
translation-glossary-required = 厳密モードには用語集または1つ以上の用語が必要です。
translation-glossary-skipped = スキップした行: { $count }
translation-source-lang-auto = 自動検出

# -----------------------------------------------------------------------------
# 操作
# -----------------------------------------------------------------------------
translation-action-detect = 言語を検出
translation-action-start = 下書きを作成
translation-action-translate = 翻訳
translation-action-cancel = 実行を中止
translation-action-approve = バージョンを承認
translation-action-save = 保存
translation-action-restore = 復元
translation-action-create-glossary = 用語集を保存
translation-action-export-csv = CSV で書き出す
translation-action-export-text = テキストで書き出す

# -----------------------------------------------------------------------------
# レビュー
# -----------------------------------------------------------------------------
translation-col-position = 位置
translation-col-source = 原文
translation-col-target = 訳文
translation-col-status = 状態
translation-detected = 検出: { $language } ({ $confidence }%)
translation-detected-none = 言語はまだ検出されていません。
translation-approve-note = 承認メモ
translation-approve-note-placeholder = 変更内容（履歴用）
translation-meta-pair = { $source } から { $target } へ
translation-meta-version = バージョン { $version }
translation-meta-cost = 費用: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# 予算
# -----------------------------------------------------------------------------
translation-budget-unlimited = 予算: 無制限
translation-budget-left = 残りの予算: { $amount }
translation-budget-reached = 予算に達しました

# -----------------------------------------------------------------------------
# セグメントと実行の状態
# -----------------------------------------------------------------------------
translation-status-pending = 保留中
translation-status-translated = 翻訳済み
translation-status-edited = 編集済み
translation-status-draft = 下書き
translation-status-approved = 承認済み
translation-run-queued = 待機中
translation-run-running = 実行中
translation-run-done = 完了
translation-run-failed = 失敗
translation-run-cancelled = 中止

# -----------------------------------------------------------------------------
# 通知と拒否
# -----------------------------------------------------------------------------
translation-notice-started = 下書きを作成しました。
translation-notice-translating = 翻訳中です。各セグメントは準備でき次第表示されます。
translation-notice-translated = 翻訳が完了しました。
translation-notice-approved = バージョンを承認しました。
translation-notice-restored = バージョンを復元しました。
translation-notice-saved = セグメントを保存しました。
translation-notice-glossary = 用語集を保存しました。
translation-empty-source = 先に翻訳するテキストを貼り付けてください。
translation-empty-glossary = そのテキストから用語の組を読み取れませんでした。
translation-error-generic = このリクエストを完了できませんでした。
translation-error-access-denied = この翻訳ワークスペースにアクセスする権限がありません。
translation-error-no-provider = このボットには翻訳プロバイダーが設定されていません。
translation-error-budget = この実行の翻訳予算は使い切りました。
translation-error-nothing-pending = この下書きのセグメントはすべて翻訳済みです。

# -----------------------------------------------------------------------------
# 用語集レビュー (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = 用語集との相違
translation-glossary-difference = { $source } は { $target } にすべきです
translation-action-resolve = 用語を適用
translation-notice-resolved = 用語集の用語を適用しました。
translation-error-difference = この用語集との相違はすでに解消されています。

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = 次の未確認
translation-direction = { $source } → { $target }
translation-estimate-done = 有料操作は保留中ではありません。
translation-estimate-usage = 推定使用量: { $count } セグメントで約 { $tokens } トークン
translation-review-complete = 確認完了。未確認のセグメントは残っていません。
translation-review-wrap = 確認の末尾に達しました。最初の未確認セグメントに戻ります。
