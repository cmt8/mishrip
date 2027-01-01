//! D-1714. See docs/rules-notes/d1714-defender-graveyard.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RIDER: &str = "Name:Test Tulip Rider\nManaCost:2\nTypes:Creature Scout\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Collect | TriggerDescription$ Text.\n\
 SVar:Collect:DB$ ChooseCard | Defined$ TriggeredDefendingPlayer | Mandatory$ True | Choices$ Card.YouOwn+nonLand | ChoiceZone$ Graveyard | RememberChosen$ True | SubAbility$ Move\n\
 SVar:Move:DB$ ChangeZone | Origin$ Graveyard | Defined$ ChosenCard | Destination$ Hand | SubAbility$ Improve\n\
 SVar:Improve:DB$ Pump | NumAtt$ +M | Defined$ Self | SubAbility$ Clear\n\
 SVar:M:Remembered$CardManaCost\n\
 SVar:Clear:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True\nOracle:Text.";
const HILL: &str = "Name:Test Cloud Hill\nManaCost:5\nTypes:Artifact\nOracle:Text.";
const GUIDE: &str = "Name:Test Book Guide\nManaCost:3\nTypes:Legendary Planeswalker Guide\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Stumble\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SIGN: &str = "Name:Test Sand Sign\nManaCost:0\nTypes:Artifact\nK:Flash\nT:Mode$ ChangesZone | Phase$ Declare Attackers | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Turn | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Turn:DB$ ChangeCombatants | ValidTgts$ Creature.attacking | Attacking$ True\nOracle:Flash";

fn scene(walker: bool, enabled: bool) -> (Script, ObjectId) {
    assert!(
        forge_test_blockers(RIDER).is_empty(),
        "{:?}",
        forge_test_blockers(RIDER)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RIDER, HILL, GUIDE, KILL, SIGN], &[]),
        1714,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Island", 9);
    }
    sc.cards(A, Hand, &["Test Stumble", "Test Sand Sign"]);
    sc.card(B, Graveyard, "Test Cloud Hill");
    sc.card(C, Graveyard, "Test Cloud Hill");
    sc.card(A, Graveyard, "Forest");
    if enabled {
        sc.cards(A, Graveyard, &["Test Cloud Hill", "Test Book Guide"]);
    }
    let attacker = sc.card(A, Battlefield, "Test Tulip Rider");
    let planeswalker = sc.card(B, Battlefield, "Test Book Guide");
    sc.counters(planeswalker, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("defending player chooses a nonland card in your graveyard")
            && text.contains("mana value"),
        "{text}"
    );
    s.pass_all().pass_all();
    let attack = if walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: B,
        }
    };
    s.pick("attack", |_, o| *o == attack);
    (s, attacker)
}

#[test]
fn defender_picks_on_resolution_and_power_uses_the_returned_cards_value() {
    for walker in [false, true] {
        let (mut s, attacker) = scene(walker, true);
        s.pass_all();
        assert_eq!(
            (s.kind(), s.who()),
            (
                ChoiceKind::ChooseFrom {
                    owner: A,
                    zone: Graveyard
                },
                B
            )
        );
        assert_eq!(s.options().len(), 2);
        let card = s.find(A, Graveyard, "Test Cloud Hill").unwrap();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("return", |_, o| *o == OptionDesc::Card { card });
            assert!(g.find(A, Hand, "Test Cloud Hill").is_some());
            assert!(g.find(A, Graveyard, "Test Book Guide").is_some());
            let after = chars(&g.st, attacker);
            assert_eq!((after.power, after.toughness), (Some(7), Some(3)));
        }
        assert_eq!(&s.events[mark..], saved.events);
        for _ in 0..24 {
            if s.st.turn.active != A {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => {
                    s.pass_all();
                }
                _ => {
                    s.respond(Response::Pick(vec![]));
                }
            }
        }
        assert_ne!(s.st.turn.active, A);
        assert_eq!(chars(&s.st, attacker).power, Some(2));
    }
}

#[test]
fn the_last_defender_can_return_the_attacker_itself() {
    let (mut s, attacker) = scene(false, true);
    s.cast("Test Sand Sign")
        .pass_all()
        .target_object(attacker)
        .pass_all()
        .pick("redirect", |_, o| *o == OptionDesc::Accept)
        .pick("defender", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: C,
            }
        })
        .cast("Test Stumble")
        .target_object(attacker)
        .pass_all()
        .pass_all();
    // The two prior cards, the attacker and the resolved instant.
    assert_eq!((s.who(), s.options().len()), (C, 4));
    let card = s.find(A, Graveyard, "Test Tulip Rider").unwrap();
    s.pick("rider", |_, o| *o == OptionDesc::Card { card });
    assert!(s.find(A, Hand, "Test Tulip Rider").is_some());
}

#[test]
fn no_nonland_means_no_choice_and_no_power_increase() {
    let (mut s, attacker) = scene(false, false);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(chars(&s.st, attacker).power, Some(2));
    assert!(s.find(A, Graveyard, "Forest").is_some());
}

#[test]
fn mismatched_chooser_zone_power_and_chain_stay_blocked() {
    for bad in [
        RIDER.replace("TriggeredDefendingPlayer", "You"),
        RIDER.replace("YouOwn", "OppOwn"),
        RIDER.replace("ChoiceZone$ Graveyard", "ChoiceZone$ Hand"),
        RIDER.replace("Mandatory$ True", "Mandatory$ False"),
        RIDER.replace("Destination$ Hand", "Destination$ Exile"),
        RIDER.replace("Remembered$CardManaCost", "Remembered$CardPower"),
        RIDER.replace("NumAtt$ +M", "NumAtt$ -M"),
        RIDER.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
        RIDER.replace("Defined$ Self", "Defined$ Self | Duration$ Permanent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn self_color_definition_works_outside_play_and_before_other_color_changes() {
    use card_model::{Color, color_identity};
    let all = HILL.replace("Oracle:Text.","S:Mode$ Continuous | Affected$ Card.Self | CharacteristicDefining$ True | SetColor$ All | Description$ Text.\nOracle:Text.");
    let ink = "Name:Test Ink Mist\nManaCost:3\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact | SetColor$ Blue | Description$ Text.\nOracle:Text.";
    assert!(
        forge_test_blockers(&all).is_empty(),
        "{:?}",
        forge_test_blockers(&all)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&all, ink], &[]),
        1714,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    let hand = sc.card(A, Hand, "Test Cloud Hill");
    let field = sc.card(A, Battlefield, "Test Cloud Hill");
    sc.card(A, Battlefield, "Test Ink Mist");
    let s = Script::new(sc.build());
    assert_eq!(chars(&s.st, hand).colors, Color::ALL);
    assert_eq!(color_identity(s.st.card_def(hand)), Color::ALL);
    assert_eq!(chars(&s.st, field).colors, [Color::Blue]);
    assert!(
        rules_text(s.st.card_def(hand))
            .join(" ")
            .contains("all colors")
    );
    for bad in [
        all.replace("Card.Self", "Artifact"),
        all.replace("SetColor$ All", "SetColor$ All | Condition$ Metalcraft"),
        all.replace("Types:Artifact", "Types:Artifact\nK:Devoid"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
