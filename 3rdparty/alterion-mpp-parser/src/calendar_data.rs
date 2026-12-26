//! The working time of one calendar, as the single value Project keeps it in.
//!
//! A calendar's week, exceptions and work weeks travel together in one
//! variable data value. What is known about it from a file written by Project
//! 2016 is only what a calendar left entirely at Project's defaults looks
//! like: seven blocks of sixty bytes, one per day from Sunday, each opening
//! with the word 1. The explicit-hours day layout below matches the MPP14
//! reader bundled with MPXJ/ProjectLibre: shift starts are u16 tenths of a
//! minute at byte 8, and shift lengths are u16 tenths of a minute at byte 20
//! with a four-byte stride. This crate's reader uses the same layout.
//!
//! ```text
//!   day block, 60 bytes (layout read from MPXJ/ProjectLibre's MPP reader)
//!     0   u16      kind: 0 not worked, 1 the default, 2 worked
//!     2   u16      number of shifts, at most five
//!     4   u32      reserved
//!     8   u16 x5   shift starts, tenths of a minute after midnight
//!     20  u32 x5   shift lengths in tenths of a minute (u16 value + padding)
//!     40  zero to the end of the block
//!
//!   value
//!     seven day blocks, Sunday first
//!     u32 exception count, then per exception:
//!         u16 first day, u16 last day, a day block, a name
//!     u32 work week count, then per work week:
//!         u16 first day, u16 last day, seven day blocks, a name
//!
//!   name: u16 count of UTF-16 units, then the units
//! ```

use crate::blocks::{u16_at, u32_at};
use crate::layout::{EPOCH_DAY, EPOCH_MONTH, EPOCH_YEAR};
use crate::model::{Calendar, CalendarDay, CalendarException, Shift, WorkWeek};
use crate::MppError;

const DAY_BLOCK: usize = 60;
const MAX_SHIFTS: usize = 5;

const KIND_NON_WORKING: u16 = 0;
const KIND_DEFAULT: u16 = 1;
const KIND_WORKING: u16 = 2;

fn epoch() -> chrono::NaiveDate {
    chrono::NaiveDate::from_ymd_opt(EPOCH_YEAR, EPOCH_MONTH, EPOCH_DAY)
        .expect("the epoch is a valid date")
}

/// A date as Project's day count.
pub fn day_number(date: chrono::NaiveDate) -> Result<u16, MppError> {
    let days = (date - epoch()).num_days();
    u16::try_from(days)
        .ok()
        .filter(|d| *d != u16::MAX)
        .ok_or_else(|| MppError::Malformed(format!("{date} cannot be stored in an MPP14 file")))
}

fn date_of(days: u16) -> chrono::NaiveDate {
    epoch() + chrono::Duration::days(days as i64)
}

/// Encode a calendar's working time.
pub fn encode(calendar: &Calendar) -> Result<Vec<u8>, MppError> {
    let mut out = Vec::new();
    for day in &calendar.days {
        day_block(&mut out, day)?;
    }

    out.extend_from_slice(&(calendar.exceptions.len() as u32).to_le_bytes());
    for exception in &calendar.exceptions {
        out.extend_from_slice(&day_number(exception.from)?.to_le_bytes());
        out.extend_from_slice(&day_number(exception.to)?.to_le_bytes());
        let day = if exception.shifts.is_empty() {
            CalendarDay::NonWorking
        } else {
            CalendarDay::Working(exception.shifts.clone())
        };
        day_block(&mut out, &day)?;
        name(&mut out, exception.name.as_deref());
    }

    out.extend_from_slice(&(calendar.work_weeks.len() as u32).to_le_bytes());
    for week in &calendar.work_weeks {
        out.extend_from_slice(&day_number(week.from)?.to_le_bytes());
        out.extend_from_slice(&day_number(week.to)?.to_le_bytes());
        for day in &week.days {
            day_block(&mut out, day)?;
        }
        name(&mut out, week.name.as_deref());
    }
    Ok(out)
}

fn day_block(out: &mut Vec<u8>, day: &CalendarDay) -> Result<(), MppError> {
    let mut block = [0u8; DAY_BLOCK];
    let (kind, shifts): (u16, &[Shift]) = match day {
        CalendarDay::Default => (KIND_DEFAULT, &[]),
        CalendarDay::NonWorking => (KIND_NON_WORKING, &[]),
        CalendarDay::Working(shifts) => (KIND_WORKING, shifts),
    };
    if shifts.len() > MAX_SHIFTS {
        return Err(MppError::Malformed(format!(
            "a day can hold at most {MAX_SHIFTS} shifts, not {}",
            shifts.len()
        )));
    }
    block[0..2].copy_from_slice(&kind.to_le_bytes());
    block[2..4].copy_from_slice(&(shifts.len() as u16).to_le_bytes());
    for (index, shift) in shifts.iter().enumerate() {
        if shift.end_minutes <= shift.start_minutes || shift.end_minutes > 24 * 60 {
            return Err(MppError::Malformed(format!(
                "a shift from minute {} to minute {} is not within one day",
                shift.start_minutes, shift.end_minutes
            )));
        }
        let start = shift.start_minutes * 10;
        let length = (shift.end_minutes - shift.start_minutes) * 10;
        block[8 + index * 2..10 + index * 2].copy_from_slice(&(start as u16).to_le_bytes());
        block[20 + index * 4..22 + index * 4].copy_from_slice(&(length as u16).to_le_bytes());
    }
    out.extend_from_slice(&block);
    Ok(())
}

fn name(out: &mut Vec<u8>, text: Option<&str>) {
    let units: Vec<u16> = text.unwrap_or_default().encode_utf16().collect();
    out.extend_from_slice(&(units.len() as u16).to_le_bytes());
    for unit in units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
}

/// The parts of a calendar its working time value holds.
pub struct WorkingTime {
    pub days: [CalendarDay; 7],
    pub exceptions: Vec<CalendarException>,
    pub work_weeks: Vec<WorkWeek>,
}

/// Decode a calendar's working time. Whatever does not fit the layout is left
/// out rather than guessed at.
pub fn decode(bytes: &[u8]) -> WorkingTime {
    let mut cursor = Cursor { bytes, at: 0 };
    let mut time = WorkingTime {
        days: Default::default(),
        exceptions: Vec::new(),
        work_weeks: Vec::new(),
    };
    for day in time.days.iter_mut() {
        match cursor.day() {
            Some(read) => *day = read,
            None => return time,
        }
    }

    let count = cursor.u32().unwrap_or(0);
    for _ in 0..count {
        let Some(exception) = cursor.exception() else {
            return time;
        };
        time.exceptions.push(exception);
    }

    let count = cursor.u32().unwrap_or(0);
    for _ in 0..count {
        let Some(week) = cursor.work_week() else {
            return time;
        };
        time.work_weeks.push(week);
    }
    time
}

struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Cursor<'_> {
    fn u16(&mut self) -> Option<u16> {
        let value = u16_at(self.bytes, self.at)?;
        self.at += 2;
        Some(value)
    }

    fn u32(&mut self) -> Option<u32> {
        let value = u32_at(self.bytes, self.at)?;
        self.at += 4;
        Some(value)
    }

    fn day(&mut self) -> Option<CalendarDay> {
        let block = self.bytes.get(self.at..self.at + DAY_BLOCK)?;
        self.at += DAY_BLOCK;
        let kind = u16_at(block, 0)?;
        let count = (u16_at(block, 2)? as usize).min(MAX_SHIFTS);
        Some(match kind {
            KIND_NON_WORKING => CalendarDay::NonWorking,
            KIND_WORKING => CalendarDay::Working(
                (0..count)
                    .filter_map(|index| {
                        let start = u16_at(block, 8 + index * 2)? as u32 / 10;
                        let length = u16_at(block, 20 + index * 4)? as u32 / 10;
                        Some(Shift {
                            start_minutes: start,
                            end_minutes: start + length,
                        })
                    })
                    .collect(),
            ),
            _ => CalendarDay::Default,
        })
    }

    fn name(&mut self) -> Option<Option<String>> {
        let count = self.u16()? as usize;
        let units = (0..count).map(|_| self.u16()).collect::<Option<Vec<u16>>>()?;
        let text = String::from_utf16_lossy(&units);
        Some((!text.is_empty()).then_some(text))
    }

    fn exception(&mut self) -> Option<CalendarException> {
        let from = date_of(self.u16()?);
        let to = date_of(self.u16()?);
        let shifts = match self.day()? {
            CalendarDay::Working(shifts) => shifts,
            _ => Vec::new(),
        };
        Some(CalendarException {
            name: self.name()?,
            from,
            to,
            shifts,
        })
    }

    fn work_week(&mut self) -> Option<WorkWeek> {
        let from = date_of(self.u16()?);
        let to = date_of(self.u16()?);
        let mut days: [CalendarDay; 7] = Default::default();
        for day in days.iter_mut() {
            *day = self.day()?;
        }
        Some(WorkWeek {
            name: self.name()?,
            from,
            to,
            days,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn a_default_calendar_is_seven_blocks_opening_with_one() {
        // The one shape confirmed against a file Project wrote.
        let bytes = encode(&Calendar::default()).unwrap();
        for day in 0..7 {
            assert_eq!(u16_at(&bytes, day * DAY_BLOCK), Some(KIND_DEFAULT));
        }
    }

    #[test]
    fn working_days_use_the_mpxj_shift_layout() {
        let mut calendar = Calendar::default();
        calendar.days[1] = CalendarDay::Working(vec![
            Shift { start_minutes: 480, end_minutes: 720 },
            Shift { start_minutes: 780, end_minutes: 1020 },
        ]);
        let bytes = encode(&calendar).unwrap();
        let block = &bytes[DAY_BLOCK..DAY_BLOCK * 2];
        assert_eq!(u16_at(block, 0), Some(KIND_WORKING));
        assert_eq!(u16_at(block, 2), Some(2));
        assert_eq!(u16_at(block, 8), Some(4800));
        assert_eq!(u16_at(block, 10), Some(7800));
        assert_eq!(u16_at(block, 20), Some(2400));
        assert_eq!(u16_at(block, 24), Some(2400));
    }

    #[test]
    fn working_time_survives_a_round_trip() {
        let office = vec![
            Shift { start_minutes: 480, end_minutes: 720 },
            Shift { start_minutes: 780, end_minutes: 1020 },
        ];
        let mut days: [CalendarDay; 7] = Default::default();
        days[0] = CalendarDay::NonWorking;
        days[1] = CalendarDay::Working(office.clone());
        days[6] = CalendarDay::Working(vec![Shift { start_minutes: 0, end_minutes: 1440 }]);
        let calendar = Calendar {
            uid: 1,
            days: days.clone(),
            exceptions: vec![CalendarException {
                name: Some("Closure".into()),
                from: date(2026, 12, 24),
                to: date(2027, 1, 1),
                shifts: Vec::new(),
            }],
            work_weeks: vec![WorkWeek {
                name: None,
                from: date(2026, 7, 1),
                to: date(2026, 8, 31),
                days: days.clone(),
            }],
            ..Default::default()
        };

        let time = decode(&encode(&calendar).unwrap());
        assert_eq!(time.days, calendar.days);
        assert_eq!(time.exceptions, calendar.exceptions);
        assert_eq!(time.work_weeks, calendar.work_weeks);
    }

    #[test]
    fn impossible_working_time_is_refused() {
        let mut calendar = Calendar::default();
        calendar.days[1] = CalendarDay::Working(vec![Shift { start_minutes: 600, end_minutes: 500 }]);
        assert!(encode(&calendar).is_err());
        calendar.days[1] = CalendarDay::Working(
            (0..6).map(|h| Shift { start_minutes: h * 60, end_minutes: h * 60 + 30 }).collect(),
        );
        assert!(encode(&calendar).is_err());
    }
}
