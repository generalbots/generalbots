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
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = 열린 파일이 읽기 전용이거나 이 계정으로 덮어쓸 수 없습니다
office-save-reason-derived-reference = 변경된 수식이 오프라인에서 추적할 수 없는 파생 또는 추적 불가 참조(정의된 이름, 구조화된 표, 분출/배열 범위, 순환, 외부 통합 문서 또는 누락된 시트)에 도달해 통합 문서를 안전하게 다시 쓸 수 없습니다
office-save-reason-untraceable-reference = 정의된 이름 또는 구조화된 표 참조를 오프라인에서 추적할 수 없습니다
office-save-reason-link-revoke-failed = 업데이트 전에 파일의 공유 링크를 취소할 수 없습니다
office-save-reason-storage-unavailable = 통합 문서 저장소를 일시적으로 사용할 수 없습니다
office-save-reason-access-denied = 이 계정에는 이 작업에 대한 권한이 없습니다
office-save-reason-not-found = 통합 문서를 찾을 수 없습니다
office-save-reason-preview-incomplete = 통합 문서가 아직 첫 창 미리보기이며 완전히 로드되지 않았습니다
office-save-reason-resource-limit = 요청이 스프레드시트 메모리, 크기 또는 범위 한도를 초과합니다
office-save-reason-server-busy = 서버가 다른 Office 내보내기로 바쁩니다
office-save-reason-destination-exists = 사본 대상이 이미 있습니다
office-save-reason-destination-mismatch = 사본 대상이 정규 형제 경로가 아닙니다
office-save-reason-destination-unsafe = 사본 대상이 안전한 형제 경로가 아닙니다
office-save-reason-copy-unavailable = 이 통합 문서 상태에서는 사본 저장을 사용할 수 없습니다
office-save-reason-copy-invalid = 생성된 사본이 유효한 OOXML 통합 문서가 아닙니다
office-save-reason-worksheet-protected = 시트 또는 범위가 이 변경에 대해 보호되어 있습니다
office-save-reason-calculation-not-checked = 저장된 통합 문서의 계산 최신 여부를 확인하지 않았습니다
office-save-failure-keeps-edits = Drive 파일이 업데이트되지 않았습니다. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step = 다음 단계: {step}
office-save-next-step-write-denied = 형제 통합 문서를 쓰려면 사본 저장을 사용하거나 소유자에게 편집 권한을 요청하세요.
office-save-next-step-derived-reference = 영향받은 수식이나 참조를 제거하거나 단순화한 후 재시도하세요. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step-link-revoke-failed = 다시 저장하세요. 계속 실패하면 관리자에게 파일 공유 링크를 확인해 달라고 요청하세요.
office-save-next-step-source-conflict = 다시 저장하기 전에 최신 Drive 파일을 다시 불러오거나 사본 저장을 사용하세요. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step-write-failed = 자동 재시도를 기다리거나 연결이 복구되면 다시 저장하세요. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step-storage-unavailable = 연결이 복구되면 재시도하세요. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step-access-denied = 통합 문서 소유자에게 편집 권한을 요청하거나 올바른 계정으로 로그인한 후 재시도하세요.
office-save-next-step-not-found = 재시도하기 전에 통합 문서 목록을 다시 불러오거나 통합 문서를 다시 저장하세요.
office-save-next-step-preview-incomplete = 전체 통합 문서의 로드가 완료될 때까지 기다린 후 다시 저장하세요.
office-save-next-step-resource-limit = 통합 문서 크기, 셀 수 또는 요청 범위를 줄인 후 재시도하세요.
office-save-next-step-server-busy = 몇 초 기다린 후 재시도하세요. 편집 내용은 작업 모델에 남아 있습니다.
office-save-next-step-destination-exists = 다른 대상을 선택하거나 기존 파일을 제거한 후 재시도하세요.
office-save-next-step-destination-mismatch = 저장 상태에서 제안하는 정규 형제 대상 .gbsheet.xlsx를 사용하세요.
office-save-next-step-destination-unsafe = 저장 상태에서 제안하는 정규 형제 대상 .gbsheet.xlsx를 사용하세요.
office-save-next-step-copy-unavailable = 통합 문서를 다시 저장하고 읽기 전용 거부 후 제안되는 사본 작업을 사용하세요.
office-save-next-step-copy-invalid = 사본을 다시 시도하세요. 계속 실패하면 통합 문서를 단순화하거나 지원팀에 문의하세요.
office-save-next-step-worksheet-protected = 소유자 계정에서 보호된 시트 또는 범위를 잠금 해제한 후 재시도하세요.
office-save-next-step-generic = 오류를 확인하고 필요한 경우 최신 버전을 다시 불러온 뒤 재시도하세요. 편집 내용은 작업 모델에 남아 있습니다.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = 릴리스 롤백 스위치로 인해 새 Rust Office 쓰기가 중지되었습니다
office-save-reason-release-config-invalid = Office 릴리스 구성이 잘못되어 새 Rust 쓰기가 안전하게 실패합니다
office-save-reason-release-feature-disabled = 이 작업의 Rust Office 기능 스위치가 활성화되지 않았습니다
office-save-reason-release-tenant-not-opted-in = 이 작업 공간은 새 Rust Office 쓰기에 옵트인되지 않았습니다
office-save-reason-release-shadow-read-only = 섀도 모드는 출력을 읽기 전용으로 비교하므로 변경 사항을 저장할 수 없습니다
office-save-reason-release-capability-unavailable = 이 새 Rust Office 쓰기는 선택한 형식 또는 작업에서 사용할 수 없습니다
office-save-reason-mpp-native-write-disabled = Microsoft Project(.mpp) 네이티브 쓰기가 비활성화되었습니다
office-save-next-step-release-rollback = 편집 내용이 보관되었습니다. 기존 저장 경로를 사용하거나 관리자에게 새 쓰기 재활성화를 요청하세요. 자동으로 재시도되지 않습니다.
office-save-next-step-release-config-invalid = 편집 내용이 보관되었습니다. 관리자에게 릴리스 구성 수정을 요청하세요. 새 쓰기는 사용되지 않았습니다.
office-save-next-step-release-feature-disabled = 편집 내용이 보관되었습니다. 기존 저장 경로를 사용하거나 관리자에게 테스트 작업 공간의 기능 활성화를 요청하세요.
office-save-next-step-release-tenant-not-opted-in = 편집 내용이 보관되었습니다. 기존 저장 경로를 사용하거나 관리자에게 이 테스트 작업 공간의 옵트인을 요청하세요.
office-save-next-step-release-shadow-read-only = 편집 내용이 보관되었습니다. 기존 저장 경로를 사용하세요. 섀도 모드는 쓰지 않습니다.
office-save-next-step-release-capability-unavailable = 편집 내용이 보관되었습니다. 기존 저장 경로를 사용하세요. 거부된 새 쓰기는 자동으로 재시도되지 않습니다.
office-save-next-step-mpp-native-write-disabled = 대신 Microsoft Project XML을 내보내세요. 편집 내용은 보관되었고 .mpp 파일은 작성되지 않았습니다.
office-save-reason-block-patch-invalid = 압축 블록 편집이 저장된 문서 리비전과 일치하지 않습니다
office-save-next-step-block-patch-invalid = 최신 리비전을 다시 불러온 뒤 편집을 다시 시도하세요. 로컬 변경 내용은 편집기에 남아 있습니다.
office-save-reason-timing-change = 애니메이션 및 화면 전환 타이밍이 변경되었습니다
