# =============================================================================
# General Bots — ko — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = 드라이브
drive-upload = 업로드
drive-new-folder = 새 폴더
drive-empty = 아직 파일이 없습니다. 뭔가를 업로드하세요!
drive-search = 파일 검색...
drive-sort-name = 이름
drive-sort-date = 날짜
drive-sort-size = 크기
drive-sort-type = 유형
drive-view-grid = 그리드 보기
drive-view-list = 목록 보기
drive-selected = { $count ->
       *[other] { $count }개 항목 선택됨
    }
drive-file-size = { $size ->
       [bytes] { $value } B
       [kb] { $value } KB
       [mb] { $value } MB
       [gb] { $value } GB
      *[other] { $value } 바이트
    }
drive-drop-files = 업로드할 파일을 여기에 드롭하세요.

# Drive translations
drive-my-drive = 내 드라이브
drive-shared = 나와 공유됨
drive-recent = 최근
drive-starred = 별표 표시됨
drive-trash = 휴지통
drive-loading-storage = 저장공간 로드 중...
drive-storage-used = { $total } 중 { $used } 사용됨
drive-empty-folder = 이 폴더는 비어 있습니다.

# Drive → Use in chat (#2568)
drive-use-in-chat = 대화에서 사용
drive-use-in-chat-preparing = %n 준비 중…
drive-use-in-chat-attached = 대화에 첨부했습니다: %n
drive-use-in-chat-failed = 파일을 대화에 첨부하지 못했습니다.
drive-use-in-chat-timeout = 파일을 첨부하려면 대화를 여세요.
# 공유 수신(PWA 공유 대상)
drive-share-intake-title = 공유 파일을 Drive에 저장
drive-share-intake-intro = 아래 공유 항목을 확인한 후 Drive에 저장하세요. 저장 전에 로그인해야 할 수 있습니다.
drive-share-intake-heading = 공유 항목
drive-share-intake-loading = 공유 항목을 불러오는 중…
drive-share-intake-auth-hint = 저장에 실패하면 General Bots에 로그인한 뒤 다시 시도하세요. 공유 파일은 저장하거나 삭제할 때까지 이 브라우저에 임시로 저장됩니다.
drive-share-intake-save = Drive에 저장
drive-share-intake-open-drive = Drive 열기
drive-share-intake-no-shared = 공유된 파일을 찾을 수 없습니다. Drive를 열어 수동으로 업로드할 수 있습니다.
drive-share-intake-no-files = 공유된 파일이 없습니다.
drive-share-intake-text-shown = 위에 공유된 텍스트/링크가 표시됩니다.
drive-share-intake-unavailable = 사용할 수 없음
drive-share-intake-read-error = 공유 항목을 읽을 수 없습니다.
drive-share-intake-read-failed = 공유 파일을 읽을 수 없습니다. Drive를 열어 수동으로 업로드하세요.
drive-share-intake-sign-in-required = 파일을 Drive에 저장하려면 로그인이 필요합니다.
drive-share-intake-uploading = 업로드 중
drive-share-intake-saved = 파일을 Drive에 저장했습니다.
drive-share-intake-saved-partial = 일부 파일을 저장하지 못했습니다. 다시 시도할 수 있습니다.

# semantic i18n key (#2542)
drive-my-files = 내 파일
drive-root-tab = 루트

# semantic i18n key (#2542)
drive-loading-files = 파일 불러오는 중...

# semantic i18n key (#2542)
drive-drop-hint = 여기에 파일이나 폴더를 끌어다 놓아 업로드하세요

# semantic i18n key (#2542)
drive-search-all-placeholder = 모든 파일 검색…
drive-search-all-aria-label = 이름과 내용으로 모든 파일 검색

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = 별표한 파일이 없습니다
drive-starred-empty-desc = 파일에 별표를 하거나 ⋮ 메뉴를 사용하면 한 번의 클릭으로 열 수 있습니다.
drive-shared-empty-title = 공유된 파일이 없습니다
drive-shared-empty-desc = 공유받은 파일이 여기에 표시됩니다. 내 파일을 공유해 검토를 시작하세요.
drive-list-error-title = 이 목록을 불러오지 못했습니다
drive-list-error-desc = Drive가 제시간에 응답하지 않았습니다. 연결을 확인한 후 다시 시도하세요.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = 업로드가 { $path }(으)로 계속됩니다. 폴더를 바꿔도 대상 위치는 변경되지 않습니다.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = 수신자 이메일
drive-permission = 권한
drive-shared-with = { $recipient } 님과 { $role } 권한으로 공유했습니다.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = 편집 가능
drive-can-view = 보기 가능

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Drive에서 첨부
drive-picker-title = Drive에서 첨부
drive-picker-search = 이 폴더 검색
drive-picker-loading = 불러오는 중…
drive-picker-empty = 이 폴더는 비어 있습니다.
drive-picker-no-match = 검색과 일치하는 파일이 없습니다.
drive-picker-list-error = Drive 목록을 불러오지 못했습니다
drive-picker-attaching = 첨부 중
drive-picker-attach-error = 첨부할 수 없습니다
drive-picker-folder = 폴더
drive-picker-too-big = 파일이 너무 큽니다(파일당 50MB 제한)
drive-picker-no-target = 메시지 입력란을 사용할 수 없습니다.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = 버전 기록을 불러오지 못했습니다.
drive-versions-restore-failed = 이 버전을 복원하지 못했습니다.
drive-version-restored = 버전이 복원되었습니다
drive-link-copied = 링크를 클립보드에 복사했습니다
drive-copy-failed = 링크를 클립보드에 복사하지 못했습니다.
drive-link-failed = 공유 링크를 만들지 못했습니다.
drive-share-link-title = 공유 링크

# #3730 — next bounded page of immediate children
drive-load-more = 더 불러오기

# #3718 — derived Office artifact classification
artifact-classification-downgrade = 라벨이 표시됩니다. 전체 워터마크는 미리보기와 내보내기에 적용됩니다.
artifact-classification-missing = 원본 문서에 분류가 없습니다. 미리보기를 사용할 수 없습니다.
artifact-classification-expired = 이 호스팅 미리보기가 만료되었습니다. 새 미리보기를 위해 원본 문서를 다시 여세요.
artifact-classification-level-public = 공개
artifact-classification-level-internal = 내부
artifact-classification-level-confidential = 기밀
artifact-classification-level-restricted = 제한
artifact-classification-unknown = 원본 분류를 인식할 수 없습니다. 아티팩트가 생성되지 않았습니다.
artifact-classification-view-denied = 이 문서를 볼 권한이 없습니다.
artifact-classification-expiry-missing = 임시 내보내기는 생성 전에 만료 정책이 필요합니다.
artifact-classification-label-missing = 원본 분류 라벨이 없습니다. 아티팩트가 생성되지 않았습니다.
artifact-classification-label-missing-alt = 문서 소유자에게 분류 라벨을 설정하도록 요청한 후 다시 시도하세요.
artifact-classification-search-excerpt = 검색 발췌는 필수 라벨과 워터마크를 제거합니다.
artifact-classification-search-excerpt-alt = 발췌를 인덱싱하는 대신 라벨이 있는 미리보기를 여세요.
artifact-classification-reshare-policy = 원본 정책은 이 파생물의 재공유를 허용하지 않습니다.
artifact-classification-reshare-audience = 원본 정책에 이 파생물의 승인된 대상이 기록되어 있지 않습니다.
artifact-classification-print-denied = 인쇄는 보기 또는 내보내기와 별개의 권한입니다.
artifact-classification-download-denied = 영구 사본에는 명시적 다운로드 권한이 필요합니다.
artifact-classification-export-denied = 내보내기는 보기, 인쇄 또는 재공유와 별개의 권한입니다.
artifact-classification-export-policy = 원본 분류 정책이 내보내기를 승인하지 않습니다.
artifact-classification-export-policy-alt = 문서 소유자에게 내보내기 승인 사본을 요청하세요.
