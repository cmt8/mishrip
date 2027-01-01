//! D-2569. Exile two creature cards before applying a copy replacement.
use card_model::CounterKind;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SHAPE:&str="Name:Test Splicer
ManaCost:0
Types:Creature Shapeshifter
PT:0/0
K:ETBReplacement:Copy:Pick:Optional
SVar:Pick:DB$ ChooseCard | Defined$ You | Amount$ 2 | ChoiceZone$ Graveyard | Choices$ Creature | RememberChosen$ True | ConditionCheckSVar$ Available | ConditionSVarCompare$ GE2 | ChoiceTitle$ Select two | SubAbility$ Pay
SVar:Pay:DB$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card.IsRemembered | ConditionCheckSVar$ Left | ConditionSVarCompare$ EQ2 | RememberChanged$ True | ForgetOtherRemembered$ True | SubAbility$ Model
SVar:Model:DB$ ChooseCard | ChoiceTitle$ Pick the model | Choices$ Creature.IsRemembered | ChoiceZone$ Exile | Mandatory$ True | Amount$ 1 | Defined$ You | ForgetChosen$ True | ConditionCheckSVar$ Left | ConditionSVarCompare$ EQ2 | SubAbility$ Bonus
SVar:Bonus:DB$ PutCounter | ETB$ True | Defined$ Self | CounterType$ P1P1 | CounterNum$ Force | ConditionCheckSVar$ Left | ConditionSVarCompare$ EQ1 | SubAbility$ Shape
SVar:Shape:DB$ Clone | Defined$ ChosenCard | ConditionCheckSVar$ Left | ConditionSVarCompare$ EQ1 | SubAbility$ Done
SVar:Done:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True
SVar:Available:Count$ValidGraveyard Creature
SVar:Left:Remembered$Amount
SVar:Force:Remembered$CardPower
Oracle:Text.";
const CAT: &str =
    "Name:Test Spot\nManaCost:1\nTypes:Creature Cat\nPT:2/1\nK:etbCounter:P1P1:2\nOracle:Text.";
const FISH: &str = "Name:Test Ray\nManaCost:3\nTypes:Creature Fish\nPT:4/4\nOracle:Text.";
const PUP: &str = "Name:Test Pup\nManaCost:0\nTypes:Creature Dog\nPT:-2/2\nOracle:Text.";
const STAR: &str = "Name:Test Herd\nManaCost:3\nTypes:Creature Goat\nPT:*/3\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | Description$ Text.\nSVar:X:Count$ValidGraveyard Creature\nOracle:Text.";
const MIRROR: &str = "Name:Test Mirror\nManaCost:2\nTypes:Creature Shapeshifter\nPT:1/1\nK:ETBReplacement:Copy:Turn:Optional\nSVar:Turn:DB$ Clone | Choices$ Creature.Other | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Rescue\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const CALL: &str = "Name:Test Recover\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature | GainControl$ True | SpellDescription$ Text.\nOracle:Put target creature card from a graveyard onto the battlefield under your control.";
fn scene() -> Scenario {
    let mut s = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SHAPE, CAT, FISH, PUP, STAR, MIRROR, RISE, CALL], &[]),
        2569,
    );
    s.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        s.library(p, "Forest", 12);
    }
    s
}
fn reload(g: &mut Script) {
    let st = load_json(&save_json(&g.st)).unwrap();
    assert_eq!(g.decision(), Script::new(st.clone()).decision());
    g.st = st;
}
fn choose(g: &mut Script, id: ObjectId) {
    g.pick("choose a card", |_, o| *o == OptionDesc::Card { card: id });
}
fn pair(g: &mut Script, ids: [ObjectId; 2]) {
    assert!(matches!(g.kind(), ChoiceKind::AsEnters { .. }));
    reload(g);
    g.pick("exile two", |_, o| *o == OptionDesc::Accept);
    assert_eq!(g.who(), A);
    assert_eq!(g.kind(), ChoiceKind::ExileFromGraveyard);
    reload(g);
    let selections = ids.map(|card| {
        g.options()
            .iter()
            .position(|o| *o == OptionDesc::Card { card })
            .unwrap()
    });
    let before = save_json(&g.st);
    for bad in [vec![], vec![selections[0]], vec![selections[1]; 2]] {
        assert!(engine_core::step(&mut g.st, Response::Pick(bad)).is_err());
        assert_eq!(before, save_json(&g.st));
    }
    g.respond(Response::Pick(selections.to_vec()));
    assert_eq!(g.who(), A);
    assert_eq!(g.kind(), ChoiceKind::ChooseCopyModel);
    reload(g);
    assert_eq!(g.options().len(), 2);
    assert!(ids.iter().all(|id| !g.st.objects.contains_key(id)));
}
fn cast(mut s: Scenario) -> Script {
    s.card(A, Hand, "Test Splicer");
    let mut game = Script::new(s.build());
    game.cast("Test Splicer").pass_all();
    game
}
fn stats(g: &Script, name: &str, power: i32, counters: u32) {
    let id = g.find(A, Battlefield, "Test Splicer").unwrap();
    let c = chars(&g.st, id);
    assert_eq!((c.name.as_str(), c.power), (name, Some(power)));
    assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), counters);
    g.st.check_invariants().unwrap();
}

#[test]
fn copy_the_selected_new_object_and_add_its_own_entry_counters_too() {
    for cat in [true, false] {
        let mut s = scene();
        let duplicate = s.card(A, Exile, "Test Spot");
        s.card(B, Graveyard, "Forest");
        let spot = s.card(A, Graveyard, "Test Spot");
        let ray = s.card(B, Graveyard, "Test Ray");
        let mut g = cast(s);
        pair(&mut g, [ray, spot]);
        assert!(!g.options().contains(&OptionDesc::Card { card: duplicate }));
        assert!(g.find(A, Battlefield, "Test Splicer").is_none());
        let id = if cat {
            g.st.zones
                .exile
                .iter()
                .copied()
                .find(|&id| id != duplicate && g.name(id) == "Test Spot")
                .unwrap()
        } else {
            g.find(B, Exile, "Test Ray").unwrap()
        };
        choose(&mut g, id);
        if cat {
            stats(&g, "Test Spot", 8, 6);
        } else {
            stats(&g, "Test Ray", 6, 2);
        }
    }
}

#[test]
fn the_other_cards_power_is_read_in_exile_and_floored_at_zero() {
    for (other, bonus) in [("Test Herd", 1), ("Test Pup", 0)] {
        let mut s = scene();
        s.card(B, Graveyard, "Test Spot");
        let ray = s.card(B, Graveyard, "Test Ray");
        let power = s.card(B, Graveyard, other);
        let mut g = cast(s);
        if other == "Test Herd" {
            assert_eq!(chars(&g.st, power).power, Some(3));
        }
        pair(&mut g, [power, ray]);
        let model = g.find(B, Exile, "Test Ray").unwrap();
        choose(&mut g, model);
        stats(&g, "Test Ray", 4 + bonus, bonus as u32);
    }
}

#[test]
fn declining_another_copy_retains_the_bonus_but_taking_it_supersedes_it() {
    for again in [true, false] {
        let mut s = scene();
        let target = s.card(B, Battlefield, "Test Spot");
        let mirror = s.card(A, Graveyard, "Test Mirror");
        let ray = s.card(B, Graveyard, "Test Ray");
        let mut g = cast(s);
        pair(&mut g, [mirror, ray]);
        let id = g.find(A, Exile, "Test Mirror").unwrap();
        choose(&mut g, id);
        assert!(matches!(g.kind(), ChoiceKind::AsEnters { .. }));
        reload(&mut g);
        if again {
            choose(&mut g, target);
            stats(&g, "Test Spot", 4, 2);
        } else {
            g.pick("decline", |_, o| *o == OptionDesc::Decline);
            stats(&g, "Test Mirror", 5, 4);
        }
    }
}

#[test]
fn an_unpaid_entry_keeps_both_graveyards_untouched() {
    for two in [true, false] {
        let mut s = scene();
        let spot = s.card(A, Graveyard, "Test Spot");
        if two {
            s.card(B, Graveyard, "Test Ray");
        }
        s.card(B, Graveyard, "Forest");
        let mut g = cast(s);
        if two {
            g.pick("decline", |_, o| *o == OptionDesc::Decline);
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.find(A, Graveyard, "Test Splicer").is_some());
        assert!(g.st.objects.contains_key(&spot));
        assert!(g.st.zones.exile.is_empty());
    }
}

#[test]
fn the_entrant_and_other_simultaneous_moves_cannot_pay() {
    for reverse in [true, false] {
        let mut s = scene();
        s.card(A, Hand, "Test Rescue");
        let mut group = ["Test Ray", "Test Splicer", "Test Spot"];
        if reverse {
            group.reverse();
        }
        s.cards(A, Graveyard, &group);
        let keep = s.card(B, Graveyard, "Test Herd");
        let mut g = Script::new(s.build());
        g.cast("Test Rescue").pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.find(A, Graveyard, "Test Splicer").is_some());
        assert!(g.find(A, Battlefield, "Test Spot").is_some());
        assert!(g.find(A, Battlefield, "Test Ray").is_some());
        assert!(g.st.objects.contains_key(&keep));
        assert!(g.st.zones.exile.is_empty());
    }
}

#[test]
fn require_every_link_and_reject_extra_effects() {
    assert!(forge_test_blockers(SHAPE).is_empty());
    for (from, to) in [
        ("ValidGraveyard Creature", "ValidGraveyard Creature.YouOwn"),
        ("GE2", "GE1"),
        ("Amount$ 2", "Amount$ 3"),
        ("Card.IsRemembered", "Card"),
        ("Destination$ Exile", "Destination$ Hand"),
        ("RememberChanged$ True", "RememberChanged$ False"),
        ("Mandatory$ True", "Mandatory$ False"),
        ("ForgetChosen$ True", "ForgetChosen$ False"),
        ("CounterType$ P1P1", "CounterType$ CHARGE"),
        ("ETB$ True", "ETB$ False"),
        ("CardPower", "CardToughness"),
        ("Defined$ ChosenCard", "Defined$ Remembered"),
        (
            "ClearChosenCard$ True",
            "ClearChosenCard$ True | SubAbility$ Pick",
        ),
        ("DB$ Clone", "DB$ Clone | AddKeywords$ Flying"),
    ] {
        assert!(
            !forge_test_blockers(&SHAPE.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
#[test]
fn the_entering_controller_chooses_even_for_an_opponents_card() {
    let mut s = scene();
    let card = s.card(B, Graveyard, "Test Splicer");
    let cat = s.card(B, Graveyard, "Test Spot");
    let ray = s.card(A, Graveyard, "Test Ray");
    s.card(A, Hand, "Test Recover");
    let mut g = Script::new(s.build());
    g.cast("Test Recover").target_object(card).pass_all();
    assert_eq!(g.who(), A);
    pair(&mut g, [ray, cat]);
    let model = g.find(B, Exile, "Test Spot").unwrap();
    choose(&mut g, model);
    let id = g.find(B, Battlefield, "Test Splicer").unwrap();
    assert_eq!(chars(&g.st, id).controller, A);
    assert_eq!(chars(&g.st, id).power, Some(8));
    assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 6);
    g.st.check_invariants().unwrap();
}
