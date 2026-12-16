use crate::support::parse_day;
use std::collections::HashSet;

#[derive(Clone)]
pub struct Calendar {
    pub working_days: Vec<u32>,
    pub holidays: HashSet<i64>,
}

fn parse_weekday(entry: &str) -> Option<u32> {
    let key = entry.trim().to_lowercase();
    match key.as_str() {
        "sun" | "sunday" => Some(0),
        "mon" | "monday" => Some(1),
        "tue" | "tues" | "tuesday" => Some(2),
        "wed" | "wednesday" => Some(3),
        "thu" | "thur" | "thurs" | "thursday" => Some(4),
        "fri" | "friday" => Some(5),
        "sat" | "saturday" => Some(6),
        "0" => Some(0),
        "1" => Some(1),
        "2" => Some(2),
        "3" => Some(3),
        "4" => Some(4),
        "5" => Some(5),
        "6" => Some(6),
        "7" => Some(0),
        _ => None,
    }
}

pub fn weekday_of(day: i64) -> u32 {
    (day + 4).rem_euclid(7) as u32
}

impl Calendar {
    pub fn new(working_days: Option<&[String]>, holidays: &[String]) -> Self {
        let mut days = Vec::new();
        match working_days {
            Some(list) => {
                for entry in list {
                    if let Some(day) = parse_weekday(entry) {
                        if !days.contains(&day) {
                            days.push(day);
                        }
                    }
                }
                if days.is_empty() {
                    days = vec![0, 1, 2, 3, 4, 5, 6];
                }
            }
            None => days = vec![1, 2, 3, 4, 5],
        }
        days.sort_unstable();
        let mut holiday_days = HashSet::new();
        for entry in holidays {
            if let Some(day) = parse_day(entry) {
                holiday_days.insert(day);
            }
        }
        Self {
            working_days: days,
            holidays: holiday_days,
        }
    }

    pub fn is_working(&self, day: i64) -> bool {
        self.working_days.contains(&weekday_of(day)) && !self.holidays.contains(&day)
    }

    pub fn next_working(&self, day: i64) -> i64 {
        let mut cursor = day;
        let mut guard = 0;
        while !self.is_working(cursor) && guard < 7320 {
            cursor += 1;
            guard += 1;
        }
        cursor
    }

    pub fn prev_working(&self, day: i64) -> i64 {
        let mut cursor = day;
        let mut guard = 0;
        while !self.is_working(cursor) && guard < 7320 {
            cursor -= 1;
            guard += 1;
        }
        cursor
    }

    pub fn shift(&self, day: i64, delta: i64) -> i64 {
        let step = if delta >= 0 { 1 } else { -1 };
        let mut cursor = if self.is_working(day) {
            day
        } else if step > 0 {
            self.next_working(day)
        } else {
            self.prev_working(day)
        };
        let mut remaining = delta.abs();
        let mut guard = 0;
        while remaining > 0 && guard < 7320 {
            cursor += step;
            cursor = if step > 0 {
                self.next_working(cursor)
            } else {
                self.prev_working(cursor)
            };
            remaining -= 1;
            guard += 1;
        }
        cursor
    }

    pub fn snap(&self, day: i64) -> i64 {
        if self.is_working(day) {
            day
        } else {
            self.next_working(day)
        }
    }

    pub fn count_working_days(&self, from: i64, to: i64) -> i64 {
        if to <= from {
            return 0;
        }
        let mut count = 0;
        let mut cursor = from;
        let mut guard = 0;
        while cursor < to && guard < 7320 {
            if self.is_working(cursor) {
                count += 1;
            }
            cursor += 1;
            guard += 1;
        }
        count
    }
}
