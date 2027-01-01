//! The time on the wall and the day on the calendar. Which one it is now comes from outside, because it depends on the
//! time zone.

/// Minutes in a day.
const DAY: u16 = 24 * 60;

/// Minutes since midnight by the clock on the wall. Whole ones, so a beach that nobody touches changes its
/// colors at most once a minute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    pub const NOON: Self = Self(12 * 60);

    /// Counts on into the next day.
    pub fn from_minutes(minutes: u16) -> Self {
        Self(minutes % DAY)
    }

    pub fn minutes(self) -> u16 {
        self.0
    }

    /// Reads a time like `21:30`.
    pub fn parse(text: &str) -> Option<Self> {
        let (hour, minute) = text.split_once(':')?;
        let number = |digits: &str| match digits.len() {
            1 | 2 if digits.bytes().all(|b| b.is_ascii_digit()) => digits.parse::<u16>().ok(),
            _ => None,
        };
        let (hour, minute) = (number(hour)?, number(minute)?);
        (hour < 24 && minute < 60).then(|| Self(hour * 60 + minute))
    }
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self::NOON
    }
}

/// A day and a time on it, without the year.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// From 1.
    pub day: u8,
    /// From 0 for January.
    pub month: usize,
    /// From 0 for Monday.
    pub weekday: usize,
    pub time: TimeOfDay,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_or_refused() {
        for (text, minutes) in [
            ("00:00", 0),
            ("6:30", 390),
            ("21:05", 1265),
            ("23:59", 1439),
        ] {
            assert_eq!(TimeOfDay::parse(text), Some(TimeOfDay(minutes)));
        }
        for text in [
            "", "24:00", "12:60", "noon", "12", "+1:00", "12:00:00", " 1:00", ":", "012:00",
        ] {
            assert_eq!(TimeOfDay::parse(text), None, "{text}");
        }
        assert_eq!(TimeOfDay::from_minutes(DAY), TimeOfDay(0));
    }
}
