# =============================================================================
# General Bots — ja — オフィス保存/エクスポートの結果 (#3270)
# プレースホルダー ({path}, {count}, {reason}, {code}, {fidelity}) は保持されます。
# =============================================================================

office-save-title-saved = 保存しました
office-save-title-degraded = 警告付きで保存しました
office-save-title-failed = 保存に失敗しました
office-save-title-exported = エクスポートしました
office-save-title-export-degraded = 警告付きでエクスポートしました

office-save-target-in-place = 元のファイルに書き込みました: {path}
office-save-target-copy = コピーとして書き込みました: {path}（開いたファイルは変更されていません）
office-save-target-model-only = General Bots にのみ保存しました — この項目には更新する Drive ファイルがありません。
office-save-target-unknown = サーバーは書き込んだファイルを報告しませんでした。
office-save-export-file = ファイル: {path}

office-save-fidelity-preserved = 忠実度: 保持 — 元のパッケージをそのまま維持
office-save-fidelity-regenerated = 忠実度: 再生成 — エディターモデルから再構築
office-save-fidelity-regenerated-theme = 忠実度: 再生成 — 再構築し、元のテーマを維持
office-save-fidelity-in-place = 忠実度: 元のファイル — 開いたファイルを更新
office-save-fidelity-model-only = 忠実度: エディターモデルのみ
office-save-fidelity-not-written = 忠実度: Drive に書き込まれていません
office-save-fidelity-unknown = 忠実度: {fidelity}

office-save-reason = 理由: {reason}
office-save-reason-structural-change = スライドの構造が変わりました
office-save-reason-text-patch-failed = 元のパッケージを変更できませんでした
office-save-reason-source-unreadable = 元のパッケージを読み取れませんでした
office-save-reason-no-source-package = 元のパッケージが保持されていません
office-save-reason-write-failed = Drive のファイルに書き込めませんでした
office-save-reason-export-failed = エクスポートを作成できませんでした
office-save-reason-bucket-not-writable = 元のバケットに書き込みできません
office-save-reason-no-snapshot = 元のブックが保持されていません
office-save-reason-non-ooxml-source = 元のファイルが OOXML パッケージではありません

office-save-cells-preserved = バイト単位で保持したセル: {count}
office-save-cells-reemitted = 再出力したセル: {count}

office-save-warning-degraded = 元の書式の一部が失われる可能性があります。
office-save-warning-not-written = エディターの内容は保存されましたが、Drive のファイルは更新されていません。
office-save-warning-rich-text-flattened = リッチテキストはプレーンテキストに変換されました。
office-save-warning-formula-structure-lost = 数式の共有/配列構造が失われました。
office-save-warning-worksheet-not-patched = ワークシートの一部が更新されていません。セルがエディターと一致しない可能性があります。
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = 開いたファイルは変更されていません: {path}
office-save-reason-doc-save-fidelity-refused = 書式を失わずにファイルを書き換えられませんでした
office-save-reason-package-not-refreshed = 保存された Word パッケージを更新できませんでした
office-save-reason-not-representable = Docs が書き戻せるのは .docx と .html ファイルだけです
office-save-reason-regenerate-failed = テキストから文書を再構築できませんでした
office-save-patch-not-preserved = 保持できなかった変更:
office-save-patch-paragraph-count-drift = ファイルには {source} 段落、エディタには {model} 段落あります。位置で対応付けるとファイルが壊れます。
office-save-patch-unpatchable-paragraph = 段落 {paragraph} には、書式を壊さずに書き換えられるテキストがありません。
office-save-patch-package-unreadable = 保存されたパッケージを読み取れませんでした（{detail}）。
office-save-patch-table-style-change = 表 {table} のスタイルまたは書式が変更されました。安全に書き戻すことはできません。
office-save-patch-table-structure-change = 表 {table} の行、列、結合、またはセル（空の行を含む）が変更されました。安全に書き戻すことはできません。
office-save-patch-docx-source-read-failed = 保存された Word パッケージを読み取れませんでした（{detail}）。
office-save-patch-docx-source-missing = 保存された Word パッケージが見つかりません（{detail}）。
office-save-patch-docx-preservation-conflict = 変更により保護されたコンテンツが切り離されるため、保存された Word パッケージは変更されませんでした（{detail}）。
office-save-rebuild-copy-action = 再構築したコピーを保存
office-save-rebuild-copy-detail = 開いている Drive ファイルはエディタのテキストから再構築されます。未対応の表の書式は保持されません。
office-save-warning-unknown = 警告: {code}
office-save-more-warnings = 他 {count} 件の警告

office-save-dismiss = 保存通知を閉じる
office-save-no-report = サーバーは保存結果を報告しませんでした。

office-save-classification-export = 分類: {label}
office-save-classification-downgrade = 分類: {label} — このエクスポートには透かしが適用されていません。
office-save-reason-source-conflict = 開いているファイルが開いた後に Drive で変更されました
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = 開いているファイルは読み取り専用か、このアカウントでは上書きできません
office-save-reason-derived-reference = 変更された数式がオフラインで追跡できない派生参照または追跡不能参照（定義名、構造化テーブル、スピル/配列範囲、循環、外部ブック、存在しないシート）に到達するため、ブックを安全に書き戻せませんでした
office-save-reason-untraceable-reference = 定義名または構造化テーブル参照をオフラインで追跡できません
office-save-reason-link-revoke-failed = 更新前にファイルの共有リンクを取り消せませんでした
office-save-reason-storage-unavailable = ブックのストレージが一時的に利用できません
office-save-reason-access-denied = このアカウントにはこの操作の権限がありません
office-save-reason-not-found = ブックが見つかりませんでした
office-save-reason-preview-incomplete = ブックはまだ最初のウィンドウのプレビューで、完全に読み込まれていません
office-save-reason-resource-limit = 要求がスプレッドシートのメモリ、サイズ、または範囲の上限を超えています
office-save-reason-server-busy = サーバーが別の Office エクスポートで混雑しています
office-save-reason-destination-exists = コピー先は既に存在します
office-save-reason-destination-mismatch = コピー先が正規の兄弟パスではありません
office-save-reason-destination-unsafe = コピー先が安全な兄弟パスではありません
office-save-reason-copy-unavailable = このブック状態ではコピーを保存できません
office-save-reason-copy-invalid = 生成されたコピーは有効な OOXML ブックではありませんでした
office-save-reason-worksheet-protected = シートまたは範囲がこの変更に対して保護されています
office-save-reason-calculation-not-checked = 保存されたブックの計算鮮度は確認されませんでした
office-save-failure-keeps-edits = Drive ファイルは更新されていません。編集内容は作業モデルに残ります。
office-save-next-step = 次の手順: {step}
office-save-next-step-write-denied = 兄弟ブックを書き込むには「コピーを保存」を使用するか、所有者に編集権限を依頼してください。
office-save-next-step-derived-reference = 影響を受ける数式または参照を削除または簡略化してから再試行してください。編集内容は作業モデルに残ります。
office-save-next-step-link-revoke-failed = 保存を再試行してください。失敗が続く場合は、管理者にファイルの共有リンクを確認するよう依頼してください。
office-save-next-step-source-conflict = 再度保存する前に、最新の Drive ファイルを再読み込みするか「コピーを保存」を使用してください。編集内容は作業モデルに残ります。
office-save-next-step-write-failed = 自動再試行を待つか、接続が復元されてから再度保存してください。編集内容は作業モデルに残ります。
office-save-next-step-storage-unavailable = 接続が復元されてから再試行してください。編集内容は作業モデルに残ります。
office-save-next-step-access-denied = ブックの所有者に編集権限を依頼するか、正しいアカウントでサインインしてから再試行してください。
office-save-next-step-not-found = 再試行する前にブック一覧を再読み込みするか、ブックを再度保存してください。
office-save-next-step-preview-incomplete = ブック全体の読み込みが完了してから再度保存してください。
office-save-next-step-resource-limit = ブックのサイズ、セル数、または要求範囲を減らしてから再試行してください。
office-save-next-step-server-busy = 数秒待ってから再試行してください。編集内容は作業モデルに残ります。
office-save-next-step-destination-exists = 別の保存先を選ぶか、既存のファイルを削除してから再試行してください。
office-save-next-step-destination-mismatch = 保存状態が提示する正規の兄弟保存先 .gbsheet.xlsx を使用してください。
office-save-next-step-destination-unsafe = 保存状態が提示する正規の兄弟保存先 .gbsheet.xlsx を使用してください。
office-save-next-step-copy-unavailable = ブックを再度保存し、読み取り専用の書き込み拒否後に提示されるコピー操作を使用してください。
office-save-next-step-copy-invalid = コピーを再試行してください。失敗が続く場合はブックを簡略化するか、サポートに連絡してください。
office-save-next-step-worksheet-protected = 保護されたシートまたは範囲を所有者アカウントで解除してから再試行してください。
office-save-next-step-generic = エラーを確認し、必要なら最新バージョンを再読み込みしてから再試行してください。編集内容は作業モデルに残ります。
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = リリースのロールバックスイッチにより新しい Rust Office 書き込みが停止されています
office-save-reason-release-config-invalid = Office リリース設定が無効なため、新しい Rust 書き込みはフェイルクローズで拒否されます
office-save-reason-release-feature-disabled = この操作の Rust Office 機能スイッチが有効になっていません
office-save-reason-release-tenant-not-opted-in = このワークスペースは新しい Rust Office 書き込みにオプトインされていません
office-save-reason-release-shadow-read-only = シャドウモードは出力を読み取り専用で比較するため、変更を保存できません
office-save-reason-release-capability-unavailable = この新しい Rust Office 書き込みは選択した形式または操作では利用できません
office-save-reason-mpp-native-write-disabled = Microsoft Project (.mpp) のネイティブ書き込みは無効です
office-save-next-step-release-rollback = 編集内容は保持されました。既存の保存ルートを使用するか、管理者に新しい書き込みの再有効化を依頼してください。自動的に再試行されません。
office-save-next-step-release-config-invalid = 編集内容は保持されました。管理者にリリース設定の修正を依頼してください。新しい書き込みは使用されませんでした。
office-save-next-step-release-feature-disabled = 編集内容は保持されました。既存の保存ルートを使用するか、管理者にテストワークスペース向けの機能有効化を依頼してください。
office-save-next-step-release-tenant-not-opted-in = 編集内容は保持されました。既存の保存ルートを使用するか、管理者にこのテストワークスペースのオプトインを依頼してください。
office-save-next-step-release-shadow-read-only = 編集内容は保持されました。既存の保存ルートを使用してください。シャドウモードは書き込みません。
office-save-next-step-release-capability-unavailable = 編集内容は保持されました。既存の保存ルートを使用してください。拒否された新しい書き込みは自動的に再試行されません。
office-save-next-step-mpp-native-write-disabled = 代わりに Microsoft Project XML をエクスポートしてください。編集内容は保持され、.mpp ファイルは書き込まれていません。
office-save-reason-block-patch-invalid = コンパクトなブロック編集が保存済みのドキュメントリビジョンと一致しません
office-save-next-step-block-patch-invalid = 最新のリビジョンを再読み込みしてから編集を再試行してください。ローカルの変更はエディターに残ります。
office-save-reason-timing-change = アニメーションと画面切り替えのタイミングが変更されました
