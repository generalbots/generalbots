# =============================================================================
# General Bots — ko — 오피스 저장/내보내기 결과 (#3270)
# 자리표시자 ({path}, {count}, {reason}, {code}, {fidelity})는 유지됩니다.
# =============================================================================

office-save-title-saved = 저장됨
office-save-title-degraded = 경고와 함께 저장됨
office-save-title-failed = 저장 실패
office-save-title-exported = 내보냄
office-save-title-export-degraded = 경고와 함께 내보냄

office-save-target-in-place = 원본 파일에 기록됨: {path}
office-save-target-copy = 사본으로 기록됨: {path} (열린 파일은 변경되지 않음)
office-save-target-model-only = General Bots에만 저장됨 — 이 항목에는 업데이트할 Drive 파일이 없습니다.
office-save-target-unknown = 서버가 어떤 파일을 기록했는지 보고하지 않았습니다.
office-save-export-file = 파일: {path}

office-save-fidelity-preserved = 충실도: 보존됨 — 원본 패키지를 그대로 유지
office-save-fidelity-regenerated = 충실도: 재생성됨 — 편집기 모델에서 다시 작성
office-save-fidelity-regenerated-theme = 충실도: 재생성됨 — 다시 작성하되 원본 테마 유지
office-save-fidelity-in-place = 충실도: 원본 파일 — 열린 파일을 수정함
office-save-fidelity-html = 충실도: HTML 사본 — Office 패키지 없음
office-save-fidelity-model-only = 충실도: 편집기 모델만
office-save-fidelity-not-written = 충실도: Drive에 기록되지 않음
office-save-fidelity-unknown = 충실도: {fidelity}

office-save-reason = 이유: {reason}
office-save-reason-structural-change = 슬라이드 구조가 변경되었습니다
office-save-reason-text-patch-failed = 원본 패키지를 수정할 수 없었습니다
office-save-reason-source-unreadable = 원본 패키지를 읽을 수 없었습니다
office-save-reason-no-source-package = 원본 패키지가 보관되지 않았습니다
office-save-reason-write-failed = Drive 파일에 기록할 수 없었습니다
office-save-reason-export-failed = 내보내기를 만들 수 없었습니다
office-save-reason-bucket-not-writable = 원본 버킷에 쓸 수 없습니다
office-save-reason-no-snapshot = 원본 통합 문서가 보관되지 않았습니다
office-save-reason-non-ooxml-source = 원본 파일이 OOXML 패키지가 아닙니다

office-save-cells-preserved = 바이트 단위로 유지된 셀: {count}
office-save-cells-reemitted = 다시 출력된 셀: {count}

office-save-warning-degraded = 원본 서식 일부가 손실될 수 있습니다.
office-save-warning-not-written = 편집기 내용은 저장되었지만 Drive 파일은 업데이트되지 않았습니다.
office-save-warning-html-only = 열린 Office 파일은 업데이트되지 않았고 General Bots 사본만 변경되었습니다.
office-save-warning-rich-text-flattened = 서식 있는 텍스트가 일반 텍스트로 변환되었습니다.
office-save-warning-formula-structure-lost = 수식의 공유/배열 구조가 손실되었습니다.
office-save-warning-worksheet-not-patched = 워크시트 일부가 수정되지 않았습니다. 해당 셀이 편집기와 다를 수 있습니다.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = 연 파일은 변경되지 않았습니다: {path}
office-save-reason-doc-save-fidelity-refused = 서식을 잃지 않고는 파일을 다시 쓸 수 없습니다
office-save-reason-package-not-refreshed = 저장된 Word 패키지를 갱신하지 못했습니다
office-save-reason-not-representable = Docs는 .docx 및 .html 파일만 다시 쓸 수 있습니다
office-save-reason-regenerate-failed = 텍스트에서 문서를 다시 만들지 못했습니다
office-save-patch-not-preserved = 보존하지 못한 변경 사항:
office-save-patch-paragraph-count-drift = 파일에는 문단이 {source}개, 편집기에는 {model}개 있습니다. 위치로 맞추면 파일이 손상됩니다.
office-save-patch-unpatchable-paragraph = {paragraph}번 문단에는 서식을 훼손하지 않고 다시 쓸 수 있는 텍스트가 없습니다.
office-save-patch-package-unreadable = 저장된 패키지를 읽을 수 없습니다({detail}).
office-save-patch-table-style-change = 표 {table}의 스타일 또는 서식이 변경되어 안전하게 다시 쓸 수 없습니다.
office-save-patch-table-structure-change = 표 {table}의 행, 열, 병합 또는 셀(빈 행 포함)이 변경되어 안전하게 다시 쓸 수 없습니다.
office-save-patch-docx-source-read-failed = 저장된 Word 패키지를 읽을 수 없습니다({detail}).
office-save-patch-docx-source-missing = 저장된 Word 패키지가 없습니다({detail}).
office-save-patch-docx-preservation-conflict = 변경하면 보호된 콘텐츠가 분리되므로 저장된 Word 패키지는 변경되지 않았습니다({detail}).
office-save-rebuild-copy-action = 다시 만든 사본 저장
office-save-rebuild-copy-detail = 열린 Drive 파일이 편집기 텍스트로 다시 만들어집니다. 지원되지 않는 표 서식은 유지되지 않습니다.
office-save-warning-unknown = 경고: {code}
office-save-more-warnings = 외 {count}개의 경고

office-save-dismiss = 저장 알림 닫기
office-save-no-report = 서버가 저장 결과를 보고하지 않았습니다.

office-save-classification-export = 분류: {label}
office-save-classification-downgrade = 분류: {label} — 이 내보내기에 워터마크가 적용되지 않았습니다.
office-save-reason-source-conflict = 열린 파일이 연 후 Drive에서 변경되었습니다
