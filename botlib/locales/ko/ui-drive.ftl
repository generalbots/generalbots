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

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = 메타데이터
drive-format-open = 열기
drive-format-open-new-tab = 새 탭에서 열기
drive-format-retry = 메타데이터 다시 시도
drive-format-unknown-format = 등록되지 않은 형식
drive-format-spoofed = 확장자가 파일 내용과 일치하지 않습니다.
drive-format-encrypted-title = 암호화된 파일
drive-format-encrypted-detail = 이 파일은 암호화되었거나 비밀번호로 보호되어 있습니다. 내용 미리 보기를 사용할 수 없습니다.
drive-format-truncated-title = 파일이 잘렸습니다
drive-format-truncated = 파일이 잘렸거나 손상되었습니다. 메타데이터가 부분적입니다.
drive-format-corrupt-title = 파일이 손상되었을 수 있습니다
drive-format-corrupt = 파일이 손상된 것으로 보입니다. 메타데이터가 불완전할 수 있습니다.
drive-format-empty-detail = 이 파일에는 미리 볼 내용이 없습니다.
drive-format-no-preview-title = 이 형식은 미리 보기를 사용할 수 없습니다
drive-format-no-preview-detail = 이 파일 형식은 등록되어 있지만 브라우저에서 내용을 표시할 수 없습니다. 다운로드하거나 전용 앱으로 여세요.
drive-format-uncatalogued-title = 등록되지 않은 형식
drive-format-uncatalogued-detail = 이 형식은 Drive 형식 레지스트리에 없습니다. 일반 파일 정보를 표시합니다.
drive-format-partial-detail = 메타데이터 제한 범위 내에서 일부 메타데이터를 읽지 못했습니다.
drive-format-metadata-failed = 메타데이터를 읽을 수 없습니다. 일반 정보를 표시합니다. 다시 시도하거나 파일을 다운로드하세요.
drive-format-archive-title = 아카이브 메타데이터
drive-format-archive-no-listing = 이 아카이브 형식은 목록을 사용할 수 없습니다. 대신 메타데이터를 표시합니다.
drive-format-archive-contents = 아카이브 내용
drive-format-entries-label = 항목
drive-format-archive-name = 이름
drive-format-archive-size = 크기
drive-format-archive-compressed = 압축됨
drive-format-archive-modified = 수정됨
drive-preview-reading = 파일 읽는 중...
drive-preview-reading-metadata = 파일 메타데이터 읽는 중...
drive-format-status-ok = OK
drive-format-status-partial = 부분
drive-format-status-encrypted = 암호화됨
drive-format-status-truncated = 잘림
drive-format-status-corrupt = 손상됨
drive-format-status-empty = 비어 있음
drive-format-status-not-catalogued = 등록되지 않음
drive-format-status-failed = 메타데이터 오류
drive-format-category-archive = 아카이브
drive-format-category-document = 문서
drive-format-category-spreadsheet = 스프레드시트
drive-format-category-presentation = 프레젠테이션
drive-format-category-image = 이미지
drive-format-category-audio = 오디오
drive-format-category-video = 비디오
drive-format-category-code = 코드
drive-format-category-data = 데이터
drive-format-category-config = 구성
drive-format-category-font = 글꼴
drive-format-category-email = 이메일
drive-format-category-calendar = 캘린더
drive-format-category-contact = 연락처
drive-format-category-disk-image = 디스크 이미지
drive-format-category-installer = 설치 프로그램
drive-format-category-executable = 실행 파일
drive-format-category-database = 데이터베이스
drive-format-category-3d = 3D 모델
drive-format-category-cad = CAD
drive-format-category-text = 텍스트
drive-format-category-unknown = 알 수 없음
drive-format-fact-format = 형식
drive-format-fact-category = 범주
drive-format-fact-mime = MIME 형식
drive-format-fact-extension = 확장자
drive-format-fact-size = 크기
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = 감지
drive-format-fact-confidence = 신뢰도
drive-format-fact-spoofed = 확장자 불일치
drive-format-fact-entry-count = 항목
drive-format-fact-total-uncompressed = 압축 해제 크기
drive-format-fact-total-compressed = 압축 크기
drive-format-fact-ratio = 압축률
drive-format-fact-encrypted = 암호화됨
drive-format-fact-original-name = 원래 이름
drive-format-fact-top-level-names = 최상위 항목
drive-format-fact-dimensions = 크기
drive-format-fact-color-space = 색 공간
drive-format-fact-depth = 비트 심도
drive-format-fact-animated = 애니메이션
drive-format-fact-pages = 페이지
drive-format-fact-sheets = 시트
drive-format-fact-slides = 슬라이드
drive-format-fact-title = 제목
drive-format-fact-author = 작성자
drive-format-fact-duration = 길이
drive-format-fact-codec = 코덱
drive-format-fact-sample-rate = 샘플링 속도
drive-format-fact-channels = 채널
drive-format-fact-encoding = 인코딩
drive-format-fact-line-count = 줄 수
drive-format-fact-valid = 유효
drive-format-fact-format-version = 형식 버전
drive-format-fact-tables = 테이블
drive-format-fact-family = 패밀리
drive-format-fact-style = 스타일
drive-format-fact-architecture = 아키텍처
drive-format-fact-bits = 비트
drive-format-fact-page-size = 페이지 크기
drive-format-fact-triangles = 삼각형
drive-format-fact-vertices = 정점
drive-format-fact-subject = 제목
drive-format-fact-from = 보낸 사람
drive-format-fact-date = 날짜
drive-format-fact-modified = 수정됨
drive-format-preview-of = { $name } 미리 보기
drive-format-fact-blocks = 블록
drive-format-fact-stream-check = 무결성 검사
drive-format-fact-compression-level = 압축 수준
drive-format-fact-container = 컨테이너
drive-format-fact-volume-id = 볼륨 ID
drive-format-fact-system-id = 시스템 ID
drive-format-fact-volume-set-id = 볼륨 세트 ID
drive-format-fact-publisher = 게시자
drive-format-fact-preparer = 데이터 준비자
drive-format-fact-application = 응용 프로그램
drive-format-fact-block-count = 블록 수
drive-format-fact-block-size = 블록 크기
drive-format-fact-volume-set-size = 볼륨 세트 크기
drive-format-fact-volume-sequence = 볼륨 순서
drive-format-method-magic = 매직 바이트
drive-format-method-text-extension = 텍스트 + 확장자
drive-format-method-sniff = 내용 스니핑
drive-format-method-text = 텍스트 내용
drive-format-method-extension = 확장자만
drive-format-method-none = 없음
drive-format-confidence-high = 높음
drive-format-confidence-medium = 보통
drive-format-confidence-low = 낮음
drive-format-value-yes = 예
drive-format-value-no = 아니요

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = 별표에 추가
drive-archive-compress-prompt = 압축 파일 이름:
drive-archive-compressed = { $name } 생성됨
drive-archive-compressed-col = 압축됨
drive-archive-downloaded = 압축 파일 다운로드됨
drive-archive-empty = 이 압축 파일은 비어 있습니다.
drive-archive-loading = 압축 파일 불러오는 중...
drive-archive-name-col = 이름
drive-archive-preview-unavailable = 이 위치에서는 압축 파일 미리보기를 사용할 수 없습니다.
drive-archive-size-col = 크기
drive-archive-truncated = 처음 { $count }개 항목을 표시합니다.
drive-archive-unreadable = 이 압축 파일을 읽을 수 없습니다.
drive-ask-ai-action = AI에게 묻기
drive-back-to-files = 파일로 돌아가기
drive-building-archive = 압축 파일 만드는 중...
drive-building-archive-for = { $name }의 압축 파일 만드는 중...
drive-cached-offline = 캐시된 파일 표시 중(오프라인)
drive-clipboard-copied = { $count }개 항목 복사됨
drive-clipboard-cut = { $count }개 항목 잘림
drive-clipboard-moved = { $count }개 항목 이동됨
drive-clipboard-paste-failed = { $count }개 항목 실패, 재시도를 위해 유지됨
drive-comments-action = 댓글
drive-confirm-title = 확인
drive-copied-to-clipboard = 클립보드에 복사됨
drive-copy-path = 경로 복사
drive-copy-path-failed = 경로 복사 실패: { $error }
drive-create-link = 링크 만들기
drive-cut = 잘라내기
drive-cut-to-clipboard = 클립보드에 잘라내기됨
drive-delete-failed = 삭제 실패: { $error }
drive-downloaded-name = { $name } 다운로드됨
drive-duplicate-failed = 복제 실패: { $error }
drive-duplicated-as = "{ $name }"(으)로 복제됨
drive-empty-folder-desc = 파일을 업로드하거나 새 폴더를 만들어 시작하세요.
drive-empty-trash = 휴지통 비우기
drive-empty-trash-failed = 휴지통 비우기 실패: { $error }
drive-export-failed = 내보내기 실패: { $errors }
drive-folder-created = 폴더 "{ $name }" 생성됨
drive-item-restored = 항목 복원됨
drive-link-revoked = 링크 취소됨
drive-moved-to-trash = 휴지통으로 이동됨
drive-new-folder-prompt = 폴더 이름 입력:
drive-open = 열기
drive-open-failed = 파일을 열지 못했습니다
drive-open-folder = 폴더 열기
drive-paste-into-folder = 폴더에 붙여넣기
drive-path-copied = 경로 복사됨
drive-preview-action = 미리보기
drive-recent-empty-desc = 열거나 업로드한 파일이 모든 Drive 위치에서 여기에 표시됩니다.
drive-remove-starred = 별표에서 제거
drive-rename-failed = 이름 변경 실패: { $error }
drive-rename-prompt = 새 이름 입력:
drive-renamed-to = "{ $name }"(으)로 이름 변경됨
drive-restore-failed = 복원 실패: { $error }
drive-revoke = 취소
drive-revoke-failed = 취소 실패: { $error }
drive-root-requires-org = 루트 탭에는 조직 버킷(.gborg)이 필요합니다
drive-search-found = 결과 { $count }개 찾음
drive-search-hint = 검색은 파일 이름과 텍스트, PDF, DOCX, XLSX 파일 내부 텍스트를 포함합니다.
drive-search-no-matches = "{ $query }"에 대한 일치 항목 없음
drive-select-download-first = 다운로드할 파일 또는 폴더를 선택하세요
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = 링크 만료
drive-share-expiry-1 = 1일 후
drive-share-expiry-30 = 30일 후
drive-share-expiry-7 = 7일 후
drive-share-expiry-never = 만료 없음(권장하지 않음)
drive-share-failed-generic = 폴더를 공유하지 못했습니다.
drive-share-folder = 폴더 공유
drive-share-folder-title = 폴더 "{ $name }" 공유
drive-share-link-action = 링크 공유
drive-share-modal-title = "{ $name }" 공유
drive-share-optional-message = 선택 메시지
drive-share-reach-host = { $host }에 연결할 수 있는 사람은 누구나 이 링크를 열 수 있습니다.
drive-share-reach-local = 이 컴퓨터에서만 이 링크를 열 수 있습니다.
drive-share-recipient-placeholder = 이메일 또는 사용자 이름
drive-share-send-email-heading = 이메일로 링크 보내기
drive-share-send-link = 링크 보내기
drive-share-with-person = 사용자와 공유
drive-shared-actions-heading = 작업
drive-shared-owner-heading = 소유자
drive-shared-path-heading = 경로
drive-shared-permissions-heading = 권한
drive-sharing = 공유 중…
drive-star-action = 별표
drive-star-added = 별표에 추가됨
drive-star-failed = 별표 변경 실패: { $error }
drive-star-removed = 별표에서 제거됨
drive-storage-available = { $size } 사용 가능
drive-storage-of = { $total } 중 { $used }
drive-trash-confirm-file = "{ $name }"을(를) 휴지통으로 이동할까요? 30일 동안 복원할 수 있습니다.
drive-trash-confirm-many = { $count }개 항목을 휴지통으로 이동할까요? 30일 동안 복원할 수 있습니다.
drive-trash-days-left = { $count }일 남음
drive-trash-deleted = { $date } 삭제됨
drive-trash-emptied = 휴지통 비움
drive-trash-folder-tag = (폴더)
drive-trash-moved-summary = { $total }개 중 { $moved }개 항목을 휴지통으로 이동함
drive-trash-purge-due = 영구 삭제 예정
drive-unstar-action = 별표 해제
drive-upload-failed-for = { $name } 업로드 실패: { $error }
drive-uploaded-name = { $name } 업로드됨
drive-uploading-pasted = 붙여넣은 파일 { $count }개 업로드 중...

# #4740 — localized Drive error states
drive-error-generic = 문제가 발생했습니다. 다시 시도하세요.
drive-error-network = 서버에 연결할 수 없습니다. 연결을 확인하세요.
drive-error-unauthorized = 이 항목에 접근하려면 로그인해야 합니다.
drive-error-forbidden = 이 작업을 수행할 권한이 없습니다.
drive-error-not-found = 파일 또는 폴더를 찾을 수 없습니다.
drive-error-unavailable = 서버가 일시적으로 사용 중입니다. 잠시 후 다시 시도하세요.
drive-error-server = 서버에 문제가 발생했습니다.
