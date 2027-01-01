//! D-298. Invented cards. CR 400.10, 408, 702.124, 903.9b.
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FLAG: &str = "Name:Test Valley Signal\nManaCost:no cost\nTypes:Land\n\
    A:AB$ ChangeZone | Cost$ T Sac<1/CARDNAME> | ChangeType$ Card.IsCommander+YouOwn | ChangeNum$ 1 | Mandatory$ True | Origin$ Command | Destination$ Hand | Hidden$ True | SubAbility$ Gain | SpellDescription$ Text.\n\
    SVar:Gain:DB$ GainLife | LifeAmount$ 2\nOracle:Put your commander into your hand from the command zone. You gain 2 life.";
const CAPTAIN: &str = "Name:Test Hill Captain\nManaCost:0\nTypes:Legendary Creature Human\nPT:2/3\nK:Partner\nOracle:Partner";
const PILOT: &str = "Name:Test Hill Pilot\nManaCost:0\nTypes:Legendary Creature Fox\nPT:1/2\nK:Partner\nOracle:Partner";

fn scene() -> Scenario {
    let cat = forge_test_catalog(&[FLAG, CAPTAIN, PILOT], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 298);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Zone::Battlefield, "Test Valley Signal");
    sc.commander(B, Zone::Command, "Test Hill Captain");
    sc.card(A, Zone::Command, "Forest");
    sc
}

#[test]
fn the_owner_selects_one_of_two_at_resolution_then_chooses_the_replacement() {
    for take in [true, false] {
        let mut sc = scene();
        let captain = sc.commander(A, Zone::Command, "Test Hill Captain");
        let pilot = sc.commander(A, Zone::Command, "Test Hill Pilot");
        let mut s = Script::new(sc.build());
        let ci = s.st.object(pilot).card_instance;
        s.activate("Test Valley Signal").pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Zone::Graveyard, "Test Valley Signal").is_some());
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.who(), A);
        assert_eq!(
            s.options(),
            &[
                OptionDesc::Card { card: captain },
                OptionDesc::Card { card: pilot }
            ]
        );
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot });
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), A);
        let r = if take {
            OptionDesc::Decline
        } else {
            OptionDesc::Accept
        };
        s.pick("commander choice", |_, o| *o == r);
        let z = if take { Zone::Hand } else { Zone::Command };
        let id = s.find(A, z, "Test Hill Pilot").unwrap();
        assert_ne!(id, pilot);
        assert_eq!(s.st.object(id).card_instance, ci);
        assert!(s.st.is_commander(id));
        assert_eq!(s.st.player(A).life, 42);
        assert_eq!(s.st.object(captain).zone, Zone::Command);
        if take {
            s.cast("Test Hill Pilot").pass_all();
            assert!(!s.st.player(A).commander_casts.contains_key(&ci));
            assert!(s.find(A, Zone::Battlefield, "Test Hill Pilot").is_some());
        }
    }
}

#[test]
fn a_single_eligible_commander_needs_only_the_replacement_choice() {
    let mut sc = scene();
    sc.commander(A, Zone::Command, "Test Hill Captain");
    sc.commander(A, Zone::Battlefield, "Test Hill Pilot");
    let mut s = Script::new(sc.build());
    s.activate("Test Valley Signal").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.pick("into hand", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Zone::Hand, "Test Hill Captain").is_some());
    assert!(s.find(B, Zone::Command, "Test Hill Captain").is_some());
}

#[test]
fn no_eligible_commander_still_finishes_the_ability() {
    let mut sc = scene();
    sc.commander(A, Zone::Hand, "Test Hill Pilot");
    let mut s = Script::new(sc.build());
    s.activate("Test Valley Signal").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.player(A).life, 42);
    assert!(s.find(B, Zone::Command, "Test Hill Captain").is_some());
    assert!(s.find(A, Zone::Command, "Forest").is_some());
}

#[test]
fn unrelated_or_ambiguous_command_zone_actions_stay_blocked() {
    for bad in [
        FLAG.replace("IsCommander+YouOwn", "IsCommander"),
        FLAG.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        FLAG.replace("Hidden$ True", "Hidden$ False"),
        FLAG.replace("Mandatory$ True", "Mandatory$ False"),
        FLAG.replace("Origin$ Command", "Origin$ Exile"),
        FLAG.replace("Hidden$ True", "Hidden$ True | Chooser$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-647. CR 603.7c, 903.8. Putting a commander on the
// battlefield does not count as casting it from the command zone.
const HERALD: &str = "Name:Test Summit Herald\nManaCost:0\nTypes:Creature Bird\nPT:2/2\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Summon | OptionalDecider$ You | TriggerDescription$ Text.\n\
SVar:Summon:DB$ ChangeZone | Origin$ Command | Destination$ Battlefield | Hidden$ True | Mandatory$ True | ChangeNum$ 1 | ChangeType$ Card.IsCommander+YouOwn | RememberChanged$ True | SubAbility$ Speed\n\
SVar:Speed:DB$ Animate | Defined$ Remembered | Keywords$ Haste | Duration$ Permanent | SubAbility$ Wait\n\
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Away | RememberObjects$ RememberedLKI | SubAbility$ End | TriggerDescription$ Text.\n\
SVar:Away:DB$ ChangeZone | Origin$ Battlefield | Destination$ Command | Defined$ DelayTriggerRememberedLKI\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const BLINK: &str = "Name:Test Short Flight\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | RememberChanged$ True | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
#[test]
fn accept_or_decline_choose_one_commander_and_return_only_the_object_that_entered() {
    use card_model::{Keyword, describe::rules_text};
    use engine_core::layers::chars;
    for (accept, blink) in [(false, false), (true, false), (true, true)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[PILOT, CAPTAIN, HERALD, BLINK], &[]),
            647,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PostcombatMain);
        let source = sc.card(A, Zone::Hand, "Test Summit Herald");
        sc.card(A, Zone::Hand, "Test Short Flight");
        let captain = sc.commander(A, Zone::Command, "Test Hill Captain");
        let pilot = sc.commander(A, Zone::Command, "Test Hill Pilot");
        sc.commander(B, Zone::Command, "Test Hill Captain");
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            words.contains("from the command zone")
                && words.contains("haste")
                && words.contains("return it to the command zone"),
            "{words}"
        );
        s.cast("Test Summit Herald").pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("accept", |_, o| {
            *o == if accept {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        if !accept {
            assert!(s.st.delayed.is_empty());
            assert_eq!(s.find(A, Zone::Command, "Test Hill Pilot"), Some(pilot));
            continue;
        }
        assert_eq!(
            s.options(),
            [captain, pilot].map(|card| OptionDesc::Card { card })
        );
        s.pick("pilot", |_, o| *o == OptionDesc::Card { card: pilot });
        let id = s.find(A, Zone::Battlefield, "Test Hill Pilot").unwrap();
        assert!(chars(&s.st, id).has(Keyword::Haste));
        assert_eq!(s.st.delayed[0].objects, [id]);
        if blink {
            s.cast("Test Short Flight").target_object(id).pass_all();
            let next = s.find(A, Zone::Battlefield, "Test Hill Pilot").unwrap();
            assert_ne!(id, next);
            assert!(!chars(&s.st, next).has(Keyword::Haste));
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.turn.step, Step::End);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(
                g.find(A, Zone::Command, "Test Hill Pilot").is_some(),
                !blink
            );
            assert_eq!(g.find(A, Zone::Command, "Test Hill Captain"), Some(captain));
            assert!(g.st.player(A).commander_casts.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn command_entry_does_not_infer_ownership_or_an_unlinked_return() {
    for spec in [
        HERALD.replace("IsCommander+YouOwn", "IsCommander"),
        HERALD.replace("Mandatory$ True", "Mandatory$ False"),
        HERALD.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        HERALD.replace(
            "Origin$ Battlefield | Destination$ Command",
            "Origin$ Graveyard | Destination$ Command",
        ),
        HERALD.replace("Defined$ DelayTriggerRememberedLKI", "Defined$ Self"),
        HERALD.replace(
            "RememberObjects$ RememberedLKI",
            "RememberObjects$ Targeted",
        ),
    ] {
        assert!(!forge_test_blockers(&spec).is_empty(), "{spec}");
    }
}
