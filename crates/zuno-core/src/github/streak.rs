//! The contribution streak and the heatmap's weeks.

use super::model::Contributions;

/// Consecutive days with contributions up to `today`. A quiet today does not break the streak
/// yet: the day is not over, so it counts from yesterday.
pub fn current(graph: &Contributions, today: i64) -> u32 {
    let count_on = |day: i64| graph.days.iter().find(|(d, _)| *d == day).map_or(0, |(_, n)| *n);
    let mut day = if count_on(today) > 0 { today } else { today - 1 };
    let mut streak = 0;
    while count_on(day) > 0 {
        streak += 1;
        day -= 1;
    }
    streak
}

/// Contributions over the last `weeks` weeks (the graph's own total is a year).
pub fn total(graph: &Contributions, today: i64, weeks: usize) -> u32 {
    let from = today - weeks as i64 * 7 + 1;
    graph.days.iter().filter(|(d, _)| (from..=today).contains(d)).map(|(_, n)| *n).sum()
}

/// The `weeks` weeks ending today as columns of seven days (Sunday first), each cell a count or
/// `None` for a day outside the range or in the future. Dates before the first column's Sunday
/// are padded, so columns always hold seven cells.
pub fn weeks(graph: &Contributions, today: i64, weeks: usize) -> Vec<[Option<u32>; 7]> {
    // 1970-01-01 was a Thursday: day 0 has weekday index 4 with Sunday = 0.
    let weekday = |day: i64| (day + 4).rem_euclid(7);
    let last_sunday = today - weekday(today);
    let first_sunday = last_sunday - (weeks as i64 - 1) * 7;
    (0..weeks as i64)
        .map(|w| {
            std::array::from_fn(|d| {
                let day = first_sunday + w * 7 + d as i64;
                (day <= today).then(|| graph.days.iter().find(|(x, _)| *x == day).map_or(0, |(_, n)| *n))
            })
        })
        .collect()
}

/// The shade of a count among the busiest day: 0 (none) to 4.
pub fn level(count: u32, max: u32) -> usize {
    if count == 0 || max == 0 {
        return 0;
    }
    ((count as usize * 4).div_ceil(max as usize)).clamp(1, 4)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(counts: &[(i64, u32)]) -> Contributions {
        Contributions { days: counts.to_vec(), total: counts.iter().map(|(_, n)| n).sum() }
    }

    #[test]
    fn the_streak_survives_a_quiet_today_but_not_a_quiet_yesterday() {
        let g = graph(&[(97, 2), (98, 1), (99, 4), (100, 0)]);
        assert_eq!(current(&g, 100), 3, "today is not over");
        assert_eq!(current(&g, 99), 3);
        assert_eq!(current(&g, 101), 0, "yesterday and today are empty");
        let busy = graph(&[(98, 1), (99, 1), (100, 5)]);
        assert_eq!(current(&busy, 100), 3);
        assert_eq!(current(&graph(&[]), 5), 0);
    }

    #[test]
    fn totals_and_weeks_cover_the_range() {
        // Day 0 is a Thursday: day 3 is a Sunday, day 10 the next one.
        let g = graph(&[(3, 1), (5, 2), (10, 4), (12, 3)]);
        assert_eq!(total(&g, 12, 1), 3 + 4, "the last 7 days are 6..=12");
        let cols = weeks(&g, 12, 2);
        assert_eq!(cols.len(), 2);
        assert_eq!(cols[0], [Some(1), Some(0), Some(2), Some(0), Some(0), Some(0), Some(0)]);
        assert_eq!(cols[1], [Some(4), Some(0), Some(3), None, None, None, None], "days after today are empty cells");
    }

    #[test]
    fn levels_scale_with_the_busiest_day() {
        assert_eq!((level(0, 10), level(1, 10), level(3, 10), level(6, 10), level(10, 10)), (0, 1, 2, 3, 4));
        assert_eq!(level(5, 0), 0);
    }
}
