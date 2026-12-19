use super::common::{read_rel, Checks};
use regex::Regex;

struct Step<'a> {
    op: &'a str,
    app: Option<&'a str>,
    label: Option<&'a str>,
}

fn is_mail_send_step(step: Option<&Step>, plan_app: &str) -> bool {
    let step = match step {
        Some(step) => step,
        None => return false,
    };
    let app = step.app.unwrap_or(plan_app);
    if app != "mail" {
        return false;
    }
    if step.op == "submit" {
        return true;
    }
    if step.op != "click" {
        return false;
    }
    let label = step.label.unwrap_or("");
    Regex::new(r"(?i)send|envi|absend|invia|отправ|送信|보내|发送")
        .map(|re| re.is_match(label))
        .unwrap_or(false)
}

#[test]
fn ui_orchestrator_mail_guard_contract() {
    let module = read_rel("botui/ui/suite/js/ui-orchestrator/99_execute.js");
    let mut checks = Checks::new();
    checks.check(module.contains("isMailSendStep: isMailSendStep"), "guard is exported");
    checks.check(module.contains("function isMailSendStep(step, plan)"), "guard implemented");
    checks.check(module.contains("mail-automation-send-blocked"), "mail send blocked message key");

    let plan_mail = "mail";
    let plan_drive = "drive";
    let step = |op, app, label| Step { op, app, label };

    checks.check(is_mail_send_step(Some(&step("click", None, Some("send"))), plan_mail), "mail click send");
    checks.check(is_mail_send_step(Some(&step("click", None, Some("Send"))), plan_mail), "mail click Send");
    checks.check(is_mail_send_step(Some(&step("click", None, Some("Enviar"))), plan_mail), "mail click Enviar");
    checks.check(is_mail_send_step(Some(&step("submit", None, None)), plan_mail), "mail form submit");
    checks.check(!is_mail_send_step(Some(&step("click", None, Some("Compose"))), plan_mail), "mail click compose");
    checks.check(!is_mail_send_step(Some(&step("fill", None, Some("a@b.c"))), plan_mail), "mail fill");
    checks.check(!is_mail_send_step(Some(&step("click", None, Some("Send"))), "campaigns"), "other app send");
    checks.check(is_mail_send_step(Some(&step("click", Some("mail"), Some("Send"))), plan_drive), "step app wins");
    checks.check(!is_mail_send_step(None, plan_mail), "missing step");
    checks.finish("ui_orchestrator_mail_guard");
}
