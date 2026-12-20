//! Civil-date and America/New_York timestamp helpers for the offline Plan
//! calendar/Gantt regressions (#3992, #3994). The JavaScript tests freeze the
//! clock and rely on local DST transitions; this module reproduces that
//! calendar arithmetic without external crates.

pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CivilDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl CivilDate {
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        Self { year, month, day }
    }

    pub fn day_number(self) -> i64 {
        let y = self.year as i64 - if self.month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = self.month as i64 + if self.month > 2 { -3 } else { 9 };
        let doy = (153 * mp + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    pub fn from_day_number(days: i64) -> Self {
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = mp + if mp < 10 { 3 } else { -9 };
        let year = y + if m <= 2 { 1 } else { 0 };
        Self::new(year as i32, m as u32, d as u32)
    }

    pub fn add_days(self, count: i64) -> Self {
        Self::from_day_number(self.day_number() + count)
    }

    pub fn weekday(self) -> i64 {
        (self.day_number() + 4).rem_euclid(7)
    }

    pub fn date_input(self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    pub fn civil_string(self) -> String {
        self.date_input()
    }

    pub fn slash_day_month(self) -> String {
        format!("{}/{}", self.day, self.month)
    }

    pub fn weekday_narrow(self) -> &'static str {
        match self.weekday() {
            0 => "S",
            1 => "M",
            2 => "T",
            3 => "W",
            4 => "T",
            5 => "F",
            _ => "S",
        }
    }
}

fn first_sunday(year: i32, month: u32) -> CivilDate {
    let mut day = 1;
    while CivilDate::new(year, month, day).weekday() != 0 {
        day += 1;
    }
    CivilDate::new(year, month, day)
}

fn ny_offset_hours(date: CivilDate) -> i64 {
    let start = first_sunday(date.year, 3).add_days(7).day_number();
    let end = first_sunday(date.year, 11).day_number();
    let day = date.day_number();
    if day >= start && day < end { -4 } else { -5 }
}

pub fn ny_timestamp_ms(date: CivilDate, hour: i64, minute: i64) -> i64 {
    let offset = ny_offset_hours(date);
    let local = date.day_number() * DAY_MS + hour * HOUR_MS + minute * 60_000;
    local - offset * HOUR_MS
}

pub fn ny_local_parts(ms: i64) -> (CivilDate, i64, i64) {
    let utc_day = ms.div_euclid(DAY_MS);
    let approx = CivilDate::from_day_number(utc_day);
    let offset = ny_offset_hours(approx);
    let local_ms = ms + offset * HOUR_MS;
    let local_day = local_ms.div_euclid(DAY_MS);
    let rem = local_ms.rem_euclid(DAY_MS);
    (
        CivilDate::from_day_number(local_day),
        rem / HOUR_MS,
        (rem % HOUR_MS) / 60_000,
    )
}

pub fn ny_civil_date(ms: i64) -> CivilDate {
    ny_local_parts(ms).0
}

pub fn ny_civil_string(ms: i64) -> String {
    ny_civil_date(ms).civil_string()
}

pub fn ny_local_hour(ms: i64) -> i64 {
    ny_local_parts(ms).1
}

pub fn ny_start_of_day(ms: i64) -> i64 {
    let date = ny_civil_date(ms);
    ny_timestamp_ms(date, 0, 0)
}

pub fn ny_add_days(ms: i64, count: i64) -> i64 {
    let (date, hour, minute) = ny_local_parts(ms);
    ny_timestamp_ms(date.add_days(count), hour, minute)
}

pub fn ny_days_between(a: i64, b: i64) -> i64 {
    ny_civil_date(b).day_number() - ny_civil_date(a).day_number()
}
