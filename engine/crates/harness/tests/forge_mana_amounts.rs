//! What mana abilities make (D-102, part 1): amounts counted as the ability resolves and the
//! chosen color. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d102-what-mana-abilities-make.md (CR 605.3b, 607.2d, 607.5a).

use card_model::{Chosen, Color};
use card_model::{CounterKind, CounterName};
use engine_core::mana::ManaType;
use engine_core::testing::Scenario;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 61);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc
}

fn pool(s: &Script, t: ManaType) -> u32 {
    s.st.player(P0).mana_pool.amounts[t.index()]
}

fn creature(name: &str, cost: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature Human\nPT:2/2\nOracle:")
}

/// The mana `source` is offered for now.
fn offered(s: &Script, source: ObjectId) -> Vec<ManaType> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TapForMana {
                source: x, mana, ..
            } if *x == source => Some(*mana),
            _ => None,
        })
        .collect()
}

fn with_counters(mut st: GameState, id: ObjectId, kind: CounterKind, n: u32) -> GameState {
    st.objects.get_mut(&id).unwrap().counters.insert(kind, n);
    st
}

fn chose(mut st: GameState, id: ObjectId, c: Color) -> GameState {
    st.objects.get_mut(&id).unwrap().chosen = vec![Chosen::Color(c)];
    st
}

const CHALICE: &str = "Name:Test Chalice\nManaCost:2\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ T | Produced$ C | Amount$ X | SpellDescription$ Add {C} for each charge counter on CARDNAME.\n\
    SVar:X:Count$CardCounters.CHARGE\n\
    Oracle:{T}: Add {C} for each charge counter on this artifact.";

// CR 605.3b (2026-11-06): a mana ability "resolves immediately after it is activated" — the
// counters on it are counted then. Two charge counters: {C}{C}; none: it makes nothing and
// can still be tapped with priority, without offering a mana type.
#[test]
fn cr_605_3b_counters_on_the_source() {
    let charge = CounterKind::Named(CounterName::new("charge").expect("a counter kind"));
    let golem = creature("Test Two Drop", "2");
    let mut sc = scenario(&[CHALICE, &golem]);
    let c = sc.card(P0, Zone::Battlefield, "Test Chalice");
    sc.card(P0, Zone::Hand, "Test Two Drop");
    let mut s = Script::new(with_counters(sc.build(), c, charge, 2));
    assert!(s.can_cast("Test Two Drop"));
    s.tap("Test Chalice", ManaType::Colorless);
    assert_eq!(pool(&s, ManaType::Colorless), 2);
    let mut sc = scenario(&[CHALICE]);
    let c = sc.card(P0, Zone::Battlefield, "Test Chalice");
    let mut s = Script::new(sc.build());
    assert!(offered(&s, c).is_empty(), "no counters: no mana");
    s.activate("Test Chalice");
    assert!(s.st.object(c).tapped);
    assert_eq!(pool(&s, ManaType::Colorless), 0);
}

// CR 605.3b: "Add {G} for each creature card in your graveyard" — counted from the graveyard.
#[test]
fn cr_605_3b_cards_in_a_graveyard() {
    let crypt = "Name:Test Grave Crypt\nManaCost:no cost\nTypes:Land\n\
        A:AB$ Mana | Cost$ T | Produced$ G | Amount$ X | SpellDescription$ Add {G} for each creature card in your graveyard.\n\
        SVar:X:Count$ValidGraveyard Creature.YouOwn\n\
        Oracle:{T}: Add {G} for each creature card in your graveyard.";
    let bear = creature("Test Dead Bear", "G");
    let mut sc = scenario(&[crypt, &bear]);
    sc.card(P0, Zone::Battlefield, "Test Grave Crypt");
    sc.cards(
        P0,
        Zone::Graveyard,
        &["Test Dead Bear", "Test Dead Bear", "Test Dead Bear"],
    );
    let mut s = Script::new(sc.build());
    s.tap("Test Grave Crypt", ManaType::Green);
    assert_eq!(pool(&s, ManaType::Green), 3);
}

// CR 605.3b: "Add X mana in any combination of colors, where X is the number of creatures you
// control": each mana's type chosen; it pays a two-color spell.
#[test]
fn counted_mana_in_any_combination() {
    let selvala = "Name:Test Wild Heart\nManaCost:1 G\nTypes:Creature Elf\nPT:1/1\n\
        A:AB$ Mana | Cost$ T | Produced$ Combo Any | Amount$ X | SpellDescription$ Add X mana in any combination of colors, where X is the number of creatures you control.\n\
        SVar:X:Count$Valid Creature.YouCtrl\n\
        Oracle:{T}: Add X mana in any combination of colors, where X is the number of creatures you control.";
    let duo = creature("Test Blue Red", "U R");
    let mut sc = scenario(&[selvala, &duo]);
    sc.card(P0, Zone::Battlefield, "Test Wild Heart");
    sc.card(P0, Zone::Battlefield, "Test Elf");
    sc.card(P0, Zone::Hand, "Test Blue Red");
    let mut s = Script::new(sc.build());
    assert!(
        s.can_cast("Test Blue Red"),
        "two creatures: two mana, any colors"
    );
    s.cast("Test Blue Red").pay().pass_all();
    assert!(s.find(P0, Zone::Battlefield, "Test Blue Red").is_some());
}

const HEART: &str = "Name:Test Steel Heart\nManaCost:2\nTypes:Artifact\n\
    K:ETBReplacement:Other:ChooseColor\n\
    SVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
    A:AB$ Mana | Cost$ T | Produced$ Chosen | SpellDescription$ Add one mana of the chosen color.\n\
    Oracle:As this artifact enters, choose a color.\\n{T}: Add one mana of the chosen color.";
const THRIVING: &str = "Name:Test Thriving Marsh\nManaCost:no cost\nTypes:Land\n\
    K:ETBReplacement:Other:ChooseColor\n\
    SVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
    A:AB$ Mana | Cost$ T | Produced$ Combo B Chosen | SpellDescription$ Add {B} or one mana of the chosen color.\n\
    Oracle:As this land enters, choose a color.\\n{T}: Add {B} or one mana of the chosen color.";

// D-295. See docs/rules-notes/d295-excluded-color.md.
#[test]
fn four_entry_choices_and_both_sources_of_mana() {
    use card_model::ChoiceOf;
    use engine_core::turn::Step;
    for (name, excluded, fixed) in [
        ("black", Color::Black, "B"),
        ("blue", Color::Blue, "U"),
        ("green", Color::Green, "G"),
        ("red", Color::Red, "R"),
        ("white", Color::White, "W"),
    ] {
        let card = THRIVING
            .replace(
                "Defined$ You | SpellDescription",
                &format!("Defined$ You | Exclude$ {name} | SpellDescription"),
            )
            .replace("Combo B Chosen", &format!("Combo {fixed} Chosen"))
            .replace(
                "choose a color.",
                &format!("choose a color other than {name}."),
            )
            .replace("{B}", &format!("{{{fixed}}}"));
        let mut sc = scenario(&[&card]);
        sc.turn(P0, Step::PrecombatMain);
        sc.card(P0, Zone::Hand, "Test Thriving Marsh");
        let mut s = Script::new(sc.build());
        s.pick(
            "land",
            |s, o| matches!(o,OptionDesc::PlayLand {card} if s.name(*card)=="Test Thriving Marsh"),
        );
        assert!(
            matches!(s.kind(),ChoiceKind::Choose {what:ChoiceOf::ColorExcept(c),..} if c==excluded)
        );
        let allowed: Vec<_> = Color::ALL.into_iter().filter(|c| *c != excluded).collect();
        let choices: Vec<_> = s
            .options()
            .iter()
            .map(|o| match o {
                OptionDesc::Color { color } => *color,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(choices, allowed);
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        let answer = allowed[1];
        s.pick(
            "chosen color",
            |_, o| matches!(o,OptionDesc::Color{color} if *color==answer),
        );
        let land = s
            .find(P0, Zone::Battlefield, "Test Thriving Marsh")
            .unwrap();
        assert_eq!(
            s.st.object(land).chosen(ChoiceOf::Color),
            Some(Chosen::Color(answer))
        );
        let mut actual = offered(&s, land);
        let mut expected = [ManaType::from_color(excluded), ManaType::from_color(answer)];
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
        let rules = card_model::describe::rules_text(s.st.card_def(land)).join(" ");
        assert!(
            rules.contains(&format!("choose a color other than {name}")),
            "{rules}"
        );
    }
}

// CR 607.2d: "Add one mana of the chosen color" is linked to "As this enters, choose a
// color": it makes that color, and only that one.
#[test]
fn cr_607_2d_the_chosen_color() {
    let mut sc = scenario(&[HEART]);
    let h = sc.card(P0, Zone::Battlefield, "Test Steel Heart");
    let s = Script::new(chose(sc.build(), h, Color::Red));
    assert_eq!(offered(&s, h), [ManaType::Red]);
    // "Add {B} or one mana of the chosen color".
    let mut sc = scenario(&[THRIVING]);
    let t = sc.card(P0, Zone::Battlefield, "Test Thriving Marsh");
    let s = Script::new(chose(sc.build(), t, Color::Green));
    let mut got = offered(&s, t);
    got.sort_by_key(|m| m.index());
    assert_eq!(got, [ManaType::Black, ManaType::Green]);
}

// CR 607.5a: with no color chosen (it never entered with the choice), "the chosen color" is
// undefined — the Heart makes nothing; the Marsh still makes {B}.
#[test]
fn cr_607_5a_nothing_chosen() {
    let mut sc = scenario(&[HEART, THRIVING]);
    let h = sc.card(P0, Zone::Battlefield, "Test Steel Heart");
    let t = sc.card(P0, Zone::Battlefield, "Test Thriving Marsh");
    let s = Script::new(sc.build());
    assert!(offered(&s, h).is_empty());
    assert_eq!(offered(&s, t), [ManaType::Black]);
}

// The whole way: cast the Heart, choose blue as it enters, tap it for {U}.
#[test]
fn a_chosen_color_from_casting() {
    let mut sc = scenario(&[HEART]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.card(P0, Zone::Hand, "Test Steel Heart");
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Steel Heart").pay().pass_all();
    if s.kind() == ChoiceKind::Priority {
        s.pass_all();
    }
    s.pick(
        "blue",
        |_, o| matches!(o, OptionDesc::Color { color } if *color == Color::Blue),
    );
    let h = s
        .find(P0, Zone::Battlefield, "Test Steel Heart")
        .expect("on the battlefield");
    assert_eq!(offered(&s, h), [ManaType::Blue]);
    let _ = P1;
}

// D-1142. A tap alone lacks the fixed payment for pool doubling.
#[test]
fn pool_doubling_requires_a_fixed_generic_payment() {
    let bell = "Name:Test Resounding Bell\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ 1 T | Produced$ Special DoubleManaInPool | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[bell]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Resounding Bell", "Forest", "Forest", "Forest"],
    );
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    for _ in 0..3 {
        s.tap("Forest", ManaType::Green);
    }
    s.activate("Test Resounding Bell");
    assert_eq!(
        s.st.player(P0).mana_pool.amounts[ManaType::Green.index()],
        4
    );

    let blocked = forge_test_blockers(&bell.replace("Cost$ 1 T", "Cost$ T"));
    assert!(
        blocked
            .iter()
            .any(|x| x.contains("pool doubling needs a tap and a fixed generic mana cost")),
        "{blocked:?}"
    );
}

// Invariant 15: the shapes not built are named.
#[test]
fn what_is_not_built_is_named() {
    let shapes = [
        (
            "Produced$ Combo AnyDifferent | Amount$ 3",
            "Mana:produced different colors",
        ),
        (
            // (With `Valid`, built since D-110: forge_mana_riders.rs.)
            "Produced$ Special EachColorAmong_ExiledWith",
            "Mana:produced Special EachColorAmong",
        ),
        ("Produced$ G | Amount$ X", "Mana:counted life"),
    ];
    for (shape, blocker) in shapes {
        let card = format!(
            "Name:Test Odd Mana\nManaCost:2\nTypes:Artifact\n\
            A:AB$ Mana | Cost$ T | {shape} | SpellDescription$ Text.\nSVar:X:Count$YourLifeTotal\nOracle:Text."
        );
        let b = forge_test_blockers(&card);
        assert!(b.iter().any(|x| x.contains(blocker)), "{shape}: {b:?}");
    }
    // Exclude must name one of the five colors (D-295).
    let card = THRIVING.replace(
        "Defined$ You | SpellDescription",
        "Defined$ You | Exclude$ colorless | SpellDescription",
    );
    let b = forge_test_blockers(&card);
    assert!(b.iter().any(|x| x.contains("ChooseColor.Exclude")), "{b:?}");
    // Counted while tapping changes the count.
    let card = "Name:Test Odd Count\nManaCost:2\nTypes:Artifact\n\
        A:AB$ Mana | Cost$ T | Produced$ G | Amount$ X | SpellDescription$ Text.\n\
        SVar:X:Count$Valid Creature.YouCtrl+untapped\nOracle:Text.";
    let b = forge_test_blockers(card);
    assert!(b.iter().any(|x| x.contains("Mana:counted tapped")), "{b:?}");
}

// CR 605.3b: "Add an amount of {G} equal to this creature's power" — its power as the ability
// resolves (a 3/3: {G}{G}{G}).
#[test]
fn cr_605_3b_equal_to_its_power() {
    let joiner = "Name:Test Joiner\nManaCost:2 G\nTypes:Creature Elf Druid\nPT:3/3\n\
        A:AB$ Mana | Cost$ T | Produced$ G | Amount$ X | SpellDescription$ Add an amount of {G} equal to CARDNAME's power.\n\
        SVar:X:Count$CardPower\n\
        Oracle:{T}: Add an amount of {G} equal to this creature's power.";
    let mut sc = scenario(&[joiner]);
    sc.card(P0, Zone::Battlefield, "Test Joiner");
    let mut s = Script::new(sc.build());
    s.tap("Test Joiner", ManaType::Green);
    assert_eq!(pool(&s, ManaType::Green), 3);
}

const COUNTING_GROVE: &str = "Name:Test Counting Grove\nManaCost:no cost\nTypes:Land\n\
    A:AB$ Mana | Cost$ T | Produced$ G | Amount$ X | SpellDescription$ Add {G} for each creature you control.\n\
    SVar:X:Count$Valid Creature.YouCtrl\n\
    Oracle:{T}: Add {G} for each creature you control.";
const BONE_ALTAR: &str = "Name:Test Bone Altar\nManaCost:3\nTypes:Artifact\n\
    A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ C | SpellDescription$ Add {C}.\n\
    Oracle:Sacrifice a creature: Add {C}.";

// CR 605.3b (D-102 review): a counted amount over creatures and a mana ability that sacrifices
// a creature, in one payment. Paying is possible only if the count is made first (two
// creatures: {G}{G}, then one sacrificed: {C}); sacrificing first would leave one creature to
// count. The planner counts before paying (so it says payable — rightly, in that order), and
// the offers are exact: the sacrifice isn't offered until the Grove has been tapped, so the
// payment can't dead-end. (A counted ability whose own mana cost only a sacrifice could pay is
// refused outright: D-066's rule that a mana ability's cost is paid from the pool or from
// abilities that cost nothing — never short.)
#[test]
fn a_count_and_a_sacrifice_in_one_payment() {
    let bear = creature("Test Bone Bear", "G");
    let spell = "Name:Test Big Growth\nManaCost:C G G\nTypes:Sorcery\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\nOracle:Draw a card.";
    let mut sc = scenario(&[COUNTING_GROVE, BONE_ALTAR, &bear, spell]);
    let grove = sc.card(P0, Zone::Battlefield, "Test Counting Grove");
    let altar = sc.card(P0, Zone::Battlefield, "Test Bone Altar");
    sc.cards(P0, Zone::Battlefield, &["Test Bone Bear", "Test Bone Bear"]);
    sc.card(P0, Zone::Hand, "Test Big Growth");
    sc.turn(P0, engine_core::turn::Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Big Growth"));
    s.cast("Test Big Growth");
    assert!(
        offered(&s, altar).is_empty(),
        "sacrificing first would leave too little to count"
    );
    assert_eq!(offered(&s, grove), [ManaType::Green]);
    s.tap("Test Counting Grove", ManaType::Green);
    assert_eq!(offered(&s, altar), [ManaType::Colorless]);
    s.pay();
    while s.kind() == ChoiceKind::Sacrifice {
        let first = s.options()[0].clone();
        s.pick("a bear", |_, o| *o == first);
        s.pay();
    }
    s.pass_all();
    assert!(
        s.find(P0, Zone::Graveyard, "Test Big Growth").is_some(),
        "cast and resolved"
    );
}
