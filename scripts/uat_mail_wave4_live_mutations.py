"""Mutation flow checks for #4752 Mail wave4 loopback API runner."""
from __future__ import annotations

import re
import sys
from pathlib import Path
from urllib.parse import quote

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uat_mail_wave4_lib import find_item_pair  # noqa: E402
from uat_mail_wave4_live_support import _is_uuid  # noqa: E402


class LiveMutations:
    def _labels_rules_signatures(self) -> None:
        created_label = self.t.request("POST", "/api/email/labels", {
            "name": "UAT4752W4Label", "color": "#ef4444"})
        label_body = created_label.json() if created_label.status == 200 else None
        label_created = (created_label.status == 200 and isinstance(label_body, dict)
                         and label_body.get("success") is True)
        labels = self.t.request("GET", "/api/ui/email/labels")
        label_pair = find_item_pair(labels.text, '<button type="button" class="label-item"',
                                    "data-label-id", "UAT4752W4Label")
        label_id = label_pair[0] if label_pair else None
        self.add("w4_14_label_create_refresh", label_created and label_id is not None,
                 {"status": created_label.status, "labels_status": labels.status,
                  "label_listed": label_id is not None})
        if label_id:
            deleted = self.t.request("POST", "/api/email/labels/delete", {"label_id": label_id})
            deleted_body = deleted.json() if deleted.status == 200 else None
            after = self.t.request("GET", "/api/ui/email/labels")
            gone = "UAT4752W4Label" not in after.text
            self.add("w4_14_label_delete", deleted.status == 200
                     and isinstance(deleted_body, dict) and deleted_body.get("success") is True and gone,
                     {"status": deleted.status, "removed_from_list": gone})
        else:
            self.add("w4_14_label_delete", False, {"reason": "created label not found"})

        created_rule = self.t.request("POST", "/api/email/rules", {
            "name": "UAT4752W4Rule", "condition": "uat4752w4@example.invalid",
            "action": "archive"})
        rule_body = created_rule.json() if created_rule.status == 200 else None
        rules = self.t.request("GET", "/api/ui/email/rules")
        rule_pair = find_item_pair(rules.text, '<div class="rule-item"', "data-rule-id",
                                   "UAT4752W4Rule")
        rule_id = rule_pair[0] if rule_pair else None
        self.add("w4_15_rule_create_listed", created_rule.status == 200
                 and isinstance(rule_body, dict) and rule_body.get("success") is True
                 and rule_id is not None,
                 {"status": created_rule.status, "rule_listed": rule_id is not None})
        if rule_id:
            toggle = self.t.request("POST", "/api/email/rules/" + quote(rule_id) + "/enabled",
                                    {"is_active": False})
            toggle_body = toggle.json() if toggle.status == 200 else None
            self.add("w4_15_rule_toggle", toggle.status == 200
                     and isinstance(toggle_body, dict) and toggle_body.get("success") is True
                     and toggle_body.get("is_active") is False,
                     {"status": toggle.status})
            first = self.t.request("DELETE", "/api/email/rules/" + quote(rule_id))
            first_body = first.json() if first.status == 200 else None
            second = self.t.request("DELETE", "/api/email/rules/" + quote(rule_id))
            self.add("w4_15_rule_delete_twice_404",
                     first.status == 200 and isinstance(first_body, dict)
                     and first_body.get("success") is True and second.status == 404,
                     {"first_status": first.status, "second_status": second.status})
        else:
            self.add("w4_15_rule_delete_twice_404", False, {"reason": "created rule not found"})

        sig_list = self.t.request("GET", "/api/email/signatures")
        sig_data = sig_list.json() if sig_list.status == 200 else None
        sigs = [s for s in (sig_data or {}).get("signatures", []) if isinstance(s, dict)] if isinstance(sig_data, dict) else []
        self.fixture_signature_id = next((str(s.get("id")) for s in sigs
                                          if s.get("name") == "Sample signature"
                                          and s.get("is_default") is True), self.fixture_signature_id)
        created_sig = self.t.request("POST", "/api/email/signatures", {
            "name": "UAT4752W4Signature", "content_html": "<p>UAT Wave4</p>",
            "content_plain": "UAT Wave4", "is_default": False})
        sig_body = created_sig.json() if created_sig.status == 200 else None
        new_sig_id = sig_body.get("id") if isinstance(sig_body, dict) else None
        self.add("w4_16_signature_create", created_sig.status == 200
                 and isinstance(sig_body, dict) and sig_body.get("success") is True
                 and isinstance(new_sig_id, str) and _is_uuid(new_sig_id),
                 {"status": created_sig.status, "id_present": bool(new_sig_id)})
        if new_sig_id and self.fixture_signature_id:
            listed = self.t.request("GET", "/api/email/signatures")
            listed_body = listed.json() if listed.status == 200 else None
            listed_sigs = listed_body.get("signatures", []) if isinstance(listed_body, dict) else []
            parity = (listed.status == 200 and new_sig_id in [str(s.get("id")) for s in listed_sigs]
                      and "UAT4752W4Signature" in [s.get("name") for s in listed_sigs])
            default_before = self.t.request("GET", "/api/email/signatures/default")
            default_before_body = default_before.json()
            default_before_sig = (default_before_body.get("signature")
                                  if isinstance(default_before_body, dict) and "signature" in default_before_body
                                  else default_before_body)
            default_before_ok = (default_before.status == 200 and isinstance(default_before_sig, dict)
                                 and str(default_before_sig.get("id")) == self.fixture_signature_id)
            self.add("w4_16_signature_list_and_default_parity", parity and default_before_ok,
                     {"list_status": listed.status, "new_listed": parity,
                      "default_still_seed": default_before_ok})
            updated = self.t.request("PUT", "/api/email/signatures/" + quote(new_sig_id),
                                     {"is_default": True})
            updated_body = updated.json() if updated.status == 200 else None
            default_new = self.t.request("GET", "/api/email/signatures/default")
            default_new_body = default_new.json()
            default_new_sig = (default_new_body.get("signature")
                               if isinstance(default_new_body, dict) and "signature" in default_new_body
                               else default_new_body)
            new_default_ok = (updated.status == 200 and isinstance(updated_body, dict)
                              and updated_body.get("success") is True and default_new.status == 200
                              and isinstance(default_new_sig, dict)
                              and str(default_new_sig.get("id")) == new_sig_id)
            self.add("w4_16_signature_default_switch", new_default_ok,
                     {"update_status": updated.status, "default_status": default_new.status,
                      "matches_new": new_default_ok})
            restored = self.t.request("PUT", "/api/email/signatures/" + quote(self.fixture_signature_id),
                                      {"is_default": True})
            default_restored = self.t.request("GET", "/api/email/signatures/default")
            default_restored_body = default_restored.json()
            default_restored_sig = (default_restored_body.get("signature")
                                    if isinstance(default_restored_body, dict) and "signature" in default_restored_body
                                    else default_restored_body)
            restore_ok = (restored.status == 200 and default_restored.status == 200
                          and isinstance(default_restored_sig, dict)
                          and str(default_restored_sig.get("id")) == self.fixture_signature_id)
            self.add("w4_16_signature_default_restore", restore_ok,
                     {"restore_status": restored.status, "default_status": default_restored.status})
            deleted = self.t.request("DELETE", "/api/email/signatures/" + quote(new_sig_id))
            deleted_body = deleted.json() if deleted.status == 200 else None
            self.add("w4_16_signature_delete", deleted.status == 200
                     and isinstance(deleted_body, dict) and deleted_body.get("success") is True,
                     {"status": deleted.status})
        else:
            self.add("w4_16_signature_parity", False, {"reason": "signature ids unavailable"})

    def _bulk_and_delete_flow(self) -> None:
        if self.compose_message_id:
            archived = self.t.request("POST", "/api/email/bulk/archive",
                                      {"ids": [self.compose_message_id]})
            arch_body = archived.json() if archived.status == 200 else None
            entries = (((arch_body or {}).get("data") or {}).get("archived")
                       if isinstance(arch_body, dict) else None)
            self.add("w4_18_bulk_archive", archived.status == 200
                     and isinstance(arch_body, dict) and arch_body.get("success") is True
                     and isinstance(entries, list) and bool(entries),
                     {"status": archived.status, "archived_count": len(entries or [])})
            if isinstance(entries, list) and entries:
                restored = self.t.request("POST", "/api/email/bulk/restore",
                                          {"entries": entries})
                rest_body = restored.json() if restored.status == 200 else None
                restored_count = (((rest_body or {}).get("data") or {}).get("restored")
                                  if isinstance(rest_body, dict) else None)
                self.add("w4_18_bulk_restore", restored.status == 200
                         and isinstance(rest_body, dict) and rest_body.get("success") is True
                         and isinstance(restored_count, int) and restored_count >= 1,
                         {"status": restored.status, "restored": restored_count})
            else:
                self.add("w4_18_bulk_restore", False, {"reason": "no archive snapshot"})
        else:
            self.add("w4_18_bulk_archive", False, {"reason": "no compose message id"})
            self.add("w4_18_bulk_restore", False, {"reason": "no compose message id"})
        target_id = self.reply_message_id
        if target_id:
            bulk_deleted = self.t.request("POST", "/api/email/bulk/delete", {"ids": [target_id]})
            bulk_body = bulk_deleted.json() if bulk_deleted.status == 200 else None
            self.add("w4_19_bulk_delete_api", bulk_deleted.status == 200
                     and isinstance(bulk_body, dict) and bulk_body.get("success") is True,
                     {"status": bulk_deleted.status})
            first = self.t.request("DELETE", "/api/ui/email/" + quote(target_id) + "/delete")
            first_ok = (first.status == 200 and "Email deleted" in first.text)
            self.add("w4_20_delete_first_200", first_ok,
                     {"status": first.status, "deleted_marker": "Email deleted" in first.text})
            second = self.t.request("DELETE", "/api/ui/email/" + quote(target_id) + "/delete")
            self.add("w4_20_delete_second_404", second.status == 404,
                     {"status": second.status, "not_200": second.status != 200})
            content = self.t.request("GET", "/api/ui/email/content/" + quote(target_id))
            self.add("w4_21_content_after_delete_404",
                     content.status == 404 and "Email not found" in content.text,
                     {"status": content.status, "not_500": content.status != 500,
                      "not_found_marker": "Email not found" in content.text})
        else:
            for cid in ("w4_19_bulk_delete_api", "w4_20_delete_first_200",
                        "w4_20_delete_second_404", "w4_21_content_after_delete_404"):
                self.add(cid, False, {"reason": "no reply message id"})
