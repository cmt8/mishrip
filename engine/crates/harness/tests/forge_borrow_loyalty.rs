//! D-1381. See docs/rules-notes/d1381-borrow-loyalty.md.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const STUDENT: &str = "Name:Test Wind Student\nManaCost:3\nTypes:Planeswalker Toy\nLoyalty:5\n\
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Planeswalker.Other | GainsValidAbilities$ Activated.Loyalty | Description$ Text.\n\
A:AB$ Draw | Cost$ AddCounter<2/LOYALTY> | NumCards$ 2 | SubAbility$ Bury | Planeswalker$ True | SpellDescription$ Text.\n\
SVar:Bury:DB$ ChangeZone | Origin$ Battlefield,Hand | Destination$ Exile | DefinedPlayer$ Player.Opponent | ChangeType$ Card | ChangeNum$ 1 | Mandatory$ True\n\
A:AB$ LosesGame | Cost$ SubCounter<5/LOYALTY> | Defined$ Player.Opponent+controlsLegendary.Creature_EQ0+controlsPlaneswalker_LE0 | Planeswalker$ True | Ultimate$ True | SpellDescription$ Text.\nOracle:Text.";
const TEACHER: &str = "Name:Test Wind Teacher\nManaCost:2\nTypes:Planeswalker Toy\nLoyalty:4\n\
A:AB$ GainLife | Cost$ SubCounter<2/LOYALTY> | LifeAmount$ 3 | Planeswalker$ True | SpellDescription$ Text.\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ T | Produced$ R | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Hard Lesson\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LEGEND: &str =
    "Name:Test Wind Friend\nManaCost:1\nTypes:Legendary Creature Frog\nPT:1/1\nOracle:";
const RELIC: &str = "Name:Test Wind Relic\nManaCost:1\nTypes:Legendary Artifact\nOracle:";
const SHIELD: &str = "Name:Test Wind Wall\nManaCost:1\nTypes:Creature Wall\nPT:0/3\n\
R:Event$ GameLoss | ActiveZones$ Battlefield | ValidPlayer$ You | Layer$ CantHappen | Description$ Text.\n\
R:Event$ GameWin | ActiveZones$ Battlefield | ValidPlayer$ Opponent | Layer$ CantHappen | Secondary$ True | Description$ Text.\nOracle:Text.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[STUDENT, TEACHER, KILL, LEGEND, RELIC, SHIELD], &[]),
        1381,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, "Test Wind Student");
    sc.counters(id, K::LOYALTY, 5);
    (sc, id)
}
fn teacher(sc: &mut Scenario, player: PlayerId) -> ObjectId {
    let id = sc.card(player, Battlefield, "Test Wind Teacher");
    sc.counters(id, K::LOYALTY, 4);
    id
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("printed ability",|_,o| matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.gained_from.is_none() && ability.index==index));
}
#[test]
fn borrow_only_loyalty_pay_on_recipient_and_keep_activation_without_donor() {
    let (mut sc, id) = scene();
    let donor = teacher(&mut sc, B);
    let other = teacher(&mut sc, A);
    sc.card(A, Hand, "Test Hard Lesson");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("loyalty abilities of other planeswalkers")
            && text.contains("legendary creature or a planeswalker"),
        "{text}"
    );
    let gained = || {
        chars(&s.st, id)
            .abilities
            .iter()
            .filter_map(|a| a.gained_from)
            .collect::<Vec<_>>()
    };
    assert_eq!(gained(), vec![donor.0, other.0]);
    s.pick("borrow",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.gained_from==Some(donor.0)));
    assert_eq!(s.st.object(id).counters_of(K::LOYALTY), 3);
    assert_eq!(s.st.object(donor).counters_of(K::LOYALTY), 4);
    s.cast("Test Hard Lesson")
        .target_object(donor)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 43);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    assert!(
        !chars(&s.st, id)
            .abilities
            .iter()
            .any(|a| a.gained_from == Some(donor.0))
    );
    activate(&mut s, other, 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
}
#[test]
fn apnap_choosers_see_public_choices_only_before_one_exile() {
    let (mut sc, id) = scene();
    let private = sc.card(B, Hand, "Test Hard Lesson");
    let land = sc.card(B, Battlefield, "Forest");
    let stolen = sc.card(B, Battlefield, "Test Wind Friend");
    sc.st.objects.get_mut(&stolen).unwrap().controller = C;
    let last = sc.card(D, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert_eq!(s.kind(), ChoiceKind::ExileHandOrPermanent);
    assert_eq!(s.who(), B);
    assert!(s.options().contains(&OptionDesc::Card { card: land }));
    assert!(!s.options().contains(&OptionDesc::Card { card: stolen }));
    s.pick("hand", |_, o| *o == OptionDesc::Card { card: private });
    assert_eq!(s.who(), C);
    assert_eq!(player_view(&s.st, C).public_choices, vec![(B, vec![])]);
    s.pick("stolen", |_, o| *o == OptionDesc::Card { card: stolen });
    assert_eq!(s.who(), D);
    assert_eq!(
        player_view(&s.st, D).public_choices,
        vec![(B, vec![]), (C, vec![stolen])]
    );
    assert_eq!(s.st.object(stolen).zone, Battlefield);
    assert_eq!(s.st.object(private).zone, Hand);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("land", |_, o| *o == OptionDesc::Card { card: last });
        assert!(g.find(B, Exile, "Test Wind Friend").is_some());
        assert!(g.find(B, Exile, "Test Hard Lesson").is_some());
        assert!(g.find(D, Exile, "Forest").is_some());
        assert_eq!(g.st.object(land).zone, Battlefield);
    }
    assert_eq!(saved.st.state_hash(), s.st.state_hash());
}
#[test]
fn opponents_with_nothing_to_exile_are_skipped() {
    let (sc, id) = scene();
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
}
#[test]
fn legendary_creatures_and_ordinary_walkers_protect_but_legendary_artifacts_do_not() {
    let (mut sc, id) = scene();
    sc.card(B, Battlefield, "Test Wind Friend");
    teacher(&mut sc, C);
    sc.card(D, Battlefield, "Test Wind Relic");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 3);
    s.pass_all();
    assert!(s.st.in_game(A) && s.st.in_game(B) && s.st.in_game(C));
    assert!(!s.st.in_game(D));
}
#[test]
fn recheck_at_resolution_and_respect_loss_prohibitions() {
    let (mut sc, id) = scene();
    let legend = sc.card(B, Battlefield, "Test Wind Friend");
    sc.card(C, Battlefield, "Test Wind Wall");
    sc.card(A, Hand, "Test Hard Lesson");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 3);
    s.cast("Test Hard Lesson")
        .target_object(legend)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.in_game(A) && s.st.in_game(C));
    assert!(!s.st.in_game(B) && !s.st.in_game(D));
}
#[test]
fn unrecognized_filters_and_optional_or_multicard_exiles_are_rejected() {
    for text in [
        STUDENT.replace("Activated.Loyalty", "Activated.Loyalty+Tap"),
        STUDENT.replace("Mandatory$ True", "Mandatory$ False"),
        STUDENT.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        STUDENT.replace("controlsPlaneswalker_LE0", "controlsPlaneswalker_LE1"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
