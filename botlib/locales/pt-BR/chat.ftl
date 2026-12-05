# General Bots — pt-BR — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Enviando…
status-slow = O provedor está lento… ainda aguardando
chat-slow-hint = O modelo está demorando para responder — você pode parar e tentar novamente.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Modelo e destino
chat-engine-on-this-computer = neste computador
chat-engine-on-your-network = na sua rede
chat-engine-network-with-host = na sua rede ({ $host })
chat-engine-external = externo
chat-engine-external-with-host = externo: { $host }
chat-external-confirm-title = Confirmação
chat-external-confirm-body = Você escolheu { $model }. O que você escrever e anexar será enviado a { $host }, fora deste computador. Continuar?
chat-external-confirm-denied = Você recusou este host antes. Continue apenas se for isso mesmo.
chat-external-confirm-cancel = Cancelar
chat-external-confirm-stay-local = Ficar no modelo local
chat-external-confirm-continue = Continuar
chat-author-you = Você
chat-author-assistant = Assistente

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Ver uso e limites
chat-usage-fast = Rápido
chat-usage-fast-title = Respostas mais rápidas e curtas. Aumenta o consumo.
chat-usage-title = Uso e limites
chat-usage-close = Fechar
chat-usage-limits = Limites
chat-usage-current = Em uso
chat-usage-no-model = Sem modelo ativo
chat-usage-refresh = Atualizar
chat-usage-refreshing = Atualizando…
chat-usage-refresh-failed = Não foi possível atualizar agora.
chat-usage-checked-at = Atualizado às { $time }
chat-usage-loading = Lendo os limites…
chat-usage-unavailable = O uso e os limites estão indisponíveis agora.
chat-usage-empty = Este servidor não informa limites dos motores.
chat-usage-no-bars = Este motor não informa limites nem renovação. Confira com o provedor.
chat-usage-local-open = Não há cota nem custo. O limite é a memória deste computador.
chat-usage-local-hw = { $device } · { $vram } GB de memória de vídeo
chat-usage-unlimited = Sem cota
chat-usage-provenance = Como isto foi lido: { $parts }
chat-usage-seen = visto { $when }
chat-usage-refresh-note = Não foi possível ler agora; mostrando o último valor conhecido.
chat-usage-adjust = Ajustar limites em Configurações
chat-usage-reset-unknown = Renovação não informada
chat-usage-value-left-of = restam { $remaining } de { $limit }
chat-usage-value-left = restam { $remaining }
chat-usage-value-limit = limite { $limit }
chat-usage-reset-midnight = renova à meia-noite
chat-usage-reset-at = renova às { $time }
chat-usage-reset-on = renova { $when }
chat-usage-window-5h = Janela de 5 horas
chat-usage-window-weekly = Limite semanal
chat-usage-window-requests = Pedidos
chat-usage-window-tokens = Tokens
chat-usage-window-input = Tokens de entrada
chat-usage-window-output = Tokens de saída
chat-usage-window-daily = Limite diário
chat-usage-window-weekly-opus = Limite semanal · Opus
chat-usage-window-weekly-sonnet = Limite semanal · Sonnet
chat-usage-window-plan = Cota do plano
chat-usage-status-within = Dentro do limite
chat-usage-status-warning = Perto do limite
chat-usage-status-rejected = Cota esgotada
chat-usage-how-live = lido do serviço ao atualizar
chat-usage-how-answer = informado a cada resposta
chat-usage-how-none = só avisa quando a cota acaba
chat-usage-source-session = sessão do agente
chat-usage-source-service = lido do serviço
chat-usage-source-turn = última resposta do agente
chat-usage-source-headers = resposta do provedor
chat-usage-silent-codex = O Codex ainda não informou a cota. Toque em Atualizar para ler agora, ou envie uma mensagem com o Codex.
chat-usage-silent-claude = O Claude Code informa a cota a cada resposta, e ainda não respondeu desde que o servidor iniciou. Também dá para ver em claude.ai, em Configurações › Uso.
chat-usage-silent-antigravity = O Antigravity não informa limites por aqui. Veja a cota no próprio Antigravity, entrando com a mesma conta Google.
chat-usage-silent-plan = O plano informa os limites a cada resposta, e ainda não houve resposta desde que o servidor iniciou.
chat-usage-silent-api-key = Este provedor ainda não enviou limites. Eles chegam com cada resposta, se o provedor os informar.
