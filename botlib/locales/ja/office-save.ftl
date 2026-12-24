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
office-save-fidelity-html = 忠実度: HTML コピー — Office パッケージなし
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
office-save-warning-html-only = 開いた Office ファイルは更新されず、General Bots のコピーのみが変更されました。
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
