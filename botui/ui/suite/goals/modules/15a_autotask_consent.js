// #3372 — the pure consent-binding rule of the AutoTask wizard.
//
// A consent is addressed by (objective, key result), never by its position in
// the form. Keeping the comparison here lets the wizard, the capture guard and
// the offline regression test agree on one definition of "same target".
(function (app) {
  "use strict";

  function targetKey(objectiveId, keyResultId) {
    return String(objectiveId || "") + "::" + String(keyResultId || "");
  }

  function consentTarget(objectiveId, keyResultId) {
    if (!objectiveId || !keyResultId) return null;
    return {
      key: targetKey(objectiveId, keyResultId),
      objectiveId: String(objectiveId),
      keyResultId: String(keyResultId),
    };
  }

  function consentMatches(target, current) {
    if (!target || !current) return false;
    return String(target.key) === String(current.key) &&
      String(target.objectiveId) === String(current.objectiveId) &&
      String(target.keyResultId) === String(current.keyResultId);
  }

  Object.assign(app, {
    autotaskTargetKey: targetKey,
    autotaskConsentTarget: consentTarget,
    autotaskConsentMatches: consentMatches,
  });
})(window.__gbGoals = window.__gbGoals || {});
