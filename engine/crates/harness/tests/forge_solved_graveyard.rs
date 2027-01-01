//! A solved Case grants an ability to the cards in the graveyard as the effect resolves.

use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, players::may_play_from,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CASE: &str = "Name:Test Courier Mystery
ManaCost:0
Types:Enchantment Case
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Score | SVarCompare$ GE2 | IsPresent$ Card.Self+!IsSolved | Execute$ Finish | TriggerDescription$ Text.
SVar:Score:Count$LifeYouGainedThisTurn
SVar:Finish:DB$ AlterAttribute | Defined$ Self | Attributes$ Solved
A:AB$ Animate | Cost$ Sac<1/CARDNAME> | Activation$ Solved | Defined$ ValidGraveyard Creature.YouOwn | staticAbilities$ Recall | SpellDescription$ Text.
SVar:Recall:Mode$ Continuous | EffectZone$ Graveyard | MayPlay$ True | AffectedZone$ Graveyard | Affected$ Card.Self+nonLand
Oracle:Grant them \"You may cast this from the graveyard.\"";
const GAIN: &str = "Name:Test Silver Coin\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Copper Coin\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | Defined$ You | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CAT: &str = "Name:Test Letter Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/1\nOracle:";
const BIRD: &str = "Name:Test Letter Bird\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const DOG: &str = "Name:Test Letter Dog\nManaCost:R\nTypes:Creature Dog\nPT:1/1\nOracle:";
const KILL: &str = "Name:Test Ink Spill\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CASE, GAIN, LOSE, CAT, BIRD, DOG, KILL], &[]),
        2011,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn can_activate(s: &Script, case: ObjectId) -> bool {
    s.options()
        .iter()
        .any(|o| matches!(o,OptionDesc::ActivateAbility { source, .. } if *source == case))
}

fn granted(s: &Script, id: ObjectId) -> bool {
    chars(&s.st, id).abilities.iter().any(|a| a.granted)
}

#[test]
fn solve_counts_earlier_gains_even_when_life_was_later_lost() {
    let mut sc = scene();
    sc.cards(
        A,
        Hand,
        &[
            "Test Silver Coin",
            "Test Copper Coin",
            "Test Courier Mystery",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Silver Coin")
        .pass_all()
        .cast("Test Copper Coin")
        .pass_all()
        .cast("Test Courier Mystery")
        .pass_all();
    let case = s.find(A, Battlefield, "Test Courier Mystery").unwrap();
    let def = s.st.card_def(case);
    let text = def
        .abilities
        .iter()
        .map(|a| card_model::describe::ability_text(def, a))
        .collect::<Vec<_>>()
        .join(" ");
    assert!(
        text.contains("gained 2 or more life")
            && text.contains("Solved —")
            && text
                .to_lowercase()
                .contains("creature cards in your graveyard"),
        "{text}"
    );
    assert!(!can_activate(&s, case));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!can_activate(&s, case));
    s.pass_all();
    assert!(can_activate(&s, case));
}

#[test]
fn sacrifice_first_then_grant_to_the_cards_present_at_resolution_only() {
    let mut sc = scene();
    let case = sc.card(A, Battlefield, "Test Courier Mystery");
    let cat = sc.card(A, Graveyard, "Test Letter Cat");
    let dog = sc.card(A, Graveyard, "Test Letter Dog");
    let bird = sc.card(A, Battlefield, "Test Letter Bird");
    let other = sc.card(B, Graveyard, "Test Letter Cat");
    let noncreature = sc.card(A, Graveyard, "Test Silver Coin");
    sc.cards(A, Hand, &["Test Ink Spill", "Test Ink Spill"]);
    sc.st.objects.get_mut(&case).unwrap().solved = true;
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Letter Cat"));
    s.activate("Test Courier Mystery");
    assert!(s.find(A, Graveyard, "Test Courier Mystery").is_some());
    s.cast("Test Ink Spill").target_object(bird).pass_all();
    assert!(!granted(&s, cat));
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert!(granted(&s, cat) && granted(&s, dog));
    assert!(!granted(&s, other) && !granted(&s, noncreature));
    assert!(!s.can_cast("Test Letter Dog")); // printed cost still required
    s.cast("Test Letter Cat")
        .pass_all()
        .cast("Test Letter Bird")
        .pass_all();
    let new_cat = s.find(A, Battlefield, "Test Letter Cat").unwrap();
    s.cast("Test Ink Spill").target_object(new_cat).pass_all();
    assert!(!s.can_cast("Test Letter Cat"));
    assert!(may_play_from(&s.st, A, dog));
    for _ in 0..10 {
        if s.st.turn.active == B {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(!may_play_from(&s.st, A, dog));
}

#[test]
fn other_designations_grants_or_zones_stay_closed() {
    for bad in [
        CASE.replace("Enchantment Case", "Enchantment"),
        CASE.replace("Activation$ Solved", "Activation$ Suspected"),
        CASE.replace("Count$LifeYouGained", "Count$LifeOppGained"),
        CASE.replace("Creature.YouOwn", "Creature.OppOwn"),
        CASE.replace("EffectZone$ Graveyard", "EffectZone$ Exile"),
        CASE.replace(
            "MayPlay$ True",
            "MayPlay$ True | MayPlayWithoutManaCost$ True",
        ),
        CASE.replace("Card.Self+nonLand", "Card.Self"),
        CASE.replace("AB$ Animate", "AB$ Animate | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
