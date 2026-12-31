//! The forms that a Buddy takes with its level, and the milestones on the way. Both follow from the level alone, so
//! nothing here is stored, and this is the only place that knows their names and levels.

#[derive(Debug, PartialEq)]
pub struct Form {
    /// Never changes, because files hold it.
    pub key: &'static str,
    /// What a person reads.
    pub title: &'static str,
    /// The first level that has it.
    pub level: u64,
}

/// In the order of the levels. The first one is that of everybody.
pub const FORMS: [Form; 7] = [
    form("hatchling", "Hatchling", 1),
    form("evolved", "Evolved", 10),
    form("awakened", "Awakened", 20),
    form("ascended", "Ascended", 30),
    form("ascended-2", "Ascended II", 50),
    form("ascended-3", "Ascended III", 75),
    form("legendary", "Legendary", 100),
];

const fn form(key: &'static str, title: &'static str, level: u64) -> Form {
    Form { key, title, level }
}

impl Form {
    /// The one of this level.
    pub fn at(level: u64) -> &'static Self {
        let reached = FORMS.iter().rev().find(|form| form.level <= level);
        reached.unwrap_or(&FORMS[0])
    }
}

#[derive(Debug, PartialEq)]
pub struct Milestone {
    pub name: &'static str,
    pub level: u64,
}

/// In the order of the levels. The first one brings no form.
const MILESTONES: [Milestone; 7] = [
    milestone("Growth", 5),
    milestone("Evolution", 10),
    milestone("Awakening", 20),
    milestone("First Ascension", 30),
    milestone("Second Ascension", 50),
    milestone("Third Ascension", 75),
    milestone("Legendary Ascension", 100),
];

const fn milestone(name: &'static str, level: u64) -> Milestone {
    Milestone { name, level }
}

impl Milestone {
    /// The first one above this level, `None` after the last.
    pub fn after(level: u64) -> Option<&'static Self> {
        MILESTONES.iter().find(|next| next.level > level)
    }

    /// The newest one on the way from a level up to another.
    pub fn crossed(from: u64, to: u64) -> Option<&'static Self> {
        let mut newest_first = MILESTONES.iter().rev();
        newest_first.find(|crossed| from < crossed.level && crossed.level <= to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_begins_at_its_level_and_lasts_until_the_next() {
        for (level, key) in [
            (0, "hatchling"),
            (1, "hatchling"),
            (5, "hatchling"),
            (9, "hatchling"),
            (10, "evolved"),
            (19, "evolved"),
            (20, "awakened"),
            (29, "awakened"),
            (30, "ascended"),
            (49, "ascended"),
            (50, "ascended-2"),
            (74, "ascended-2"),
            (75, "ascended-3"),
            (99, "ascended-3"),
            (100, "legendary"),
            (u64::MAX, "legendary"),
        ] {
            assert_eq!(Form::at(level).key, key, "{level}");
        }
    }

    #[test]
    fn every_form_but_the_first_begins_with_a_milestone() {
        let levels = |all: &[Form]| all.iter().map(|form| form.level).collect::<Vec<_>>();
        let milestones: Vec<_> = MILESTONES.iter().map(|m| m.level).collect();
        assert_eq!(levels(&FORMS[1..]), milestones[1..]);
        assert!(milestones.is_sorted());
    }

    #[test]
    fn the_newest_milestone_on_the_way_counts() {
        let crossed = |from, to| Milestone::crossed(from, to).map(|milestone| milestone.name);
        assert_eq!(crossed(4, 5), Some("Growth"));
        assert_eq!(crossed(5, 9), None);
        assert_eq!(crossed(9, 12), Some("Evolution"));
        assert_eq!(crossed(9, 34), Some("First Ascension"));
        assert_eq!(crossed(100, 101), None);
        // Down, there is nothing to tell.
        assert_eq!(crossed(30, 5), None);
        let after = |level| Milestone::after(level).map(|milestone| milestone.name);
        assert_eq!(
            [1, 5, 99, 100].map(after),
            [
                Some("Growth"),
                Some("Evolution"),
                Some("Legendary Ascension"),
                None
            ]
        );
    }
}
