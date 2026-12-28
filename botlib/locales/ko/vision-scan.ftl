# #4001 — Vision: 작업 ID로 여러 페이지 스캔 다시 열기

vision-scan-heading = 문서 스캔
vision-scan-subtitle = 여러 페이지 스캔을 다시 업로드하지 않고 작업 ID로 다시 엽니다.
vision-scan-choose = 문서 스캔
vision-scan-new = 새 스캔…
vision-scan-new-hint = 파일을 다시 업로드하고 서버에서 새 작업을 시작합니다.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP 또는 TIFF, 최대 32MB. 여러 페이지 스캔은 서버에서 실행됩니다. 파일을 다시 업로드하지 않고 작업 ID로 다시 열 수 있습니다.
vision-scan-reopen-label = 작업 ID로 다시 열기
vision-scan-reopen-placeholder = 작업 ID 붙여넣기
vision-scan-reopen = 다시 열기
vision-scan-retry-status = 상태 다시 확인
vision-scan-recent-heading = 최근 문서 작업
vision-scan-status-queued = 대기 중
vision-scan-status-running = 페이지 스캔 중
vision-scan-status-completed = 스캔 완료
vision-scan-complete-with-failures = 실패한 페이지가 있는 상태로 완료
vision-scan-status-failed = 스캔 실패
vision-scan-status-expired = 더 이상 사용할 수 없음
vision-scan-status-read-failed = 상태를 사용할 수 없음
vision-scan-status-unknown = 기록되지 않음
vision-scan-status-waiting = 작업 대기 중
vision-scan-status-submitting = 전송 중…
vision-scan-status-submit-failed = 전송 실패
vision-scan-status-submit-unknown = 전송 미확인
vision-scan-status-invalid-id = 잘못된 작업 ID
vision-scan-page-status-completed = 텍스트 레이어
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = 실패
vision-scan-output-text = 텍스트
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {total}페이지 중 {reported}페이지
vision-scan-pages-heading = 페이지
vision-scan-page = {page}페이지
vision-scan-page-blocks = 블록 {count}개
vision-scan-failed-pages = 실패한 페이지: {pages}
vision-scan-total-pages = {count}페이지
vision-scan-failed-count = {count}개 실패
vision-scan-no-outputs = 이 작업에 대해 아직 텍스트, Markdown 또는 JSON이 반환되지 않았습니다.
vision-scan-copy = 복사
vision-scan-copied = 클립보드에 복사됨
vision-scan-copy-failed = 출력을 복사할 수 없습니다
vision-scan-job-id = 작업 {id}
vision-scan-untitled = 문서
vision-scan-partial = 일부 페이지가 실패했습니다. 아래 출력은 성공한 페이지에만 해당하며 이 문서는 완전하지 않습니다.
vision-scan-expired = 작업 {id}은(는) 더 이상 사용할 수 없습니다.
vision-scan-expired-hint = 서버는 문서 작업을 메모리에 제한된 수만 보관하며 재시작하거나 대기열이 가득 차면 삭제합니다. 자동으로 다시 처리된 것은 없습니다. 새 스캔을 선택해 문서를 다시 업로드하세요.
vision-scan-read-failed = 작업 상태를 읽을 수 없습니다. 새 전송은 이루어지지 않았습니다.
vision-scan-waiting-hint = 전송이 아직 확인 중입니다. 이 페이지는 파일을 다시 업로드하지 않고 작업 목록을 계속 확인합니다.
vision-scan-submit-unknown-hint = 서버가 작업을 확인하기 전에 네트워크가 끊겼습니다. 작업이 아직 실행 중일 수 있습니다. 상태 다시 확인은 다시 업로드하지 않고 최근 작업을 확인합니다.
vision-scan-recent-failed = 최근 문서 작업을 불러올 수 없습니다.
vision-scan-empty = 기록된 문서 스캔이 없습니다.
vision-scan-file-type = PDF 또는 이미지(PNG, JPEG, GIF, WEBP, TIFF)를 선택하세요.
vision-scan-file-size = 파일이 너무 큽니다(최대 32MB).
vision-scan-file-read-failed = 파일을 읽을 수 없습니다.
vision-scan-reading = 파일 읽는 중…
vision-scan-invalid-id = 잘못된 작업 ID

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = 이 모드의 인식은 아직 이 서버에서 사용할 수 없습니다. 이미지를 업로드하여 검증 가능한 증거와 명시적인 미지원 결과를 기록하세요.
vision-analysis-sign-in = 이미지를 분석하려면 로그인하세요.
vision-analysis-forbidden = 이미지를 분석할 권한이 없습니다.
vision-analysis-invalid-image = 서버가 이 파일을 지원되는 이미지로 읽을 수 없습니다.
vision-analysis-rate-limited = 요청이 너무 많습니다. 잠시 후 다시 시도하세요.
vision-history-sign-in = 분석 기록을 보려면 로그인하세요.
vision-history-forbidden = 이 분석 기록을 볼 권한이 없습니다.
vision-review-sign-in = 이 분석을 다시 열려면 로그인하세요.
vision-review-forbidden = 이 분석을 다시 열 권한이 없습니다.
vision-review-not-found = 이 분석 실행은 더 이상 사용할 수 없습니다.
vision-review-load-failed = 이 분석을 다시 열 수 없습니다. 연결을 확인하고 다시 시도하세요.

# Barcode list labels (#4788)
vision-barcode-list-label = 감지된 코드
vision-barcode-empty = 이미지에서 바코드를 찾을 수 없습니다
