//! D-1666. Remove counters before an entry is committed.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Harvest Heron";
const HERON:&str="Name:Test Harvest Heron
ManaCost:0
Types:Creature Bird
PT:1/4
K:ETBReplacement:Other:Collect
SVar:Collect:DB$ RemoveCounter | Choices$ Enchantment.HasCounters,Artifact.HasCounters,Creature.HasCounters | ChoiceOptional$ True | CounterType$ All | RememberAmount$ True | SubAbility$ Gain | SpellDescription$ Text.
SVar:Gain:DB$ PutCounter | Defined$ Self | ETB$ True | CounterType$ P1P1 | CounterNum$ N | SubAbility$ End
SVar:N:Count$RememberedNumber/Times.3
SVar:End:DB$ Cleanup | ClearRemembered$ True
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Battlefield | Destination$ Graveyard | Execute$ Bequeath | TriggerDescription$ Text.
SVar:Bequeath:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ EachFromSource | EachFromSource$ TriggeredCardLKICopy | SubAbility$ Shuffle
SVar:Shuffle:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Library | LibraryPosition$ 0 | Shuffle$ True
Oracle:When this bird dies, pass its counters to target creature you control, then shuffle it into its owner's library.";
const DUCK: &str =
    "Name:Test Tin Duck\nManaCost:0\nTypes:Artifact Creature Bird\nPT:1/3\nK:Shroud\nOracle:Shroud";
const VINE: &str = "Name:Test Ivy Knot\nManaCost:0\nTypes:Enchantment\nOracle:";
const RAT: &str = "Name:Test Dune Rat\nManaCost:0\nTypes:Creature Rat\nPT:3/2\nOracle:";
const FROST:&str="Name:Test Cold Sky\nManaCost:0\nTypes:Enchantment
R:Event$ RemoveCounter | ValidCounterType$ STUN | ValidCard$ Permanent.OppCtrl | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const DOUBLE:&str="Name:Test More Harvest\nManaCost:0\nTypes:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Twice | Description$ Text.
SVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice\nOracle:Text.";
const KILL: &str = "Name:Test Net\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Clear Earth\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn game() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[HERON, DUCK, VINE, RAT, FROST, DOUBLE, KILL, EXILE], &[]),
        1666,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}
fn enter(mut sc: Scenario) -> Script {
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    s
}
fn plus(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}
#[test]
fn choose_a_subset_of_all_eligible_permanents_ignore_shroud_and_count_removed_counters() {
    let mut sc = game();
    let duck = sc.card(B, Battlefield, "Test Tin Duck");
    let vine = sc.card(A, Battlefield, "Test Ivy Knot");
    let rat = sc.card(A, Battlefield, "Test Dune Rat");
    let land = sc.card(B, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test More Harvest");
    sc.card(B, Battlefield, "Test Cold Sky");
    sc.counters(duck, CounterKind::PlusOne, 2);
    sc.counters(duck, CounterKind::STUN, 1);
    sc.counters(vine, CounterKind::STUN, 3);
    sc.counters(vine, CounterKind::PlusOne, 1);
    sc.counters(rat, CounterKind::PlusOne, 4);
    sc.counters(land, CounterKind::STUN, 2);
    let mut s = enter(sc);
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 3 });
    assert_eq!(s.who(), A);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: duck },
            OptionDesc::Card { card: vine },
            OptionDesc::Card { card: rat }
        ]
    );
    assert!(s.find(A, Battlefield, NAME).is_none());
    let before = save_json(&s.st);
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 0])).is_err());
    assert_eq!(before, save_json(&s.st));
    let mut loaded = Script::new(load_json(&before).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0, 1]));
        let id = g.find(A, Battlefield, NAME).unwrap();
        let text = rules_text(g.st.card_def(id)).join(" ");
        for term in ["any number", "three +1/+1 counters", "each counter removed"] {
            assert!(text.contains(term), "{text}");
        }
        assert_eq!(plus(g, id), 24);
        assert!(g.st.object(duck).counters.is_empty());
        assert_eq!(g.st.object(vine).counters_of(CounterKind::STUN), 3);
        assert_eq!(plus(g, vine), 0);
        assert_eq!(plus(g, rat), 4);
        assert_eq!(g.st.object(land).counters_of(CounterKind::STUN), 2);
    }
    assert_eq!(save_json(&s.st), save_json(&loaded.st));
}
#[test]
fn none_or_no_choices_adds_no_counters() {
    for available in [true, false] {
        let mut sc = game();
        let rat = sc.card(B, Battlefield, "Test Dune Rat");
        if available {
            sc.counters(rat, CounterKind::PlusOne, 1);
        }
        let mut s = enter(sc);
        if available {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(plus(&s, rat), u32::from(available));
        assert_eq!(plus(&s, s.find(A, Battlefield, NAME).unwrap()), 0);
    }
}
#[test]
fn death_passes_all_kinds_and_shuffles_even_after_the_card_is_exiled() {
    for exiled in [false, true] {
        let mut sc = game();
        let rat = sc.card(A, Battlefield, "Test Dune Rat");
        let original = sc.card(A, Battlefield, NAME);
        sc.counters(original, CounterKind::PlusOne, 3);
        sc.counters(original, CounterKind::STUN, 1);
        sc.cards(A, Hand, &["Test Net", "Test Clear Earth"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Net")
            .target_object(original)
            .pay()
            .pass_all()
            .target_object(rat);
        if exiled {
            let gone = s.find(A, Graveyard, NAME).unwrap();
            s.cast("Test Clear Earth")
                .target_object(gone)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(plus(&s, rat), 3);
        assert_eq!(s.st.object(rat).counters_of(CounterKind::STUN), 1);
        assert!(
            s.find(A, if exiled { Exile } else { Library }, NAME)
                .is_some()
        );
        assert_eq!(s.count(|ev| matches!(ev, Event::Shuffled { player: A })), 1);
    }
}
#[test]
fn incompatible_removals_stay_blocked() {
    for (from, to) in [
        ("ChoiceOptional$ True", "ChoiceOptional$ False"),
        ("CounterType$ All", "CounterType$ Any"),
        ("Artifact.HasCounters", "Artifact.YouCtrl"),
        ("Times.3", "Times.0"),
        ("Times.3", "Times.X"),
        ("ETB$ True", "ETB$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        (
            "RememberAmount$ True",
            "RememberAmount$ True | ChoiceNum$ 1",
        ),
    ] {
        assert!(
            !forge_test_blockers(&HERON.replace(from, to)).is_empty(),
            "{to}"
        );
    }
}
#[test]
fn entirely_illegal_death_target_also_prevents_the_shuffle() {
    let mut sc = game();
    let rat = sc.card(A, Battlefield, "Test Dune Rat");
    let original = sc.card(A, Battlefield, NAME);
    sc.counters(original, CounterKind::PlusOne, 2);
    sc.cards(A, Hand, &["Test Net", "Test Net"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Net")
        .target_object(original)
        .pay()
        .pass_all()
        .target_object(rat)
        .cast("Test Net")
        .target_object(rat)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.count(|ev| matches!(ev, Event::Shuffled { .. })), 0);
}
