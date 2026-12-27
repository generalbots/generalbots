timeclock-overtime-request = 초과 근무 신청
timeclock-reason = 사유
timeclock-employee = 직원
timeclock-requested = 초과 근무 신청이 전송되었습니다.
timeclock-send-failed = 신청을 보낼 수 없습니다.
timeclock-network-error = 네트워크 오류입니다. 다시 시도해 주세요.
timeclock-refresh = 새로 고침
timeclock-team = 팀
timeclock-reports = 보고서
timeclock-timezone = 시간대
timeclock-service-unavailable = 서비스를 사용할 수 없습니다
timeclock-title = 전자 근태 기록기
timeclock-tab-records = 기록
timeclock-tab-overtime = 초과 근무
timeclock-tab-justifications = 사유
timeclock-tab-schedule = 근무 일정
timeclock-tab-holidays = 공휴일
timeclock-tab-audit = 감사
timeclock-date = 날짜
timeclock-hours = 시간
timeclock-loading-panel = 대시보드를 불러오는 중…

# semantic i18n key (#2542)
timeclock-employee-placeholder = 직원 UUID
timeclock-employee-selection-invalid = 직원을 선택하거나 유효한 직원 ID를 입력하세요.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = 아직 기록이 없습니다
timeclock-state-empty-desc = 출근을 기록하면 이 대시보드에 하루 근무, 초과 근무, 승인이 표시됩니다.

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = 다음 출퇴근 기록
timeclock-punch-in = 출근 기록
timeclock-punch-out = 퇴근 기록
timeclock-break-start = 휴게 시작
timeclock-break-end = 휴게 종료
timeclock-worked-today = 오늘 근무 시간
timeclock-break-today = 오늘 휴게 시간
timeclock-day-state = 오늘 상태
timeclock-day-open = 근무 중
timeclock-day-closed = 퇴근 완료
timeclock-timeline-title = 하루 타임라인
timeclock-timeline-empty = 오늘 기록이 아직 없습니다.
timeclock-select-employee = 다음 기록을 보려면 직원을 선택하세요.
timeclock-overtime-close-pending = 초과 근무 신청은 아직 전송 중입니다. 닫기는 양식만 숨겼습니다.
timeclock-overtime-sent-for = {employee}의 {date} 초과 근무 신청이 전송되었습니다.
timeclock-overtime-refused-for = {employee}의 {date} 초과 근무 신청이 거부되었습니다.
timeclock-overtime-unconfirmed-for = {employee}의 {date} 전송을 확인할 수 없습니다. 초과 근무를 확인하세요.

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = 초과 근무 요청을 보내는 중입니다. 이 대화상자를 닫아도 전송은 계속 보류됩니다.
timeclock-overtime-unconfirmed = 전송을 확인할 수 없습니다. 다시 보내기 전에 초과 근무를 확인하세요.

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = 근태 기록 구역
timeclock-report-generate = 보고서 생성
timeclock-report-sending = 보고서 생성 중…
timeclock-report-generated = {period} 보고서가 생성되었습니다.
timeclock-report-failed = 보고서를 생성할 수 없습니다: {error}
timeclock-records-empty = 이 기간의 기록이 없습니다.
timeclock-overtime-empty = 요청된 초과 근무가 없습니다.
timeclock-reports-empty = 아직 생성된 보고서가 없습니다.
timeclock-approve = 승인
timeclock-col-status = 상태
timeclock-col-actions = 작업
timeclock-col-period = 기간
timeclock-col-total-hours = 총 시간
timeclock-col-overtime-hours = 초과 근무 시간
timeclock-col-employees = 직원
timeclock-col-generated-at = 생성 시각
timeclock-records-count = 기록 {count}건
timeclock-status-open = 진행 중
timeclock-status-complete = 완료
timeclock-status-pending = 대기 중
timeclock-status-approved = 승인됨
timeclock-status-rejected = 반려됨
timeclock-clock-in-recorded = 출근이 기록되었습니다
timeclock-clock-out-recorded = 퇴근이 기록되었습니다
timeclock-break-start-recorded = 휴식 시작이 기록되었습니다
timeclock-break-end-recorded = 휴식 종료가 기록되었습니다
timeclock-punch-failed = 기록 실패: {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = 작업 배정
timeclock-allocation-sign-in = 작업 시간을 기록하려면 로그인하세요.
timeclock-allocation-cross-branch = 이 직원 또는 작업은 현재 작업 공간에서 사용할 수 없습니다.
timeclock-allocation-unlinked = 이 직원에 대해 계정이 확인되지 않았습니다. 출석은 계속 사용할 수 있지만 작업 시간은 적립할 수 없습니다.
timeclock-allocation-ambiguous = 여러 직원 기록이 계정과 일치합니다. 출석은 계속 사용할 수 있지만 작업 시간을 배정하기 전에 관리자에게 연결을 해제하도록 요청하세요.
timeclock-allocation-delegated = 이 직원의 기록은 남길 수 있지만 작업 시간은 직원 본인 계정에 남습니다.
timeclock-allocation-open = 근무 중(임시)
timeclock-allocation-break = 휴식(근무 시간에 포함되지 않음)
timeclock-allocation-confirmed = 확인됨
timeclock-allocation-unassigned = 미배정
timeclock-allocation-pending = 다운스트림 업데이트 대기 중입니다. 조정을 다시 시도하세요.
timeclock-allocation-retry = 조정 다시 시도
timeclock-allocation-switch = 작업 전환
timeclock-allocation-resume = 작업 재개
timeclock-allocation-none = 선택한 작업이 없습니다. 작업을 선택할 때까지 시간은 미배정으로 유지됩니다.
timeclock-allocation-error = 작업 시간을 업데이트하지 못했습니다. 다시 시도하세요.
timeclock-allocation-stale = 다른 창에서 이 근무일이 변경되었습니다. 새로 고친 후 다시 시도하세요.
timeclock-allocation-on-break = 휴식 중입니다. 휴식 후 다시 시작할 작업을 선택하세요.
timeclock-allocation-not-clocked-in = 작업 시간을 기록하려면 출근을 기록하세요.
timeclock-allocation-task-unavailable = 이 작업은 더 이상 사용할 수 없습니다. 다른 작업을 선택하세요. 현재 작업은 중지할 수 있습니다.
timeclock-allocation-conflict = 이 작업 업데이트가 이전 요청과 충돌합니다. 새로 고친 후 다시 시도하세요.
timeclock-allocation-choose-task = 작업 선택…
timeclock-allocation-start = 작업 시작
timeclock-allocation-stop = 작업 중지
timeclock-allocation-assigned = 오늘 배정
timeclock-allocation-worked = 오늘 근무
timeclock-allocation-running = 실행 중인 작업
timeclock-allocation-open-task = 작업 열기
timeclock-allocation-task = 작업
timeclock-allocation-minutes = 분
timeclock-allocation-state = 상태
timeclock-allocation-refresh = 새로 고침
timeclock-allocation-saving = 작업 시간 저장 중…
timeclock-allocation-unconfirmed = 전달을 확인할 수 없습니다. 같은 업데이트를 다시 시도하세요.
timeclock-allocation-reconciled = 작업 시간이 조정되었습니다.
