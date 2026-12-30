# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Olá, { $name },
email-signoff = Atenciosamente,
email-team = Equipe General Bots
email-welcome-subject = Bem-vindo ao General Bots Cloud — plano { $plan }
email-welcome-body = Bem-vindo ao General Bots Cloud! Seu plano { $plan } está ativo. Você já pode criar bots e gerenciar seu workspace em { $url }
email-invoice-subject = Fatura #{ $invoice } — General Bots Cloud
email-invoice-body = Uma nova fatura foi criada. Fatura: { $invoice }. Valor: { $amount } { $currency }. Veja os detalhes em { $url }
email-payment-success-subject = Pagamento confirmado — General Bots Cloud
email-payment-success-body = Seu pagamento de { $amount } { $currency } foi confirmado. Plano: { $plan }. Obrigado por assinar!
email-subscription-activated-subject = Assinatura ativada — General Bots Cloud
email-subscription-activated-body = Sua assinatura { $plan } está ativa. Você pode gerenciá-la em { $url }
email-recurring-charge-subject = Cobrança recorrente — fatura #{ $invoice }
email-recurring-charge-body = Sua assinatura recorrente foi cobrada. Fatura: { $invoice }. Valor: { $amount } { $currency }. Veja os detalhes em { $url }
email-payment-failed-subject = Falha no pagamento — ação necessária
email-payment-failed-body = Seu pagamento de { $amount } { $currency } falhou. Fatura: { $invoice }. Atualize sua forma de pagamento em { $url }
email-subscription-cancelled-subject = Assinatura cancelada — General Bots Cloud
email-subscription-cancelled-body = Sua assinatura { $plan } foi cancelada. Se quiser reativá-la, acesse { $url }
email-grace-warning-subject = Pagamento em atraso — aviso de suspensão do serviço
email-grace-warning-body = Seu pagamento está em atraso. O serviço será suspenso em { $days } dias. Atualize sua forma de pagamento imediatamente em { $url }
email-invitation-subject = Convite para participar de { $org }
email-invitation-body = Você foi convidado a participar de { $org }. Aceite o convite em { $url }. Este convite expira em { $expires }.
email-quota-limit-reached = Você atingiu o limite da sua cota de { $metric }.
email-quota-threshold = Você usou { $current }% da sua cota de { $metric } (limite de alerta: { $threshold }%).
email-metric-messages = mensagens
email-metric-storage = armazenamento
email-metric-api-calls = chamadas de API
email-metric-bots = bots
email-metric-users = usuários
email-metric-kb-documents = documentos da base de conhecimento
email-metric-apps = aplicativos
email-metric-emails-per-day = e-mails por dia
email-metric-builds-per-day = builds por dia
email-metric-uploads-per-hour = envios por hora

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } compartilhou "{ $file }" com você
email-share-download = Baixar { $file }
email-share-link-expires = Este link expira em { $date }. Você pode revogá-lo a qualquer momento.
email-share-link-no-expiry = Este link não expira. Você pode revogá-lo a qualquer momento.
email-mention-subject = { $author } mencionou você em um comentário
email-mention-body = { $author } mencionou você em { $resource_type } ({ $resource_id }). "{ $preview }" Abra o aplicativo para ver e responder.

# semantic i18n key (#2542)
mail-new-message = Nova mensagem

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Cco

# semantic i18n key (#2542)
mail-subject-label = Assunto:

# semantic i18n key (#2542)
mail-track-opens = Rastrear aberturas

# semantic i18n key (#2542)
mail-request-read-receipt = Solicitar confirmação de leitura

# semantic i18n key (#2542)
mail-priority-normal = Prioridade normal

# semantic i18n key (#2542)
mail-priority-high = Alta prioridade

# semantic i18n key (#2542)
mail-priority-low = Baixa prioridade

# semantic i18n key (#2542)
mail-dialog-templates-title = Modelos de e-mail

# semantic i18n key (#2542)
mail-dialog-new-template = + Novo modelo

# semantic i18n key (#2542)
mail-dialog-signatures-title = Assinaturas de e-mail

# semantic i18n key (#2542)
mail-dialog-new-signature = + Nova assinatura

# semantic i18n key (#2542)
mail-dialog-rules-title = Regras de e-mail

# semantic i18n key (#2542)
mail-dialog-new-rule = + Nova regra

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Respostas automáticas

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Enviar respostas automáticas

# semantic i18n key (#2542)
mail-dialog-start-date = Data de início

# semantic i18n key (#2542)
mail-dialog-end-date = Data de término

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = Informe uma data de início e uma data de término válidas.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Escolha uma data de término posterior à data de início.

# semantic i18n key (#2542)
mail-autoreply-error-body = Escreva a resposta que as pessoas vão receber.

# semantic i18n key (#2542)
mail-autoreply-saving = Salvando…

# semantic i18n key (#2542)
mail-autoreply-saved = Configurações de resposta automática salvas.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Não foi possível salvar a resposta automática. Tente novamente.

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Enviar apenas para pessoas da minha organização

# semantic i18n key (#2542)
mail-dialog-add-account-title = Adicionar conta de e-mail

# semantic i18n key (#2542)
mail-dialog-account-name = Nome da conta

# semantic i18n key (#2542)
mail-dialog-imap-server = Servidor IMAP

# semantic i18n key (#2542)
mail-dialog-imap-port = Porta IMAP

# semantic i18n key (#2542)
mail-dialog-smtp-server = Servidor SMTP

# semantic i18n key (#2542)
mail-dialog-smtp-port = Porta SMTP

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Usar SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Adicionar conta

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Agendar envio

# semantic i18n key (#2542)
mail-dialog-schedule-action = Agendar

# semantic i18n key (#2542)
mail-manage-labels-title = Gerenciar marcadores

# semantic i18n key (#2542)
mail-label-name = Nome do marcador

# semantic i18n key (#2542)
mail-label-color = Cor

# semantic i18n key (#2542)
mail-new-signature-title = Nova assinatura de e-mail

# semantic i18n key (#2542)
mail-signature-name = Nome da assinatura

# semantic i18n key (#2542)
mail-html-content = Conteúdo HTML

# semantic i18n key (#2542)
mail-new-rule-title = Nova regra de e-mail

# semantic i18n key (#2542)
mail-rule-name = Nome da regra

# semantic i18n key (#2542)
mail-condition-sender-contains = Condição (remetente contém)

# semantic i18n key (#2542)
mail-action-star = Marcar com estrela

# semantic i18n key (#2542)
mail-new-template-title = Novo modelo de e-mail

# semantic i18n key (#2542)
mail-template-name = Nome do modelo

# semantic i18n key (#2542)
mail-body-html = Corpo HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = ex.: Trabalho
mail-placeholder-signature-name = ex.: Assinatura profissional
mail-placeholder-signature-content = Atenciosamente,<br><b>Seu nome</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = ex.: Arquivar boletins
mail-placeholder-rule-condition = ex.: newsletter
mail-placeholder-template-name = ex.: E-mail de boas-vindas
mail-placeholder-template-subject = Assunto padrão de boas-vindas
mail-placeholder-template-body = Olá {{name}}, bem-vindo à nossa plataforma!
mail-placeholder-autoreply-subject = Assunto da resposta
mail-placeholder-autoreply-message = Sua mensagem de resposta automática...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Pesquisar e-mails...
mail-placeholder-recipients = Destinatários
mail-placeholder-carbon-copy = Cópia carbono
mail-placeholder-blind-carbon-copy = Cópia oculta
mail-placeholder-subject = Assunto
mail-placeholder-compose-message = Escreva sua mensagem...
mail-placeholder-account-name = Trabalho, Pessoal etc.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.exemplo.com
mail-placeholder-smtp-server = smtp.exemplo.com
mail-placeholder-username-or-email = usuário ou e-mail
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Esta pasta está vazia
mail-state-empty-desc = Novas mensagens chegam aqui. Escreva uma você mesmo se precisar iniciar a conversa.
mail-state-empty-action = Escrever uma mensagem
mail-state-loading = Carregando e-mails…
mail-templates-empty-title = Ainda não há modelos
mail-templates-empty-desc = Um modelo guarda assunto e corpo que você envia com frequência, para nunca digitar de novo.
mail-templates-empty-action = Criar um modelo
mail-signatures-empty-title = Ainda não há assinaturas
mail-signatures-empty-desc = Uma assinatura é anexada às mensagens que você envia. Informe nome, cargo e contato uma vez.
mail-signatures-empty-action = Criar uma assinatura
mail-rules-empty-title = Ainda não há regras
mail-rules-empty-desc = Uma regra arquiva, marca ou exclui e-mails recebidos automaticamente, por exemplo tudo de um remetente.
mail-rules-empty-action = Criar uma regra
mail-rules-error-title = Não foi possível carregar suas regras
mail-rules-error-desc = Não foi possível carregar a lista de regras. Verifique sua conexão e tente novamente.
mail-rule-updating = Atualizando…
mail-rule-enabled = Regra ativada
mail-rule-disabled = Regra desativada
mail-rule-update-failed = Não foi possível atualizar a regra. Tente novamente.

mail-rule-name-required = Dê um nome à regra.
mail-rule-sender-required = Informe parte do endereço do remetente, por exemplo @empresa.com.
mail-rule-scope-hint = Apenas e-mails recebidos novos são verificados. As mensagens que já estão na sua caixa não são alteradas.
mail-rule-effect = E-mails novos que corresponderem serão definidos como: { $action }.
mail-rule-created = Regra “{ $name }” criada
mail-rule-create-failed = Não foi possível criar a regra. Tente novamente.

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Remover anexo

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Contém anexos

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = O envio de e-mail não está configurado: faltam { $keys }. Adicione as configurações da caixa em Configurações › Mail.
mail-send-no-mailbox = Nenhuma conta de e-mail está conectada: adicione sua conta em Configurações › Mail para que as mensagens saiam do seu endereço, e não do relay compartilhado do bot.
mail-send-mailbox-credential = A caixa { $account } não tem credencial utilizável: reconecte-a em Configurações › Mail.
mail-send-delivery-failed = Não foi possível entregar o e-mail: o servidor de e-mail não o aceitou. Um administrador pode verificar o log do servidor.
mail-send-disabled = O envio de e-mail não está disponível nesta compilação (o recurso de e-mail não está habilitado).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Não foi possível sincronizar a caixa
mail-sync-banner-last-sync = Última sincronização bem-sucedida:
mail-sync-banner-never = nunca
mail-sync-banner-retry = Tentar novamente
mail-sync-banner-stale = Mostrando as últimas mensagens baixadas.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = O servidor de e-mail recusou o nome de usuário ou a senha.
mail-sync-reason-connect = Não foi possível alcançar o servidor de e-mail.
mail-sync-reason-unknown = Não foi possível sincronizar a caixa. Verifique as configurações da conta.
mail-sync-badge-error = Erro de sincronização

mail-send-sent = E-mail enviado: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } mensagens
mail-thread-unread-count = { $count } não lidas
mail-thread-senders-more = +{ $count } mais
mail-thread-show-quoted = Mostrar texto citado
mail-thread-empty = Nenhuma mensagem nesta conversa
mail-thread-mark-read = Marcar como lida
mail-thread-mark-unread = Marcar como não lida
mail-thread-star = Favoritar
mail-thread-unstar = Remover dos favoritos
mail-thread-starred = Favorita
mail-thread-archive = Arquivar
mail-thread-actions = Ações da conversa
mail-thread-signin-required = Entre para alterar esta conversa
mail-thread-action-failed = Não foi possível atualizar a conversa
mail-conversation-empty = Nenhuma conversa ainda
mail-list-error-title = Não foi possível carregar os e-mails
mail-list-error-desc = Ocorreu um erro. Tente novamente mais tarde.
mail-thread-refresh = Atualizar conversa

# #3298 — uma mensagem em fila diz há quanto tempo espera e quando será retentada.
mail-queue-title = Caixa de saída — aguardando envio
mail-queue-to = para { $recipients }
mail-queue-waiting = em fila há { $age } · nova tentativa em { $wait }
mail-queue-waiting-due = em fila há { $age } · nova tentativa agora
mail-queue-attempts-none = ainda não tentado
mail-queue-attempts-one = 1 tentativa falhou
mail-queue-attempts-many = { $count } tentativas falharam
mail-queue-dead = não enviado — veja o log
mail-queue-dead-count = { $count } mensagens não foram enviadas — veja o log
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } d

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } compartilhou um item com você
email-share-invite-body = { $sender } concedeu a você acesso de { $role } a um item compartilhado no General Bots.
email-share-invite-open = Abrir no General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = Sobre { $label }
mail-record-context = Referente a { $label }
mail-record-draft-ready = Rascunho pronto no Mail — revise e envie quando quiser. Nada foi enviado.
mail-record-draft-waiting = Outro rascunho está aberto. Conclua ou descarte e escolha Enviar e-mail novamente.
mail-record-draft-denied = Você não tem permissão para enviar e-mail.
mail-record-no-recipient = Este registro não tem endereço de e-mail.

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Contato
mail-recipient-source-recent = Recente
mail-recipient-source-directory = Diretório
mail-recipient-scope = Sugestões para { $account }
mail-recipient-invalid = { $address } não é um endereço de e-mail válido.
mail-recipient-domain-unknown = { $address } não é um endereço de e-mail completo e nenhum domínio da organização está configurado.
mail-recipient-duplicate = { $address } já é um destinatário.
mail-recipient-count = { $count } destinatários selecionados
mail-recipient-added = { $count } endereços adicionados
mail-recipient-pasted = { $count } endereços colados
mail-recipient-removed = { $address } removido
mail-recipient-moved = { $address } movido para { $field }.
mail-recipient-move = Mover destinatário
mail-recipient-move-to = Mover para
mail-recipient-move-heading = Mover { $address } para…
mail-recipient-remove = Remover { $address }
mail-recipient-required = Adicione pelo menos um destinatário.
mail-recipient-fix-invalid = Corrija o endereço destacado antes de enviar: { $address }
mail-compose-minimize = Minimizar
mail-attachment-inline = Em linha
mail-attachment-unreadable = Não foi possível ler { $name }. A mensagem não foi enviada: remova este anexo ou selecione o arquivo novamente.
mail-attachment-unreadable-generic = Não foi possível ler um anexo. A mensagem não foi enviada: remova-o ou selecione o arquivo novamente.
mail-schedule-date-required = Selecione uma data e hora
mail-schedule-datetime-invalid = Selecione uma data e hora válidas
mail-schedule-future-required = Escolha uma data e hora futuras
mail-schedule-unavailable = O agendamento não está disponível. A mensagem continua em Rascunhos.
mail-schedule-created = Agendado para { $when }
mail-draft-kept = Rascunho guardado neste dispositivo
mail-draft-restored = Rascunho restaurado

mail-compose-discard-title = Descartar este rascunho?
mail-compose-discard-message = A janela será fechada e removerá destinatários, assunto, texto e anexos não enviados, incluindo a cópia guardada neste dispositivo.
mail-compose-discard-confirm = Descartar rascunho
mail-compose-discard-cancel = Continuar editando
mail-draft-unsent = Há um rascunho não enviado disponível.
mail-draft-restore-action = Restaurar rascunho
mail-draft-replace-title = Substituir a resposta que você está escrevendo?
mail-draft-replace-message = Restaurar “{ $subject }”? Isso substitui destinatário, assunto e texto desta janela. Sua resposta permanece se você continuar escrevendo.
mail-draft-replace-confirm = Substituir pelo rascunho
mail-draft-replace-cancel = Continuar escrevendo a resposta
mail-draft-attachment-missing = Reanexe { $name }: era grande demais para guardar.
mail-draft-local-failed = O rascunho fica apenas nesta janela: o armazenamento do navegador está cheio.
mail-signature-editor-title = Editor de assinatura
mail-signature-content = Conteúdo
mail-signature-layout = Layout
mail-signature-layout-stacked = Empilhado
mail-signature-layout-inline = Lado a lado
mail-signature-display-name = Nome exibido
mail-signature-role = Cargo
mail-signature-email = E-mail
mail-signature-phone = Telefone
mail-signature-links = Links
mail-signature-add-link = Adicionar link
mail-signature-link-label = Texto do link
mail-signature-link-url = Endereço do link
mail-signature-link-placeholder = https://
mail-signature-remove-link = Remover link
mail-signature-logo = Logotipo (SVG)
mail-signature-logo-alt = Descrição do logotipo
mail-signature-remove-logo = Remover logotipo
mail-signature-scope = Uso e aparência
mail-signature-accent = Cor de destaque
mail-signature-background = Cor de fundo
mail-signature-accounts = Usar com contas
mail-signature-use-new = Novas mensagens
mail-signature-use-replies = Respostas
mail-signature-preview-desktop = Desktop
mail-signature-preview-narrow = Estreito
mail-signature-preview-plain = Texto simples
mail-signature-preview-dark = Modo escuro
mail-signature-preview-placeholder = A prévia usa valores de exemplo; os espaços reservados nunca são salvos.
mail-signature-saved = Assinatura salva
mail-signature-name-required = Dê um nome à assinatura.
mail-signature-load-failed = Não foi possível carregar a assinatura.
mail-signature-none = Nenhuma assinatura padrão está definida. Escolha uma assinatura padrão em Assinaturas e insira-a novamente.
mail-signature-insert = Inserir assinatura
mail-signature-default = Padrão
mail-signature-preview = Prévia da assinatura
mail-signature-rendering = Gerando a imagem…
mail-signature-logo-ready = Logotipo verificado e pronto.
mail-signature-save-failed = A assinatura não foi salva.
signature-source-empty = O logotipo está vazio.
signature-source-too-large = O logotipo é muito grande.
signature-source-active-content = O logotipo contém conteúdo ativo e foi rejeitado.
signature-source-external-resource = O logotipo tenta carregar um recurso externo e foi rejeitado.
signature-source-dimensions = As dimensões do logotipo são muito grandes.
signature-source-not-svg = Escolha um logotipo SVG.
signature-design-invalid = O design da assinatura não é válido.
signature-design-invalid-link = Um link deve começar com https://, mailto: ou tel:.
signature-design-too-long = Uma linha da assinatura é muito longa.
signature-design-required = Adicione conteúdo à assinatura.
signature-image-invalid = A imagem da assinatura não é válida.
signature-image-missing = A imagem da assinatura está ausente.
signature-image-too-large = A imagem da assinatura é muito grande.
signature-image-not-jpeg = A imagem da assinatura deve ser JPEG.
signature-image-dimensions = As dimensões da imagem da assinatura estão fora do intervalo.
signature-image-encode-failed = Não foi possível codificar a imagem da assinatura.
signature-image-content-id = A referência da imagem da assinatura é inválida.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Tom
mail-tone-neutral = Neutro
mail-tone-warm = Caloroso
mail-tone-concise = Conciso
mail-tone-formal = Formal
mail-tone-firm = Firme
mail-tone-review = Rever a reescrita
mail-tone-hint = Nada muda até você aplicar.
mail-tone-review-title = Rever a reescrita
mail-tone-review-note = Citações, links, endereços, valores e sua assinatura permanecem iguais.
mail-tone-before = Antes
mail-tone-after = Depois
mail-tone-protected = Protegido e mantido inalterado.
mail-tone-discard = Descartar
mail-tone-undo = Desfazer última aplicação
mail-tone-apply = Aplicar
mail-tone-sensitive-confirm = Este rascunho pode conter material sensível. Concordo em enviá-lo ao provedor de IA para esta reescrita.
mail-tone-continue = Continuar
mail-tone-working = Preparando a comparação…
mail-tone-sensitive = Este rascunho pode conter material sensível. Confirme antes de enviá-lo ao provedor de IA.
mail-tone-sensitive-required = Marque a confirmação para continuar.
mail-tone-disabled = As edições de tom estão desativadas nesta organização.
mail-tone-offline = Não foi possível preparar a reescrita. O rascunho está inalterado; tente novamente.
mail-tone-empty = Não havia nada para reescrever.
mail-tone-protected-list = Mantido inalterado: 
mail-tone-protected-none = Nada precisou de proteção neste rascunho.
mail-tone-source-ai = Escrito pelo assistente de IA — revise antes de aplicar.
mail-tone-source-offline = Criado a partir do seu texto sem provedor de IA.
mail-tone-unchanged = A reescrita é idêntica ao rascunho.
mail-tone-changed = O rascunho mudou durante a preparação. O texto mais novo foi mantido — refaça a comparação.
mail-tone-compare-again = Comparar novamente
mail-tone-applied = Reescrita aplicada. Você ainda pode desfazer.
mail-tone-undone = O texto anterior foi restaurado.
mail-tone-discarded = Reescrita descartada. O rascunho está inalterado.
mail-track-opens-optional = Acompanhar possíveis aberturas (opcional)
mail-tracking-disclosure = Entendo que o carregamento de uma imagem é apenas uma estimativa e pode ser bloqueado.
mail-notify-opens = Avisar-me sobre uma possível abertura
mail-possible-open-title = Possível abertura
mail-possible-open-body = Uma mensagem enviada pode ter sido aberta. Abra Sent para verificar.
mail-tracking-empty-title = Nenhuma mensagem acompanhada
mail-tracking-empty-desc = O acompanhamento é opcional e desligado. Ative-o para uma mensagem no compositor.
mail-tracking-disclaimer = O carregamento de uma imagem não prova que alguém leu a mensagem. São estimativas.
mail-tracking-none = Nenhuma atividade
mail-tracking-one = Possível abertura
mail-tracking-many = { $count } possíveis aberturas
mail-tracking-unknown = Atividade — desconhecida
mail-tracking-uncertain = incerto
mail-tracking-estimated = estimado
mail-tracking-revoked = revogado
mail-tracking-last = Última atividade: { $date }
mail-tracking-estimated-opens = possíveis aberturas (estimativa)
mail-tracking-unknown-short = Desconhecido
mail-tracking-no-eligible = Nenhuma requisição pôde ser atribuída a uma pessoa.
mail-tracking-revoke = Revogar acompanhamento
mail-tracking-revoked-note = O acompanhamento foi revogado. Requisições posteriores são ignoradas.
mail-tracking-detail-meta = Atividade de envio desta mensagem
mail-tracking-sent = Enviado
mail-tracking-to = Para
mail-tracking-expires = O token expira
mail-tracking-breakdown = Carregamentos brutos: { $raw } · não atribuídos: { $unknown }
mail-tracking-delete = Excluir dados de acompanhamento
mail-tracking-back = Voltar para Sent
mail-sent-summary-possible = { $count } possíveis aberturas (estimativa)
mail-sent-summary-unknown = { $count } com atividade não atribuída
mail-sent-summary-details = Ver atividade de Sent
mail-tracking-deleted = Dados de acompanhamento excluídos
mail-tracking-deleted-desc = Esta mensagem não informa mais aberturas.
mail-tracking-revoke-failed = Não foi possível revogar o acompanhamento.
mail-tracking-delete-failed = Não foi possível excluir os dados de acompanhamento.
mail-assist-title = Perguntar sobre esta conversa
mail-assist-scope-note = Somente as mensagens marcadas são lidas; Cco e acompanhamento ficam de fora.
mail-assist-intent = Intenção
mail-assist-intent-placeholder = O que você quer saber ou redigir?
mail-assist-reference = Referência
mail-assist-scope = Mensagens no escopo
mail-assist-mode-ask = Perguntar sobre a conversa
mail-assist-mode-summarize = Resumir
mail-assist-mode-commitments = Encontrar compromissos
mail-assist-mode-draft = Rascunhar resposta
mail-assist-ai = Escrito pelo assistente de IA — revise antes de usar.
mail-assist-offline = Criado a partir do texto selecionado sem provedor de IA.
mail-assist-use-draft = Usar como rascunho de resposta
mail-assist-disclaimer = Texto de IA pode errar. Verifique fatos, nomes, datas e anexos antes de enviar.
mail-assist-failed = O assistente não respondeu. Tente novamente.
mail-smart-reply-title = Sugestões inteligentes
mail-smart-reply-preparing = Preparando sugestões…
mail-smart-reply-unavailable = Sugestões indisponíveis. Escreva uma resposta ou tente novamente.
mail-smart-reply-templates = Modelos de resposta
mail-smart-reply-question-1 = Sim — posso ajudar com isso.
mail-smart-reply-question-2 = Preciso de mais um detalhe para responder com precisão. Você pode esclarecer?
mail-smart-reply-question-3 = Vou verificar os fatos e responder com a informação exata.
mail-smart-reply-scheduling-1 = O horário proposto funciona para mim.
mail-smart-reply-scheduling-2 = Não consigo nesse horário. Podemos escolher outro?
mail-smart-reply-scheduling-3 = Por favor, confirme o horário que funciona para você.
mail-smart-reply-thanks-1 = De nada.
mail-smart-reply-thanks-2 = Fico feliz por ter ajudado.
mail-smart-reply-thanks-3 = Obrigado pela atualização.
mail-smart-reply-data-1 = Posso enviar o item solicitado.
mail-smart-reply-data-2 = Vou verificar o que tenho e compartilhar.
mail-smart-reply-data-3 = Qual item você precisa? Quero enviar o correto.
mail-smart-reply-stale = A mensagem mudou. Escolha uma resposta novamente.
mail-smart-reply-ready = Resposta para { $name } pronta para revisar
mail-followup-title = Criar a partir desta conversa
mail-followup-status = Preparado — ainda não criado
mail-followup-destination = Destino
mail-followup-permissions = Permissões
mail-followup-time = Horários
mail-followup-attachments = Conteúdo anexado
mail-followup-open = Abrir destino
mail-followup-no-attachments = Nenhum anexo selecionado.
mail-followup-retry = A ação já existia; a mesma ação é mostrada, sem duplicar.
mail-followup-default-title = Follow-up de uma conversa
mail-followup-failed = Não foi possível preparar o follow-up. Tente novamente.
mail-followup-task = Tarefa
mail-followup-calendar = Convite de calendário
mail-followup-meet = Follow-up no Meet
mail-followup-drive = Cópia no Drive
mail-related-title = Registros relacionados
mail-related-note = Somente o que esta conversa já mostra — Cco e acompanhamento continuam privados.
mail-related-none = Nenhum registro vinculado. Pesquise abaixo para conectar esta conversa.
mail-related-unlink = Desvincular
mail-related-contact = Contato
mail-related-account = Conta
mail-related-opportunity = Oportunidade
mail-related-ticket = Ticket
mail-related-search-placeholder = Pesquisar neste workspace
mail-related-hint = Escolha um tipo e pesquise no workspace.
mail-related-no-match = Nenhum registro correspondente neste workspace.
mail-related-link = Vincular
mail-related-audit = Histórico de vínculos
mail-related-link-failed = Não foi possível vincular o registro.
mail-related-unlink-failed = Não foi possível desvincular o registro.
mail-related-search-failed = Pesquisa indisponível.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Todas as caixas
mail-account-label = Caixa de correio
mail-account-setup-hint = Use o endereço da caixa e os nomes dos servidores de entrada e saída do seu provedor. Nada é guardado antes de a ligação ser testada.
mail-accounts = Contas
mail-add-account = Adicionar conta

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Adicione uma conta de e-mail para enviar esta mensagem. Nada foi enviado.
mail-setup-missing-sender-detail = A sua mensagem continua aberta. Depois de configurar a conta, reveja o e-mail e toque em Enviar.
mail-setup-auth-expired = A sua sessão de e-mail expirou ou foi recusada. Nada foi enviado.
mail-setup-auth-expired-detail = Entre novamente na conta e tente enviar de novo. A sua mensagem continua aberta.
mail-setup-permission = Esta conta não tem permissão para enviar correio. Nada foi enviado.
mail-setup-permission-detail = Use outro remetente ou peça permissão a um administrador e tente novamente.
mail-setup-load-failed = Não foi possível carregar as suas contas de e-mail. Nada foi enviado.
mail-setup-load-failed-detail = Verifique a ligação e tente novamente.
mail-setup-unreachable = Não foi possível contactar o servidor de e-mail. Nada foi enviado.
mail-setup-unreachable-detail = Verifique a ligação e as definições do servidor da conta e tente novamente.
mail-setup-choose-account = Escolha uma conta para enviar esta mensagem. Nada foi enviado.
mail-setup-choose-account-detail = Selecione uma das suas contas de e-mail e toque em Enviar novamente.
mail-setup-choose-account-action = Escolher conta
mail-setup-loading = A carregar as suas contas de e-mail…
mail-setup-unknown = O correio não conseguiu enviar esta mensagem. Nada foi enviado.
mail-setup-unknown-detail = Tente novamente. Se continuar a acontecer, verifique a configuração da conta.
mail-apply = Aplicar
mail-archive-denied = A sua sessão expirou. Entre novamente para arquivar correio.
mail-archive-done = Arquivado. { $count } conversas movidas.
mail-archive-error = Não foi possível concluir o arquivo. As mensagens não foram alteradas.
mail-archive-none-selected = Selecione primeiro uma conversa.
mail-archive-nothing = Nada foi arquivado: a seleção já não está nesta caixa.
mail-archive-offline = Está sem ligação. Nada foi arquivado.
mail-archive-partial = Arquivadas { $done } de { $total }; { $failed } já não estavam disponíveis.
mail-archive-selection = Arquivar seleção
mail-archive-single = Arquivar mensagem
mail-archive-thread = Arquivar conversa
mail-archive-undo = Anular
mail-archive-undo-progress = A restaurar…
mail-archive-undone = { $count } mensagens restauradas nas pastas originais.
mail-categories = Categorias
mail-categories-empty = Ainda não há categorias. Crie uma para agrupar correio sem o mover.
mail-categorize = Categorizar…
mail-categorize-apply = Aplicar
mail-categorize-done = Categorias atualizadas.
mail-categorize-none = Nada foi alterado.
mail-categorize-remove = Remover
mail-categorize-title = Aplicar ou remover categorias
mail-category-active = Filtro de categoria: { $names }
mail-category-clear = Limpar filtro
mail-category-create = Nova categoria
mail-category-empty-title = Nenhuma mensagem tem esta categoria
mail-category-empty-desc = Aplique a categoria a uma mensagem ou escolha outra na navegação.
mail-chat-access-denied = Já não tem acesso a esta conversa.
mail-chat-ask = Perguntar ao Chat
mail-chat-checking = A verificar acesso…
mail-chat-context-prefix = Contexto: correio { $label }
mail-chat-default-question = Prepare uma resposta cordial a esta mensagem.
mail-chat-folder = Pasta
mail-chat-from-line = De { $sender } · { $count } mensagens nesta conversa
mail-chat-includes = O que será adicionado
mail-chat-insert = Adicionar ao rascunho de resposta
mail-chat-inserted = Adicionado ao rascunho de resposta. Reveja e envie quando quiser.
mail-chat-messages = Mensagens na conversa: { $count }
mail-chat-opening = Abrindo a conversa…
mail-chat-question = A sua pergunta
mail-chat-question-prefix = Pergunta: { $question }
mail-chat-question-required = Escreva uma pergunta primeiro.
mail-chat-reference = Mensagem: { $subject }
mail-chat-remove-context = Remover contexto
mail-chat-review = Reveja o contexto e adicione-o ao rascunho do chat.
mail-chat-review-empty = Prepare uma resposta no Chat primeiro e depois revise-a aqui.
mail-chat-review-ready = Uma resposta está pronta. Revise-a antes de adicioná-la ao rascunho.
mail-chat-review-stale = O rascunho mudou enquanto a resposta era preparada. Revise a sugestão novamente.
mail-chat-sender = De: { $sender }
mail-chat-type-mail = correio
mail-chat-unavailable = O chat não está disponível agora. Abra o Chat e tente de novo.
mail-clear-selection = Limpar seleção
mail-collapse-all = Recolher tudo
mail-conversation-timeline = Linha temporal da conversa
mail-count-messages = { $count } conversas
mail-count-one = 1 conversa
mail-density-comfortable = Confortável
mail-density-compact = Compacta
mail-density-toggle = Vista compacta
mail-draft-reply-chat = Preparar resposta a esta mensagem
mail-reply-target-required = Escolha uma mensagem para responder.
mail-empty-setup-action = Adicionar uma caixa
mail-empty-setup-desc = O correio precisa de uma caixa para ler. Adicione o seu endereço e os servidores do provedor; a ligação é testada antes de ser guardada.
mail-empty-setup-title = Ligue a sua primeira caixa
mail-expand-all = Expandir tudo
mail-filter-attachment = Com anexo
mail-filter-date = Desde
mail-filter-from = De
mail-filter-unread = Não lidas
mail-folder-actions = Ações da pasta
mail-folder-created = Pasta criada nesta caixa.
mail-folder-local-only = As pastas são locais a esta caixa; o provedor não é alterado.
mail-folder-name = Nome da pasta
mail-folder-name-required = Indique um nome de pasta.
mail-folder-new = Nova pasta
mail-folder-pin = Fixar pasta
mail-folder-remove = Remover pasta
mail-folder-remove-confirm = Remover “{ $name }”? As mensagens vão para o Lixo.
mail-folder-removed = Pasta removida; as mensagens foram para o Lixo.
mail-folder-rename = Renomear pasta
mail-folder-renamed = Pasta renomeada nesta caixa.
mail-folder-unpin = Desafixar pasta
mail-folder-unread-count = { $count } não lidas
mail-folders-aria = Caixas de correio
mail-folders-title = As suas pastas
mail-list-empty-search-desc = Limpe um filtro ou tente outro remetente, data ou anexo.
mail-list-empty-search-title = Nenhuma mensagem corresponde
mail-move-done = { $count } conversas movidas para { $folder }.
mail-move-no-match = Nenhuma pasta corresponde.
mail-move-none = Nada foi movido.
mail-move-one-account = Selecione mensagens de uma caixa de cada vez.
mail-move-search = Procurar pastas
mail-move-title = Mover para a pasta
mail-move-to = Mover para…
mail-offline-desc = A mostrar as mensagens já descarregadas. Enviar e arquivar exigem ligação.
mail-online-resumed = De novo online.
mail-rail-collapse = Recolher caixas
mail-rail-expand = Expandir caixas
mail-rail-toggle = Mostrar ou ocultar as caixas
mail-reading-pane-hide = Ocultar painel de leitura
mail-reading-pane-show = Mostrar painel de leitura
mail-refresh = Atualizar
mail-shortcut-archive = Arquivar conversa
mail-forwarded-message = Mensagem encaminhada
mail-forward-from = De: { $value }
mail-forward-date = Data: { $value }
mail-forward-subject = Assunto: { $value }
mail-forward-empty = A mensagem original não tem corpo de texto.
mail-forward-attachments = Anexos: { $value }
mail-forward-load-failed = A mensagem original não pôde ser carregada e não foi encaminhada.
mail-forward-attachments-unnamed = Anexos: incluídos (nomes de ficheiro indisponíveis)
mail-shortcut-compose = Nova mensagem
mail-shortcut-disabled-hint = Os atalhos pausam enquanto escreve num campo.
mail-shortcut-forward = Reencaminhar
mail-shortcut-help = Mostrar este guia
mail-shortcut-next = Conversa seguinte
mail-shortcut-open-conv = Abrir conversa
mail-shortcut-previous = Conversa anterior
mail-shortcut-reply = Responder
mail-shortcut-reply-all = Responder a todos
mail-shortcut-search = Procurar
mail-shortcut-undo = Anular arquivo
mail-shortcuts-title = Atalhos de teclado
mail-thread-forward = Reencaminhar
mail-thread-more = Mais
mail-thread-select = Selecionar { $subject }
mail-undo-expired = O prazo para anular terminou.
mail-tracking-prefs = Configurações de notificação
mail-tracking-mute = Silenciar notificações de possível abertura por 24 horas
mail-tracking-quiet = Horas de silêncio
mail-tracking-quiet-from = de
mail-tracking-quiet-to = até
mail-tracking-prefs-save = Salvar configurações de notificação
mail-tracking-prefs-saved = Configurações de notificação salvas.
mail-tracking-prefs-failed = Configurações de notificação não foram salvas.
mail-count-selected = { $count } selecionadas
mail-search-results = { $count } resultados para “{ $query }”
mail-search-load-more = Carregar mais
mail-search-loaded = { $count } carregados para “{ $query }”
mail-search-loaded-count = { $count } carregados

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Anexar arquivo
mail-command-bold = Negrito
mail-command-italic = Itálico
mail-command-underline = Sublinhado
mail-command-bulleted-list = Lista com marcadores
mail-command-numbered-list = Lista numerada
mail-command-insert-link = Inserir link
mail-command-insert-image = Inserir imagem
mail-command-insert-template = Inserir modelo
mail-command-insert-signature = Inserir assinatura
mail-placeholder-email = voce@exemplo.com
mail-refresh-unavailable = Não foi possível atualizar os e-mails. Tente novamente.

mail-followup-review = Revisar antes de criar
mail-followup-review-hint = Preparado a partir da conversa de e-mail “{title}”. Nada é criado até você confirmar.
mail-followup-prefill = Preenchido para revisão
mail-followup-thread = Conversa de e-mail
mail-followup-opened = Aberto em {app} para revisão — ainda não criado.
mail-followup-confirm-copy = Confirmar cópia
mail-followup-drive-saving = Salvando cópia no Drive...
mail-followup-drive-created = Cópia salva no Drive.
mail-followup-destination-task = Tarefas — nova tarefa
mail-followup-destination-calendar = Calendário — novo evento
mail-followup-destination-meet = Meet — nova sala de reunião
mail-followup-destination-drive = Drive — cópia do e-mail
mail-followup-permission-task = Cria uma tarefa visível no workspace e para os responsáveis.
mail-followup-permission-calendar = Cria um evento no seu calendário; convidados precisam de convite.
mail-followup-permission-meet = Cria uma sala de reunião neste workspace; entradas usam sua conta.
mail-followup-permission-drive = Copia o conteúdo selecionado para o seu workspace do Drive.
mail-followup-prefill-task = Título e prazo (quando informado) com a referência da conversa; nada é salvo até Criar tarefa.
mail-followup-prefill-calendar = Título e horário de início/fim com a referência da conversa; nada é salvo até Salvar.
mail-followup-prefill-meet = Título e descrição com a referência da conversa; nada é criado até Criar e entrar.
mail-followup-prefill-drive = Cópia no Drive com a referência da conversa e anexos selecionados; nada é salvo até Confirmar cópia.
mail-download-attachment = Baixar anexo
mail-sent-success = E-mail enviado
mail-sent-local-demo = Salvo em Enviados na caixa de demonstração local. Nenhuma mensagem externa foi enviada.
mail-label-created = Marcador criado
mail-template-saved = Modelo salvo
mail-rule-delete-confirm = Excluir esta regra?
mail-rule-deleted = Regra excluída
mail-rule-delete-failed = Não foi possível excluir a regra. Tente novamente.

# #3680 work item / narrow / review strings
mail-followup-from-email = Acompanhamento do e-mail
mail-followup-participants = Participantes
mail-followup-participants-empty = Nenhum participante selecionado.
mail-rail-resize-label = Redimensionar a barra de caixas de correio
mail-rail-resize-hint = Arraste ou use as teclas de seta para redimensionar a barra de caixas de correio
mail-draft-minimized-label = Rascunho minimizado: {subject}
