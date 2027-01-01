//! D-1323. CR 614.12 and 616.1c. The next simultaneous entry.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mirror Ripple";
const RIPPLE:&str="Name:Test Mirror Ripple
ManaCost:0
Types:Instant
A:SP$ Effect | ValidTgts$ Creature.nonLegendary | RememberObjects$ Targeted | ReplacementEffects$ Next | Triggers$ End | SpellDescription$ Text.
SVar:Next:Event$ Moved | Destination$ Battlefield | ValidCard$ Creature,Planeswalker | ReplaceWith$ Imitate | Layer$ Copy | ReplacementResult$ Updated | Description$ Text.
SVar:Imitate:DB$ Clone | Defined$ Remembered | CloneTarget$ ReplacedCard | SubAbility$ Keep
SVar:Keep:DB$ Pump | ImprintCards$ ReplacedCard
SVar:End:Mode$ ChangesZoneAll | CheckSVar$ N | Execute$ Spent | Static$ True
SVar:Spent:DB$ ChangeZone | Origin$ Command | Destination$ Exile | Defined$ Self
SVar:N:Imprinted$Amount
Oracle:Text.";
const MOTH: &str = "Name:Test Glass Moth\nManaCost:0\nTypes:Creature Insect\nPT:1/3\nK:etbCounter:P1P1:2\nOracle:Text.";
const FOX: &str = "Name:Test Leaf Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/1\nOracle:";
const LENS: &str = "Name:Test Lens\nManaCost:0\nTypes:Artifact\nOracle:";
const WALKER: &str =
    "Name:Test Glass Walker\nManaCost:0\nTypes:Planeswalker Gem\nLoyalty:4\nOracle:";
const PAIR:&str="Name:Test Mirror Pair\nManaCost:0\nTypes:Sorcery
A:SP$ Token | TokenScript$ test_g_1_1_mouse | TokenAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MOUSE: &str =
    "Name:Test Mirror Mouse\nManaCost:no cost\nTypes:Creature Mouse\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Mirror Shatter\nManaCost:0\nTypes:Instant
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLONE:&str="Name:Test Empty Mirror\nManaCost:0\nTypes:Creature Illusion\nPT:1/1
K:ETBReplacement:Copy:Find:Optional
SVar:Find:DB$ Clone | Choices$ Creature.Other | ChoiceTitle$ Select a creature | SpellDescription$ Text.\nOracle:Text.";
const LEGEND: &str =
    "Name:Test Famed Bird\nManaCost:0\nTypes:Legendary Creature Bird\nPT:3/2\nOracle:";
fn game() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[RIPPLE, MOTH, FOX, LENS, WALKER, PAIR, KILL, CLONE, LEGEND],
            &[("test_g_1_1_mouse", MOUSE)],
        ),
        1323,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let moth = sc.card(B, Battlefield, "Test Glass Moth");
    sc.counters(moth, CounterKind::PlusOne, 5);
    let fox = sc.card(A, Battlefield, "Test Leaf Fox");
    sc.card(B, Battlefield, "Test Famed Bird");
    sc.cards(
        A,
        Hand,
        &[
            NAME,
            NAME,
            "Test Lens",
            "Test Glass Walker",
            "Test Mirror Pair",
            "Test Mirror Pair",
            "Test Mirror Shatter",
            "Test Empty Mirror",
            "Test Leaf Fox",
        ],
    );
    let s = Script::new(sc.build());
    (s, moth, fox)
}
fn reflect(s: &mut Script, id: ObjectId) {
    s.cast(NAME);
    assert_eq!(s.options().len(), 2);
    s.target_object(id).pay().pass_all();
}
fn moth_copy(s: &Script, id: ObjectId) {
    assert_eq!(chars(&s.st, id).name, "Test Glass Moth");
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 0);
}
#[test]
fn two_tokens_share_one_replacement_and_an_artifact_does_not_use_it_up() {
    let (mut s, moth, _) = game();
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    for w in [
        "nonlegendary creature",
        "the next time",
        "or planeswalkers",
        "as copies",
        "this turn",
    ] {
        assert!(text.contains(w), "{text}");
    }
    reflect(&mut s, moth);
    s.cast("Test Lens").pay().pass_all();
    assert_eq!(s.st.lasting.len(), 1);
    s.cast("Test Mirror Pair").pay().pass_all();
    let first =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|id| s.st.object(*id).is_token)
            .collect::<Vec<_>>();
    assert_eq!(first.len(), 2);
    for id in first {
        moth_copy(&s, id);
    }
    assert!(s.st.lasting.is_empty());
    s.cast("Test Mirror Pair").pay().pass_all();
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| chars(&s.st, id).name == "Test Mirror Mouse")
            .count(),
        2
    );
}
#[test]
fn a_model_destroyed_after_resolution_still_applies_to_a_planeswalker_after_reload() {
    let (mut s, moth, _) = game();
    reflect(&mut s, moth);
    s.cast("Test Mirror Shatter")
        .target_object(moth)
        .pay()
        .pass_all();
    assert!(!s.st.still_there(moth));
    for p in [A, B] {
        let v = player_view(&s.st, p);
        assert!(v.lasting[0].copy_lki.is_some());
        assert!(v.lasting[0].about.is_none());
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Glass Walker").pay().pass_all();
        let id = g.find(A, Battlefield, "Test Glass Walker").unwrap();
        moth_copy(g, id);
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn the_last_copy_effect_wins_and_determines_the_entry_abilities() {
    for first in [0, 1] {
        let (mut s, moth, fox) = game();
        reflect(&mut s, moth);
        reflect(&mut s, fox);
        let key = s.st.lasting[first].id;
        s.cast("Test Leaf Fox").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "first copy",
                |_, o| matches!(o,OptionDesc::Lasting{id,..}if *id==key),
            );
            let id = *g.st.zones.battlefield.last().unwrap();
            if first == 0 {
                assert_eq!(chars(&g.st, id).name, "Test Leaf Fox");
                assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 0);
            } else {
                moth_copy(g, id);
            }
            assert!(g.st.lasting.is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&saved.st));
    }
}
#[test]
fn replacing_an_optional_clone_first_removes_its_printed_copy_ability() {
    let (mut s, moth, _) = game();
    reflect(&mut s, moth);
    s.cast("Test Empty Mirror").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("ongoing copy", |_, o| {
        matches!(o, OptionDesc::Lasting { .. })
    });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    moth_copy(&s, s.find(A, Battlefield, "Test Empty Mirror").unwrap());
}
#[test]
fn illegal_target_cancels_the_entire_spell() {
    let (mut s, moth, _) = game();
    s.cast(NAME)
        .target_object(moth)
        .pay()
        .cast("Test Mirror Shatter")
        .target_object(moth)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.lasting.is_empty());
    s.cast("Test Glass Walker").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Glass Walker").unwrap();
    assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
}
#[test]
fn changed_recipient_copy_layer_or_expiration_stays_blocked() {
    for (before, after) in [
        ("Creature.nonLegendary", "Creature"),
        ("Imprinted$Amount", "Remembered$Amount"),
        ("CloneTarget$ ReplacedCard", "CloneTarget$ Targeted"),
        ("Layer$ Copy", "Layer$ Other"),
        ("Static$ True", "Static$ False"),
        ("ValidCard$ Creature,Planeswalker", "ValidCard$ Creature"),
    ] {
        assert!(
            !forge_test_blockers(&RIPPLE.replace(before, after)).is_empty(),
            "{before}"
        );
    }
}
