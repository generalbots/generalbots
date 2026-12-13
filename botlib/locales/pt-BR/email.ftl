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
