db-generated = 생성됨
db-null = NULL
db-explain-type = 이 필드 유형 설명
db-field = 필드
db-type = 유형
db-before = 변경 전
db-new-value = 새 값
db-stale-row = 이 행은 연 이후 변경되었습니다. 현재 값은 변경 전에 표시되며 편집 내용은 검토를 위해 유지됩니다.
db-save-failed = 행을 저장하지 못했습니다:
db-nullable = NULL 허용
db-new-row-hint = 기본 키와 생성 열은 데이터베이스가 채웁니다.
db-select-field = 먼저 필드를 선택하세요.
db-explain-type-hint = 테이블, 열, 유형만 공유됩니다. 쿼리, 행 내용, 키는 절대 전송되지 않습니다.

db-context-none = 선택된 필드가 없습니다
db-context-line = 데이터베이스 필드 {table}.{column} · 유형 {type} · {nullability}
db-chat-field-q = 이 필드 유형과 허용되는 값의 종류를 설명하세요.
db-discard-changes = 이 행의 저장되지 않은 변경 사항을 버리시겠습니까?
db-discard-title = 저장되지 않은 변경 사항

db-required-field = {column}은(는) 필수입니다.
db-invalid-number = {column}은(는) 숫자여야 합니다.
db-invalid-integer = {column}은(는) 정수여야 합니다.
db-invalid-json = {column}은(는) 유효한 JSON이어야 합니다.
db-row-missing = 이 행은 더 이상 존재하지 않습니다. 테이블을 새로 고친 후 다시 시도하세요.

# CI i18n remediation
database-import-preparing = Preparing {file} for {table}…
database-import-canceled = Import canceled: {accepted} accepted, {pending} pending in {table}.
database-import-retry = Retry remaining
database-import-validation-stopped = Import validation stopped before writing: {error}
database-import-csv-read-failed = Could not read the CSV file.
database-import-start = Import
database-import-done = Imported
database-import-summary = Import {file} into {table}: {accepted} accepted, {failed} failed, {pending} pending
database-import-failed = Import failed
database-import-done-rows = Imported {count} rows into {table}.

db-composite-key-unsupported = 이 테이블에는 복합 기본 키가 있습니다. 편집기에서 한 행을 안전하게 식별할 수 없으므로 행은 읽기 전용입니다.
