//! What the clock of this device says in its time zone: the time of day, the date, and when its days start.

use std::env;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};

use crate::companion::journal::{Days, PAST};

use super::clock::{Moment, TimeOfDay};

/// The time of day on the clock of this device, or `None` where its time zone cannot be found.
pub fn time_of_day(now: u64) -> Option<TimeOfDay> {
    // To look at the beach at another time.
    let wanted = env::var("BUDDY_TIME").ok();
    if let Some(time) = wanted.as_deref().and_then(TimeOfDay::parse) {
        return Some(time);
    }
    // Unlike the C library, this reads the zone without a risk for other threads.
    time_in(TimeZone::try_system().ok()?, now)
}

/// Today and the days before on the calendar of this device, or `None` where its time zone cannot be found.
pub fn days(now: u64) -> Option<Days> {
    days_in(TimeZone::try_system().ok()?, now)
}

/// The date and the time on the clock of this device, or those of UTC where its time zone cannot be found.
pub fn moment(now: u64) -> Moment {
    moment_in(TimeZone::try_system().unwrap_or(TimeZone::UTC), now)
}

fn moment_in(zone: TimeZone, now: u64) -> Moment {
    // Only a clock that is thousands of years off is beyond what can be told.
    let now = local(zone, now).unwrap_or_default();
    let to_index = |number: i8| usize::try_from(number).unwrap_or_default();
    Moment {
        day: now.day().unsigned_abs(),
        month: to_index(now.month() - 1),
        weekday: to_index(now.weekday().to_monday_zero_offset()),
        time: time_on(&now),
    }
}

fn days_in(zone: TimeZone, now: u64) -> Option<Days> {
    let mut date = local(zone.clone(), now)?.date().tomorrow().ok()?;
    let mut starts = [0; PAST + 2];
    for start in starts.iter_mut().rev() {
        // Not always 0:00, some zones skip that hour when summer time begins.
        let midnight = date.to_zoned_datetime(zone.clone()).ok()?;
        *start = midnight.timestamp().as_millisecond().try_into().ok()?;
        date = date.yesterday().ok()?;
    }
    Some(Days::starting(starts))
}

fn local(zone: TimeZone, now: u64) -> Option<ZonedDateTime> {
    let now = Timestamp::from_millisecond(now.try_into().ok()?).ok()?;
    Some(now.to_zoned_datetime(zone))
}

fn time_in(zone: TimeZone, now: u64) -> Option<TimeOfDay> {
    Some(time_on(&local(zone, now)?))
}

fn time_on(now: &ZonedDateTime) -> TimeOfDay {
    let (hour, minute) = (now.hour().unsigned_abs(), now.minute().unsigned_abs());
    TimeOfDay::from_minutes(u16::from(hour) * 60 + u16::from(minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_800_000_000_000;

    #[test]
    fn the_time_of_day_follows_the_zone_and_its_summer_time() {
        // 2027-01-15 08:00 and 2027-07-15 08:00 in UTC.
        let (winter, summer) = (1_800_000_000_000, 1_815_638_400_000);
        let berlin = "CET-1CEST,M3.5.0,M10.5.0/3";
        for (zone, now, time) in [
            ("UTC0", winter, "08:00"),
            (berlin, winter, "09:00"),
            (berlin, summer, "10:00"),
            ("IST-5:30", winter, "13:30"),
            ("XXX-16", winter, "00:00"),
            ("XXX8:01", winter, "23:59"),
        ] {
            let zone = TimeZone::posix(zone).unwrap();
            assert_eq!(time_in(zone, now), TimeOfDay::parse(time), "{time}");
        }
        assert_eq!(time_in(TimeZone::UTC, u64::MAX), None);
    }

    #[test]
    fn a_moment_has_the_date_of_the_zone() {
        // 2027-01-15 08:00 in UTC, a Friday, and the last minute of a year, a Thursday.
        for (zone, now, (day, month, weekday), time) in [
            ("UTC0", NOW, (15, 0, 4), "08:00"),
            ("XXX8:01", NOW, (14, 0, 3), "23:59"),
            ("UTC0", 1_798_761_540_000, (31, 11, 3), "23:59"),
            ("XXX-1", 1_798_761_540_000, (1, 0, 4), "00:59"),
        ] {
            let expected = Moment {
                day,
                month,
                weekday,
                time: TimeOfDay::parse(time).unwrap(),
            };
            let zone = TimeZone::posix(zone).unwrap();
            assert_eq!(moment_in(zone, now), expected, "{time}");
        }
        assert_eq!(
            moment_in(TimeZone::UTC, u64::MAX).time,
            TimeOfDay::from_minutes(0)
        );
    }

    #[test]
    fn days_start_at_local_midnight_also_when_summer_time_changes() {
        const HOUR: u64 = 3_600_000;
        // 2027-03-28 and 2027-10-31, both 00:00 in Berlin, when summer time begins and ends there.
        let (spring, autumn) = (1_806_188_400_000, 1_824_933_600_000);
        let berlin = || TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for (midnight, hours) in [(spring, 23), (autumn, 25)] {
            let next = midnight + hours * HOUR;
            // The seven days before, today and tomorrow.
            let of_day = std::array::from_fn(|i| midnight - (7 - (i as u64).min(7)) * 24 * HOUR);
            let mut on_the_day: [u64; 9] = of_day;
            on_the_day[8] = next;
            for now in [midnight, next - 1] {
                let days = days_in(berlin(), now);
                assert_eq!(days, Some(Days::starting(on_the_day)), "{now}");
            }
            let mut day_after = [0; 9];
            day_after[..8].copy_from_slice(&on_the_day[1..]);
            day_after[8] = next + 24 * HOUR;
            assert_eq!(days_in(berlin(), next), Some(Days::starting(day_after)));
        }
        // Without a rule for summer time, the zone only moves the days.
        assert_eq!(days_in(TimeZone::UTC, NOW), Some(Days::utc(NOW)));
        assert_ne!(days_in(berlin(), NOW), Some(Days::utc(NOW)));
        assert_eq!(days_in(TimeZone::UTC, u64::MAX), None);
    }
}
