//! The forms that a Buddy can take, and the milestones on the way. This is the only place that knows their names and
//! levels. It is also the only one that knows how strong the effects of each form are, and in which colors. Which form
//! a Buddy has is a matter of `evolution`.

use super::species::Species;

/// Red, green and blue.
pub type Color = [u8; 3];

#[derive(Debug, PartialEq)]
pub struct Form {
    /// Never changes, because files hold it.
    pub key: &'static str,
    /// What a person reads.
    pub title: &'static str,
    /// The first level that has it.
    pub level: u64,
    /// How a species is drawn that has it.
    pub art: ArtForm,
    /// How strong its glow, its aura and its particles are, from 0 to 3.
    strengths: [u8; 3],
    shades: Shades,
}

/// The three ways in which a species is drawn. Several forms share one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ArtForm {
    Infant,
    Evolved,
    Ascended,
}

/// The colors of the effects of a form.
#[derive(Debug, PartialEq)]
enum Shades {
    /// That of the pet.
    One,
    /// The same and a paler one.
    Two,
    /// Gold and a paler one, for every pet.
    Gold,
}

const GOLD: Color = [255, 200, 60];

/// In the order of the levels. The first one is that of everybody. No strength falls from one to the next.
pub const FORMS: [Form; 7] = [
    form(
        "hatchling",
        "Hatchling",
        1,
        ArtForm::Infant,
        [0, 0, 0],
        Shades::One,
    ),
    form(
        "evolved",
        "Evolved",
        10,
        ArtForm::Evolved,
        [1, 0, 0],
        Shades::One,
    ),
    form(
        "awakened",
        "Awakened",
        20,
        ArtForm::Evolved,
        [1, 1, 0],
        Shades::One,
    ),
    form(
        "ascended",
        "Ascended",
        30,
        ArtForm::Ascended,
        [2, 2, 0],
        Shades::One,
    ),
    form(
        "ascended-2",
        "Ascended II",
        50,
        ArtForm::Ascended,
        [2, 2, 1],
        Shades::One,
    ),
    form(
        "ascended-3",
        "Ascended III",
        75,
        ArtForm::Ascended,
        [3, 3, 2],
        Shades::Two,
    ),
    form(
        "legendary",
        "Legendary",
        100,
        ArtForm::Ascended,
        [3, 3, 3],
        Shades::Gold,
    ),
];

const fn form(
    key: &'static str,
    title: &'static str,
    level: u64,
    art: ArtForm,
    strengths: [u8; 3],
    shades: Shades,
) -> Form {
    Form {
        key,
        title,
        level,
        art,
        strengths,
        shades,
    }
}

impl Form {
    pub fn from_key(key: &str) -> Option<&'static Self> {
        FORMS.iter().find(|form| form.key == key)
    }

    /// The highest one that this level allows.
    pub fn at(level: u64) -> &'static Self {
        let reached = FORMS.iter().rev().find(|form| form.level <= level);
        reached.unwrap_or(&FORMS[0])
    }

    /// The one that a Buddy has right before it. `None` for the first one.
    pub fn before(&self) -> Option<&'static Self> {
        FORMS.iter().rev().find(|form| form.level < self.level)
    }

    /// What it draws around a pet whose effects have this color.
    pub fn effects(&self, color: Color) -> Effects {
        let [glow, aura, particles] = self.strengths;
        let [main, second] = match self.shades {
            Shades::One => [color; 2],
            Shades::Two => [color, paler(color)],
            Shades::Gold => [GOLD, paler(GOLD)],
        };
        let rim = light(main);
        // Around a pet of the same color, more of it than the wisps would be too much. Gold is not the color of a pet.
        let halo = match self.shades {
            Shades::One | Shades::Two => rim,
            Shades::Gold => GOLD,
        };
        Effects {
            glow,
            aura,
            particles,
            rim,
            halo,
            colors: [main, second],
        }
    }
}

/// Halfway to white, which keeps the hue.
fn paler(color: Color) -> Color {
    color.map(|v| v.midpoint(255))
}

/// Four fifths of the way to white. A rim in the color itself would look like more of a pet of that color, and this one
/// looks like light.
fn light(color: Color) -> Color {
    color.map(|v| 255 - (255 - v) / 5)
}

/// The color of the effects around a species.
pub fn color(species: Species) -> Color {
    match species {
        Species::Glint => [232, 240, 252],
        Species::Sprout => [84, 190, 76],
        Species::Ripple => [58, 134, 246],
        Species::Ember => [255, 118, 36],
        Species::Pebble => [212, 142, 40],
        Species::Dragon => [70, 176, 132],
    }
}

/// What is drawn around a pet, whichever that is. By default, nothing is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Effects {
    /// A still, soft rim. All strengths are from 0 to 3.
    pub glow: u8,
    /// Slow wisps that rise.
    pub aura: u8,
    /// A few motes that rise.
    pub particles: u8,
    /// The color of the glow right beside the pet.
    pub rim: Color,
    /// That of the glow beyond.
    pub halo: Color,
    /// Those of the aura and the particles. They are equal in a form with one color.
    pub colors: [Color; 2],
}

impl Effects {
    /// None at all, in the same colors.
    pub fn off(self) -> Self {
        Self {
            glow: 0,
            ..self.quiet()
        }
    }

    /// What is left while a session waits or the pet naps.
    pub fn quiet(self) -> Self {
        Self {
            aura: 0,
            particles: 0,
            ..self
        }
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
    /// The one that names the evolution to this form. `None` for the first form, which everybody has.
    pub fn of(form: &Form) -> Option<&'static Self> {
        MILESTONES.iter().find(|of| of.level == form.level)
    }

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
    fn the_seven_forms_share_three_looks_of_a_species() {
        let art = FORMS.map(|form| (form.key, form.art));
        assert_eq!(
            art,
            [
                ("hatchling", ArtForm::Infant),
                ("evolved", ArtForm::Evolved),
                ("awakened", ArtForm::Evolved),
                ("ascended", ArtForm::Ascended),
                ("ascended-2", ArtForm::Ascended),
                ("ascended-3", ArtForm::Ascended),
                ("legendary", ArtForm::Ascended),
            ]
        );
    }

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

    /// The table in docs/evolution.md.
    #[test]
    fn each_form_has_the_effects_of_the_table_and_none_is_weaker_than_the_one_before() {
        const JADE: Color = [70, 176, 132];
        const PALE_JADE: Color = [162, 215, 193];
        const PALE_GOLD: Color = [255, 227, 157];
        let expected = [
            ("hatchling", [0, 0, 0], [JADE, JADE]),
            ("evolved", [1, 0, 0], [JADE, JADE]),
            ("awakened", [1, 1, 0], [JADE, JADE]),
            ("ascended", [2, 2, 0], [JADE, JADE]),
            ("ascended-2", [2, 2, 1], [JADE, JADE]),
            ("ascended-3", [3, 3, 2], [JADE, PALE_JADE]),
            ("legendary", [3, 3, 3], [GOLD, PALE_GOLD]),
        ];
        let found = FORMS.each_ref().map(|form| {
            let effects = form.effects(color(Species::Dragon));
            let strengths = [effects.glow, effects.aura, effects.particles];
            (form.key, strengths, effects.colors)
        });
        assert_eq!(found, expected);
        for pair in found.windows(2) {
            assert!((0..3).all(|i| pair[0].1[i] <= pair[1].1[i]), "{pair:?}");
        }
    }

    /// The table in docs/evolution.md.
    #[test]
    fn the_rim_is_a_light_tint_of_the_color_and_of_gold_for_a_legendary() {
        let rims = [
            (Species::Glint, [251, 252, 255]),
            (Species::Sprout, [221, 242, 220]),
            (Species::Ripple, [216, 231, 254]),
            (Species::Ember, [255, 228, 212]),
            (Species::Pebble, [247, 233, 212]),
            (Species::Dragon, [218, 240, 231]),
        ];
        for (species, rim) in rims {
            for form in &FORMS {
                let is_gold = form.key == "legendary";
                let expected = if is_gold {
                    ([255, 244, 216], GOLD)
                } else {
                    (rim, rim)
                };
                let effects = form.effects(color(species));
                assert_eq!(
                    (effects.rim, effects.halo),
                    expected,
                    "{species:?} {}",
                    form.key
                );
            }
        }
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
