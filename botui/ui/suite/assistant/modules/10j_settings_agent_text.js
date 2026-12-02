"use strict";
/**
 * 10j_settings_agent_text.js -- Agent runtime text: short chip labels,
 * body descriptions, error messages with remediation, step names, policy
 * text, and formatting helpers.
 *
 * Loaded before 10k_settings_agent_runtime.js, which reads A._artText.
 */
(function () {
var A = window.GBAssistant;

function tr(pt, en) { return A.locale && A.locale.startsWith("pt") ? pt : en; }
function esc(s) {
    return String(s == null ? "" : s)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;")
        .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
}

/* ---- formatting helpers ---- */

function fmtBytes(bytes) {
    if (bytes == null || bytes <= 0) { return ""; }
    return A.fmtBytes(bytes);
}

/* ---- short chip labels (one line, no sentence) ---- */

function chipLabel(state) {
    var map = {
        unsupported:          tr("Não disponível neste computador", "Not available on this computer"),
        policy_blocked:       tr("Bloqueado pela organização", "Blocked by your organization"),
        needs_virtualization: tr("Falta ativar a virtualização", "Virtualization is off"),
        needs_wsl:            tr("Não instalado", "Not installed"),
        not_installed:        tr("Não instalado", "Not installed"),
        needs_reboot:         tr("Falta reiniciar", "Restart needed"),
        installing:           tr("Instalando", "Installing"),
        paused:               tr("Instalação pausada", "Installation paused"),
        resume:               tr("Pronto para continuar", "Ready to continue"),
        broken:               tr("Instalação com problema", "Install problem"),
        ready:                tr("Instalado", "Installed")
    };
    return map[state] || state;
}

/* badge CSS class per state: neutral, gb-badge-warn, gb-badge-danger, gb-badge-active, gb-badge-ok */
function chipClass(state) {
    var map = {
        unsupported: "gb-badge-danger", policy_blocked: "gb-badge-danger",
        broken: "gb-badge-danger", paused: "gb-badge-warn", resume: "gb-badge-warn",
        needs_virtualization: "gb-badge-warn", needs_wsl: "gb-badge-warn",
        needs_reboot: "gb-badge-warn", not_installed: "gb-badge-warn",
        installing: "gb-badge-active", ready: "gb-badge-ok"
    };
    return map[state] || "";
}

/* ---- body descriptions (plain language for a rookie) ---- */

function stateDesc(state, status) {
    switch (state) {
    case "unsupported":
        return tr("Este computador não tem os requisitos necessários para o Modo Agente. É necessário um computador com Windows 10 ou 11 (64 bits) que suporte virtualização.",
                  "This computer does not meet the requirements for Agent Mode. A computer with Windows 10 or 11 (64-bit) with virtualisation support is needed.");
    case "policy_blocked":
        return tr("Uma configuração da sua organização impede a instalação do Modo Agente. Fale com o time de TI para liberar o recurso.",
                  "A setting from your organization prevents Agent Mode installation. Talk to your IT team to enable this feature.");
    case "needs_virtualization":
        return tr("O Modo Agente precisa de uma configuração do próprio computador (virtualização de hardware) que está desativada. Essa configuração é alterada pelo fabricante, pelo time de TI ou no menu de inicialização do computador (BIOS/UEFI).",
                  "Agent Mode needs a hardware setting (hardware virtualisation) that is currently off. This setting is changed by the manufacturer, IT team, or in the computer startup menu (BIOS/UEFI).");
    case "needs_wsl": case "not_installed":
        return installDesc(status);
    case "needs_reboot":
        return tr("Para continuar a instalação do Modo Agente, reinicie o computador. Use Reiniciar, não Desligar.\nDepois abra o General Bots Lite e volte a esta tela: a instalação continua de onde parou.",
                  "To continue installing Agent Mode, restart the computer. Use Restart, not Shut down.\nThen open General Bots Lite and come back to this screen: the installation continues where it left off.");
    case "installing":
        return tr("A Máquina Virtual está sendo instalada. Você pode continuar usando o aplicativo enquanto isso.",
                  "The Virtual Machine is being installed. You can keep using the app meanwhile.");
    case "paused":
        return tr("A instalação foi pausada. O que já foi baixado está guardado.",
                  "Installation was paused. What has been downloaded is kept.");
    case "resume":
        return tr("O computador foi reiniciado e o suporte a Linux (WSL) está pronto. Clique em Continuar para terminar de instalar a Máquina Virtual.",
                  "The computer has restarted and the Linux support (WSL) is ready. Click Continue to finish installing the Virtual Machine.");
    case "broken":
        return ""; /* error text replaces this */
    case "ready":
        return tr("A Máquina Virtual está instalada e pronta.\nLigue a chave Agente numa conversa para o agente usar comandos e arquivos nela. Os agentes por assinatura também podem ser usados agora.",
                  "The Virtual Machine is installed and ready.\nTurn on the Agent switch in a conversation to let the agent use commands and files in it. Subscription agents can be used now too.");
    default: return "";
    }
}

function installDesc(status) {
    var text = tr(
        "A Máquina Virtual ainda não está instalada neste computador. A instalação coloca o suporte a Linux do Windows (WSL), um Linux pequeno e a área de trabalho do agente.",
        "The Virtual Machine is not installed on this computer yet. The install adds the Windows Linux support (WSL), a small Linux and the agent's workspace.");
    var parts = [];
    if (status && status.download_bytes) {
        parts.push("Download: " + fmtBytes(status.download_bytes));
    }
    if (status && status.disk_bytes) {
        parts.push(tr("Espaço em disco: ", "Disk space: ") + fmtBytes(status.disk_bytes));
    }
    if (parts.length) { text += "\n" + parts.join(" | "); }
    if (status && status.needs_admin) {
        text += "\n" + tr("O Windows vai pedir permissão de administrador uma vez e pode pedir para reiniciar.",
                          "Windows will ask for administrator permission once and may ask for a restart.");
    }
    return text;
}

/* ---- error text with remediation per code ---- */

function errorText(code, status) {
    var detail = (status && status.last_error && status.last_error.detail) || "";
    var isCert = code === "offline" && /certificate/i.test(detail);
    var map = {
        cancelled: tr("A instalação foi cancelada.",
                       "Installation was cancelled."),
        offline:   isCert
                   ? tr("A rede deste computador inspeciona conexões seguras e o download foi recusado. Fale com o time de TI.",
                        "This computer’s network inspects secure connections and the download was refused. Talk to your IT team.")
                   : tr("Sem conexão com a internet. Verifique a rede e tente de novo.",
                        "No internet connection. Check the network and try again."),
        checksum:  tr("O download veio corrompido. Ele será baixado de novo automaticamente.",
                       "The download came corrupted. It will be downloaded again automatically."),
        disk_full: tr("Não há espaço suficiente em disco.",
                       "Not enough disk space.") +
                   (status && status.disk_bytes
                    ? " " + tr("São necessários pelo menos ", "At least ") + fmtBytes(status.disk_bytes) + tr(" livres.", " free.")
                    : ""),
        wsl_failed:        tr("A instalação do suporte a Linux falhou. Tente de novo. Se o problema repetir, remova e instale de novo.",
                               "Linux support installation failed. Try again. If the problem repeats, remove and reinstall."),
        import_failed:     tr("A importação do ambiente falhou. Tente de novo. Se o problema repetir, remova e instale de novo.",
                               "Environment import failed. Try again. If the problem repeats, remove and reinstall."),
        first_boot_failed: tr("A primeira inicialização do ambiente falhou. Tente de novo. Se o problema repetir, remova e instale de novo.",
                               "First boot of the environment failed. Try again. If the problem repeats, remove and reinstall."),
        needs_reboot:      tr("Reinicie o computador (use Reiniciar, não Desligar) e tente de novo.",
                               "Restart the computer (use Restart, not Shut down) and try again."),
        needs_wsl:         tr("O suporte a Linux do Windows (WSL) não está funcionando neste computador. Tente de novo: o Windows vai pedir permissão de administrador para instalá-lo e depois pedir para reiniciar.",
                               "The Windows Linux support (WSL) is not working on this computer. Try again: Windows will ask for administrator permission to install it and then ask for a restart."),
        needs_virtualization: tr("A virtualização está desligada neste computador. Ative-a nas configurações de firmware (BIOS/UEFI) e tente de novo. Se precisar, peça ajuda ao time de TI.",
                                 "Virtualization is off on this computer. Turn it on in the firmware settings (BIOS/UEFI), then try again. Ask your IT team for help if needed."),
        stalled:           tr("A instalação parou de responder. Tente de novo. Se continuar parada, feche e abra o aplicativo.",
                               "The installation stopped responding. Try again. If it stays stuck, close and reopen the app."),
        unknown:           tr("Erro desconhecido.",
                               "Unknown error.")
    };
    if (code === "wsl_failed") {
        var wsl = wslFailedText(detail);
        if (wsl) { return wsl; }
    }
    return map[code] || map.unknown;
}

/* wsl_failed outcomes the backend names in its (English) detail. */
function wslFailedText(detail) {
    if (detail.indexOf("automatic WSL repair did not work") >= 0) {
        return tr("A instalação automática do suporte a Linux (WSL) não funcionou. Instale o WSL pela Microsoft Store, ou rode wsl --install num terminal de administrador, e tente de novo.",
                  "The automatic install of the Linux support (WSL) did not work. Install WSL from the Microsoft Store, or run wsl --install in an administrator terminal, then try again.");
    }
    if (detail.indexOf("did not match its checksum") >= 0) {
        return tr("O pacote do suporte a Linux baixado não confere. Tente de novo para baixá-lo outra vez.",
                  "The downloaded Linux support package did not check out. Try again to download it again.");
    }
    if (detail.indexOf("WSL package could not be installed") >= 0) {
        return tr("O pacote do suporte a Linux não pôde ser instalado. Tente de novo.",
                  "The Linux support package could not be installed. Try again.");
    }
    if (detail.indexOf("Virtual Machine Platform feature") >= 0) {
        return tr("O Windows não ativou a Plataforma de Máquina Virtual. Tente de novo.",
                  "Windows did not turn on Virtual Machine Platform. Try again.");
    }
    return "";
}

/* ---- phases and steps ----
 * The backend's steps, grouped in the four phases a person can follow.
 * WSL steps are skipped when Windows already has it; the phase then shows
 * as done once a later step starts. */

var PHASES = [
    { steps: ["wsl_download", "wsl"],
      name: function () { return tr("Suporte a Linux (WSL)", "Linux support (WSL)"); } },
    { steps: ["rootfs_download", "distro_import", "first_boot"],
      name: function () { return tr("Linux do agente", "The agent's Linux"); } },
    { steps: ["image_download", "image_import"],
      name: function () { return tr("Área de trabalho do agente", "Agent workspace"); } },
    { steps: ["finish"],
      name: function () { return tr("Conferência final", "Final check"); } }
];

function phaseIndex(step) {
    for (var i = 0; i < PHASES.length; i++) {
        if (PHASES[i].steps.indexOf(step) >= 0) { return i; }
    }
    return 0;
}

function stepName(step) {
    var map = {
        wsl:             tr("Instalando o suporte a Linux (WSL)", "Installing the Linux support (WSL)"),
        wsl_download:    tr("Baixando o suporte a Linux (WSL)", "Downloading the Linux support (WSL)"),
        rootfs_download: tr("Baixando o Linux do agente", "Downloading the agent's Linux"),
        distro_import:   tr("Instalando o Linux do agente", "Installing the agent's Linux"),
        first_boot:      tr("Ligando o Linux pela primeira vez", "Starting the Linux for the first time"),
        image_download:  tr("Baixando a área de trabalho do agente", "Downloading the agent workspace"),
        image_import:    tr("Preparando a área de trabalho do agente", "Preparing the agent workspace"),
        finish:          tr("Conferindo se tudo funciona", "Checking that everything works")
    };
    return map[step] || tr("Preparando a instalação", "Preparing the install");
}

function stepHasBytes(step) {
    return step === "rootfs_download" || step === "image_download" || step === "wsl_download";
}

/* What happens during a step that reports no byte count. */
function stepActivity(step, percent) {
    var slow = " " + tr("Isso pode levar alguns minutos.", "This can take a few minutes.");
    switch (step) {
    case "wsl":
        return percent >= 100
            ? tr("O suporte a Linux (WSL) está pronto.", "The Linux support (WSL) is ready.")
            : tr("O Windows pede permissão de administrador para instalar o suporte a Linux (WSL).",
                 "Windows asks for administrator permission to install the Linux support (WSL).") + slow;
    case "distro_import":
        return tr("Instalando um Linux pequeno neste computador.", "Installing a small Linux on this computer.") + slow;
    case "first_boot":
        return tr("O Linux do agente está ligando pela primeira vez.", "The agent's Linux is starting for the first time.") + slow;
    case "image_import":
        return tr("Colocando a área de trabalho do agente no Linux.", "Putting the agent workspace into the Linux.") + slow;
    case "finish":
        return tr("Falta pouco.", "Almost done.");
    default:
        return tr("Começando.", "Starting.") + slow;
    }
}

/* Ordered phase list. `done` phases get a check, `current` a ring. */
function phasesHtml(done, current) {
    var html = '<ol class="gb-art-phases">';
    PHASES.forEach(function (p, i) {
        var cls = i < done ? "is-done" : (i === current ? "is-current" : "");
        var mark = i < done ? "\u2713" : String(i + 1);
        var aria = i < done ? tr(" (concluída)", " (done)") : (i === current ? tr(" (em andamento)", " (in progress)") : "");
        html += '<li class="gb-art-phase ' + cls + '"><span class="gb-art-phase-mark" aria-hidden="true">' + mark +
            '</span><span>' + esc(p.name()) + '<span class="gb-sr-only">' + esc(aria) + '</span></span></li>';
    });
    return html + '</ol>';
}

/* ---- progress HTML ----
 * The bar's width goes in data-pct; the card sets it after rendering, as
 * the page's policy forbids inline styles. */

function progressHtml(status) {
    var step = status.progress_step || status.step || "";
    var percent = status.progress_percent != null ? status.progress_percent : (status.percent || 0);
    var doneBytes = status.progress_done_bytes || status.done_bytes || 0;
    var totalBytes = status.progress_total_bytes || status.total_bytes || 0;
    var phase = step ? phaseIndex(step) : 0;
    var wslDone = step === "wsl" && percent >= 100;
    var bytes = stepHasBytes(step) && totalBytes > 0;
    if (bytes && !percent) { percent = Math.floor((100 * doneBytes) / totalBytes); }
    var determinate = bytes || wslDone;
    var html = '<div class="gb-art-progress">' + phasesHtml(wslDone ? 1 : phase, wslDone ? 1 : phase);
    html += '<p class="gb-art-step"><strong>' + esc(stepName(step)) + '</strong></p>';
    html += '<div class="gb-dl-progress"><div class="gb-dl-bar' + (determinate ? '' : ' gb-dl-bar-wait') +
        '" role="progressbar"' + (determinate ? ' aria-valuenow="' + Math.min(100, Math.round(wslDone ? 100 : percent)) + '"' : '') +
        ' aria-valuemin="0" aria-valuemax="100"><i' +
        (determinate ? ' data-pct="' + Math.min(100, Math.round(wslDone ? 100 : percent)) + '"' : '') + '></i></div></div>';
    var line = bytes
        ? fmtBytes(doneBytes) + tr(" de ", " of ") + fmtBytes(totalBytes) + " (" + Math.min(100, Math.round(percent)) + "%)"
        : stepActivity(step, percent);
    html += '<p class="gb-dl-text gb-art-activity">' + esc(line) + '</p></div>';
    return html;
}

/* The phase list for the pauses between steps: after the WSL install
   (restart owed, or restarted and ready to continue). */
function pausedPhasesHtml(state) {
    if (state === "needs_reboot" || state === "resume") { return phasesHtml(1, -1); }
    return "";
}

/* ---- IT policy text ---- */

function policyText() {
    return tr(
        "Para ativar o Modo Agente neste computador, é necessário que o departamento de TI libere a instalação do Windows Subsystem for Linux (WSL2) e a criação de ambientes virtuais. Solicite ao time de TI que habilite a funcionalidade \"Subsistema do Windows para Linux\" e \"Plataforma de Máquina Virtual\" nas Funcionalidades do Windows, e que a política de grupo não bloqueie o comando wsl.exe.",
        "To enable Agent Mode on this computer, the IT department needs to allow Windows Subsystem for Linux (WSL2) installation and virtual environment creation. Ask the IT team to enable \"Windows Subsystem for Linux\" and \"Virtual Machine Platform\" in Windows Features, and ensure group policy does not block wsl.exe."
    );
}

/* ---- technical details for install ---- */

function techDetails() {
    return tr(
        "O Modo Agente instala o WSL2 (Windows Subsystem for Linux), importa uma distribuição Linux leve (GeneralBotsLite) e configura a área de trabalho dos agentes. Os dados ficam em %LOCALAPPDATA%\\generalbots\\stack\\agent-runtime.",
        "Agent Mode installs WSL2 (Windows Subsystem for Linux), imports a lightweight Linux distribution (GeneralBotsLite) and sets up the agent workspace. Data is stored in %LOCALAPPDATA%\\generalbots\\stack\\agent-runtime.");
}

/* ---- expose ---- */

function experimentalNote() {
    return tr(
        "Instalação experimental nesta prévia: ainda não foi validada em todos os computadores. Seus arquivos e conversas não são afetados.",
        "Experimental install in this preview: it has not been validated on every computer yet. Your files and conversations are not affected.");
}

A._artText = {
    tr: tr, esc: esc,
    fmtBytes: fmtBytes,
    chipLabel: chipLabel, chipClass: chipClass,
    stateDesc: stateDesc, errorText: errorText,
    stepName: stepName, policyText: policyText,
    progressHtml: progressHtml, pausedPhasesHtml: pausedPhasesHtml,
    techDetails: techDetails,
    experimentalNote: experimentalNote
};

})();
