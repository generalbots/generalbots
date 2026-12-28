# #4001 — Vision: ジョブ ID で複数ページのスキャンを再開

vision-scan-heading = 文書をスキャン
vision-scan-subtitle = 複数ページのスキャンを、再アップロードせずにジョブ ID で再開します。
vision-scan-choose = 文書をスキャン
vision-scan-new = 新しいスキャン…
vision-scan-new-hint = ファイルを再アップロードし、サーバーで新しいジョブを開始します。
vision-scan-hint = PDF、PNG、JPEG、GIF、WEBP、TIFF（最大 32 MB）。複数ページのスキャンはサーバーで実行されます。ファイルを再アップロードせずにジョブ ID で再開できます。
vision-scan-reopen-label = ジョブ ID で再開
vision-scan-reopen-placeholder = ジョブ ID を貼り付け
vision-scan-reopen = 再開
vision-scan-retry-status = 状態を再確認
vision-scan-recent-heading = 最近の文書ジョブ
vision-scan-status-queued = 待機中
vision-scan-status-running = ページをスキャン中
vision-scan-status-completed = スキャン完了
vision-scan-complete-with-failures = 失敗したページありで完了
vision-scan-status-failed = スキャン失敗
vision-scan-status-expired = 利用できません
vision-scan-status-read-failed = 状態を取得できません
vision-scan-status-unknown = 記録なし
vision-scan-status-waiting = ジョブを待機中
vision-scan-status-submitting = 送信中…
vision-scan-status-submit-failed = 送信に失敗しました
vision-scan-status-submit-unknown = 送信が未確認です
vision-scan-status-invalid-id = 無効なジョブ ID
vision-scan-page-status-completed = テキストレイヤー
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = 失敗
vision-scan-output-text = テキスト
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {total} ページ中 {reported} ページ
vision-scan-pages-heading = ページ
vision-scan-page = ページ {page}
vision-scan-page-blocks = {count} ブロック
vision-scan-failed-pages = 失敗したページ: {pages}
vision-scan-total-pages = {count} ページ
vision-scan-failed-count = {count} 件失敗
vision-scan-no-outputs = このジョブではまだテキスト、Markdown、JSON が返されていません。
vision-scan-copy = コピー
vision-scan-copied = クリップボードにコピーしました
vision-scan-copy-failed = 出力をコピーできませんでした
vision-scan-job-id = ジョブ {id}
vision-scan-untitled = 文書
vision-scan-partial = 一部のページが失敗しました。以下の出力は成功したページのみを対象としており、この文書は完全ではありません。
vision-scan-expired = ジョブ {id} は利用できなくなりました。
vision-scan-expired-hint = サーバーは文書ジョブをメモリに一定数だけ保持し、再起動時またはキューがいっぱいになったときに破棄します。自動で再処理は行われていません。新しいスキャンを選んで文書を再アップロードしてください。
vision-scan-read-failed = ジョブの状態を読み取れませんでした。新しい送信は行われていません。
vision-scan-waiting-hint = 送信をまだ確認中です。このページはファイルを再アップロードせずにジョブ一覧を確認し続けます。
vision-scan-submit-unknown-hint = サーバーがジョブを確認する前にネットワークが切断されました。まだ実行中の可能性があります。状態を再確認すると、再アップロードせずに最近のジョブを確認します。
vision-scan-recent-failed = 最近の文書ジョブを読み込めませんでした。
vision-scan-empty = 文書スキャンは記録されていません。
vision-scan-file-type = PDF または画像（PNG、JPEG、GIF、WEBP、TIFF）を選択してください。
vision-scan-file-size = ファイルが大きすぎます（最大 32 MB）。
vision-scan-file-read-failed = ファイルを読み取れませんでした。
vision-scan-reading = ファイルを読み込み中…
vision-scan-invalid-id = 無効なジョブ ID

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = このモードの認識は、このサーバーではまだ利用できません。画像をアップロードして、検証可能な証拠と未対応であることを明示した結果を記録してください。
vision-analysis-sign-in = 画像を分析するにはサインインしてください。
vision-analysis-forbidden = 画像を分析する権限がありません。
vision-analysis-invalid-image = サーバーはこのファイルを対応画像として読み取れませんでした。
vision-analysis-rate-limited = リクエストが多すぎます。少し待ってから再試行してください。
vision-history-sign-in = 分析履歴を表示するにはサインインしてください。
vision-history-forbidden = この分析履歴を表示する権限がありません。
vision-review-sign-in = この分析を再度開くにはサインインしてください。
vision-review-forbidden = この分析を再度開く権限がありません。
vision-review-not-found = この分析実行はもう利用できません。
vision-review-load-failed = この分析を再度開けませんでした。接続を確認して再試行してください。

# Barcode list labels (#4788)
vision-barcode-list-label = 検出されたコード
vision-barcode-empty = 画像にバーコードが見つかりません
