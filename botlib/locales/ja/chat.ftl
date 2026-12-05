# General Bots — ja — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = 送信中…
status-slow = プロバイダーが遅いです… まだ待機中
chat-slow-hint = モデルの応答が遅いです — 停止して再試行できます。

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = モデルと送信先
chat-engine-on-this-computer = このコンピューター上
chat-engine-on-your-network = 社内ネットワーク上
chat-engine-network-with-host = 社内ネットワーク上（{ $host }）
chat-engine-external = 外部
chat-engine-external-with-host = 外部: { $host }
chat-external-confirm-title = 確認
chat-external-confirm-body = { $model } を選択しました。入力・添付した内容は、このコンピューターの外にある { $host } に送信されます。続行しますか？
chat-external-confirm-denied = このホストは以前に拒否されています。本当に続行する場合のみ進んでください。
chat-external-confirm-cancel = キャンセル
chat-external-confirm-stay-local = ローカルモデルのまま
chat-external-confirm-continue = 続行
chat-author-you = あなた
chat-author-assistant = アシスタント

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = 使用量と上限を表示
chat-usage-fast = 高速
chat-usage-fast-title = より速く短い回答。使用量が増えます。
chat-usage-title = 使用量と上限
chat-usage-close = 閉じる
chat-usage-limits = 上限
chat-usage-current = 使用中
chat-usage-no-model = 有効なモデルなし
chat-usage-refresh = 更新
chat-usage-refreshing = 更新中…
chat-usage-refresh-failed = 現在更新できませんでした。
chat-usage-checked-at = { $time } に更新
chat-usage-loading = 上限を読み込み中…
chat-usage-unavailable = 使用量と上限は現在利用できません。
chat-usage-empty = このサーバーはエンジンの上限を報告しません。
chat-usage-no-bars = このエンジンは上限も更新時期も報告しません。プロバイダーに確認してください。
chat-usage-local-open = 上限も費用もありません。制限はこのコンピューターの容量です。
chat-usage-local-hw = { $device } · ビデオメモリ { $vram } GB
chat-usage-unlimited = 上限なし
chat-usage-provenance = この値の読み取り方法: { $parts }
chat-usage-seen = 確認 { $when }
chat-usage-refresh-note = 現在読み取れませんでした。最後に判明した値を表示しています。
chat-usage-adjust = 設定で上限を調整
chat-usage-reset-unknown = 更新時期は未報告
chat-usage-value-left-of = { $limit } 中 { $remaining } 残り
chat-usage-value-left = 残り { $remaining }
chat-usage-value-limit = 上限 { $limit }
chat-usage-reset-midnight = 深夜0時に更新
chat-usage-reset-at = { $time } に更新
chat-usage-reset-on = { $when } に更新
chat-usage-window-5h = 5時間の枠
chat-usage-window-weekly = 週間上限
chat-usage-window-requests = リクエスト
chat-usage-window-tokens = トークン
chat-usage-window-input = 入力トークン
chat-usage-window-output = 出力トークン
chat-usage-window-daily = 1日の上限
chat-usage-window-weekly-opus = 週間上限 · Opus
chat-usage-window-weekly-sonnet = 週間上限 · Sonnet
chat-usage-window-plan = プランの割り当て
chat-usage-status-within = 上限内
chat-usage-status-warning = 上限に接近
chat-usage-status-rejected = 割り当てを使い切りました
chat-usage-how-live = 更新時にサービスから読み取り
chat-usage-how-answer = 各回答ごとに報告
chat-usage-how-none = 割り当てが尽きたときだけ通知
chat-usage-source-session = エージェントのセッション
chat-usage-source-service = サービスから読み取り
chat-usage-source-turn = エージェントの最新回答
chat-usage-source-headers = プロバイダーの応答
chat-usage-silent-codex = Codex はまだ割り当てを報告していません。[更新] で今すぐ読み取るか、Codex でメッセージを送信してください。
chat-usage-silent-claude = Claude Code は各回答で割り当てを報告しますが、サーバー起動後まだ回答していません。claude.ai の「設定 › 使用状況」でも確認できます。
chat-usage-silent-antigravity = Antigravity はここで上限を報告しません。同じ Google アカウントで Antigravity 側の割り当てを確認してください。
chat-usage-silent-plan = プランは各回答で上限を報告しますが、サーバー起動後にまだ回答がありません。
chat-usage-silent-api-key = このプロバイダーはまだ上限を送信していません。プロバイダーが報告する場合、各回答とともに届きます。
