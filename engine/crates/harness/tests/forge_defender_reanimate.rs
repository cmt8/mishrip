//! D-2172. See docs/rules-notes/d2172-defender-reanimate.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const RIDER: &str = "Name:Test Frost Herald\nManaCost:1\nTypes:Legendary Creature Human\nPT:3/3\n\
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Call | TriggerDescription$ Text.\n\
SVar:Call:DB$ ChooseCard | Defined$ TriggeredDefendingPlayer | Mandatory$ True | ChoiceZone$ Graveyard | Choices$ Creature.YouOwn+nonLegendary | AILogic$ WorstCard | SubAbility$ Return\n\
SVar:Return:DB$ ChangeZone | Origin$ Graveyard | Defined$ ChosenCard | Destination$ Battlefield | WithCountersType$ P1P1 | StaticEffect$ Shape\n\
SVar:Shape:Mode$ Continuous | Affected$ Card.IsRemembered | AddType$ Spirit\nOracle:Text.";
const CAT: &str = "Name:Test Frost Cat\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Frost Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nOracle:";
const WATCH: &str = "Name:Test Frost Watch\nManaCost:1\nTypes:Artifact\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Spirit.YouCtrl | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const WALKER: &str = "Name:Test Frost Walker\nManaCost:2\nTypes:Legendary Planeswalker Guide\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

fn scene(walker: bool, enabled: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RIDER, CAT, FOX, WATCH, WALKER], &[]),
        2172,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, "Test Frost Watch");
    let attacker = sc.card(A, Battlefield, "Test Frost Herald");
    let planeswalker = sc.card(B, Battlefield, "Test Frost Walker");
    sc.counters(planeswalker, CounterKind::LOYALTY, 4);
    sc.cards(A, Graveyard, &["Forest", "Test Frost Herald"]);
    sc.card(B, Graveyard, "Test Frost Cat");
    if enabled {
        sc.cards(A, Graveyard, &["Test Frost Cat", "Test Frost Fox"]);
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("defending player chooses a nonlegendary creature card")
            && text.contains("additional +1/+1 counter")
            && text.contains("a Spirit"),
        "{text}"
    );
    let attack = if walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: C,
        }
    };
    s.pass_all().pick("attack", |_, o| *o == attack).pass_all();
    s
}

#[test]
fn cr_508_5_defender_picks_on_resolution_and_the_creature_already_has_its_new_subtype() {
    for walker in [true, false] {
        let mut s = scene(walker, true);
        assert_eq!(
            s.kind(),
            ChoiceKind::ChooseFrom {
                owner: A,
                zone: Graveyard
            }
        );
        assert_eq!(s.who(), if walker { B } else { C });
        assert_eq!(s.options().len(), 2);
        let card = s.find(A, Graveyard, "Test Frost Cat").unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick("return", |_, o| *o == OptionDesc::Card { card });
            let entered = g.find(A, Battlefield, "Test Frost Cat").unwrap();
            let c = chars(&g.st, entered);
            assert!(c.has_subtype("Cat") && c.has_subtype("Spirit"));
            assert_eq!(c.power, Some(2));
            assert_eq!(g.st.object(entered).counters_of(CounterKind::PlusOne), 1);
            assert_eq!(g.st.combat.as_ref().unwrap().attackers.len(), 1);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 42);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn empty_pool_leaves_everything_in_place() {
    let s = scene(false, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.graveyards[A.index()].len(), 2);
}
#[test]
fn reject_different_filters_and_entry_instructions() {
    for bad in [
        RIDER.replace("nonLegendary", "Legendary"),
        RIDER.replace("Mandatory$ True", "Mandatory$ False"),
        RIDER.replace(
            "WithCountersType$ P1P1",
            "WithCountersType$ P1P1 | Tapped$ True",
        ),
        RIDER.replace("Spirit", "ExtraMystery"),
        RIDER.replace("Card.IsRemembered", "Card.Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
