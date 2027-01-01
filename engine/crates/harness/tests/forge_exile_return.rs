//! D-589. See docs/rules-notes/d589-exile-return.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::controller_of, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const OWL: &str = "Test Dawn Owl";
const HOME: &str = "Name:Test Dawn Owl\nManaCost:4\nTypes:Legendary Creature Bird\nPT:3/4\n\
 A:AB$ ChangeZone | Cost$ Discard<3/Card> | Defined$ Self | Origin$ Battlefield | Destination$ Exile | SubAbility$ Next | RememberChanged$ True | StackDescription$ SpellDescription | SpellDescription$ Text.\n\
 SVar:Next:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Home | StackDescription$ None | ConditionDefined$ Remembered | ConditionPresent$ Card | RememberObjects$ Remembered | TriggerDescription$ Text.\n\
 SVar:Home:DB$ ChangeZone | Defined$ DelayTriggerRememberedLKI | Origin$ Exile | Destination$ Battlefield | Tapped$ True\n\
 Oracle:Discard three cards: Exile Test Dawn Owl. Return it to the battlefield tapped under its owner's control at the beginning of the next end step.";
const REST: &str = "Name:Test Dawn Guide\nManaCost:0\nTypes:Creature Bird\nPT:2/3\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Away | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Creature.nonBird+YouCtrl | TgtPrompt$ Select | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | ForgetOtherTargets$ True | SubAbility$ Back\n\
 SVar:Back:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | GainControl$ True\n\
 Oracle:When Test Dawn Guide enters, you may exile target non-Bird creature you control, then return that card to the battlefield under your control.";
const FOX: &str = "Name:Test Dawn Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const TAKE: &str = "Name:Test Dawn Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dawn Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOME, REST, FOX, TAKE, KILL], &[]),
        589,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
fn activate(s: &mut Script) {
    s.activate(OWL);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0, 1, 2]))
        .keep_graveyard_order();
    assert_eq!(
        s.st.zones.graveyards[0]
            .iter()
            .filter(|id| s.name(**id) == "Forest")
            .count(),
        3
    );
}
#[test]
fn return_the_exiled_card_tapped_to_its_owner_after_a_control_change() {
    let mut sc = scene();
    let owl = sc.card(B, Battlefield, OWL);
    sc.cards(A, Hand, &["Forest", "Forest", "Forest", "Test Dawn Loan"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(owl)).join(" ");
    assert!(
        text.contains("beginning of the next end step")
            && text.contains("tapped")
            && !text.contains("number of those cards"),
        "{text}"
    );
    s.cast("Test Dawn Loan").target_object(owl).pass_all();
    activate(&mut s);
    s.pass_all();
    let ex = s.find(B, Exile, OWL).unwrap();
    assert_ne!(ex, owl);
    assert_eq!(player_view(&s.st, B).delayed[0].controller, A);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        let returned = g.find(B, Battlefield, OWL).unwrap();
        assert_ne!(returned, ex);
        assert_eq!(controller_of(&g.st, returned), B);
        assert!(g.st.object(returned).tapped);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[n..], saved.events);
}
#[test]
fn losing_the_source_in_response_creates_no_return() {
    let mut sc = scene();
    let owl = sc.card(A, Battlefield, OWL);
    sc.cards(A, Hand, &["Forest"; 3]);
    sc.card(B, Hand, "Test Dawn Fall");
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass()
        .cast("Test Dawn Fall")
        .target_object(owl)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, OWL).is_some());
    assert!(s.st.delayed.is_empty());
}
#[test]
fn a_commander_that_moved_again_is_not_returned() {
    let mut sc = scene();
    sc.commander(A, Battlefield, OWL);
    sc.cards(A, Hand, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::CommanderToCommandZone);
    s.pick("command", |_, o| *o == OptionDesc::Accept);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    if !s.st.stack.is_empty() {
        s.pass_all();
    }
    assert!(s.find(A, Command, OWL).is_some());
    assert!(s.find(A, Battlefield, OWL).is_none());
}
#[test]
fn a_targeted_immediate_return_is_optional_and_keeps_its_new_controller() {
    for yes in [false, true] {
        let mut sc = scene();
        let fox = sc.card(B, Battlefield, "Test Dawn Fox");
        sc.cards(A, Hand, &["Test Dawn Loan", "Test Dawn Guide"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn Loan").target_object(fox).pass_all();
        s.cast("Test Dawn Guide")
            .pay()
            .pass_all()
            .target_object(fox)
            .pass_all();
        s.pick("return", |_, o| {
            *o == if yes {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        });
        let id = s.find(B, Battlefield, "Test Dawn Fox").unwrap();
        assert_eq!(id != fox, yes);
        assert_eq!(controller_of(&s.st, id), A);
        assert!(s.st.delayed.is_empty());
    }
}
#[test]
fn unrelated_memory_and_multiple_targets_remain_blocked() {
    for bad in [
        HOME.replace("RememberObjects$ Remembered", "RememberObjects$ Targeted"),
        HOME.replace("RememberChanged$ True", "RememberChanged$ False"),
        HOME.replace("Defined$ DelayTriggerRememberedLKI", "Defined$ Remembered"),
        HOME.replace("Phase$ End of Turn", "Phase$ Upkeep"),
        REST.replace("ForgetOtherTargets$ True", "ForgetOtherTargets$ False"),
        REST.replace("TgtPrompt$ Select", "TargetMax$ 2"),
        REST.replace("Origin$ Exile", "Origin$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn activation_in_the_end_step_waits_for_the_next_end_step() {
    let mut sc = scene();
    sc.turn(A, Step::End);
    sc.card(A, Battlefield, OWL);
    sc.cards(A, Hand, &["Forest"; 3]);
    let mut s = Script::new(sc.build());
    activate(&mut s);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    for _ in 0..55 {
        assert!(s.find(A, Exile, OWL).is_some());
        if s.st.turn.active == B && s.st.turn.step == Step::End {
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert!(s.find(A, Battlefield, OWL).is_some());
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("did not see next end step");
}

// D-1547. One group is exiled now. Its return and the shield have different lifetimes.
const GLADE: &str = "Name:Test Dawn Glade\nManaCost:0\nTypes:Sorcery\n\
A:SP$ ChangeZone | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ X | Origin$ Battlefield | Destination$ Exile | SubAbility$ Next | RememberChanged$ True | SpellDescription$ Text.\n\
SVar:Next:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | RememberObjects$ RememberedLKI | SubAbility$ Clear\n\
SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Tapped$ True | Defined$ DelayTriggerRememberedLKI\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | SubAbility$ Shield\n\
SVar:Shield:DB$ Effect | ReplacementEffects$ Prevent | Duration$ UntilYourNextTurn | SubAbility$ Out\n\
SVar:Prevent:Event$ DamageDone | Prevent$ True | ActiveZones$ Command | ValidTarget$ You\n\
SVar:Out:DB$ ChangeZone | Origin$ Stack | Destination$ Exile\n\
SVar:X:Count$Valid Creature\nOracle:Text.";
const HIT: &str = "Name:Test Dawn Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";

fn lit() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GLADE, FOX, TAKE, KILL, HIT], &[]),
        1547,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.card(A, Hand, "Test Dawn Glade");
    sc
}

#[test]
fn return_group_tapped_to_separate_owners_after_reload() {
    let mut sc = lit();
    sc.card(A, Battlefield, "Test Dawn Fox");
    let theirs = sc.card(B, Battlefield, "Test Dawn Fox");
    sc.card(A, Hand, "Test Dawn Loan");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Hand, "Test Dawn Glade").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("any number")
            && text.contains("next end step")
            && text.contains("tapped")
            && text.contains("next turn"),
        "{text}"
    );
    s.cast("Test Dawn Loan").target_object(theirs).pass_all();
    s.cast("Test Dawn Glade")
        .respond(Response::Pick(vec![0, 1]))
        .pass_all();
    assert!(s.find(A, Exile, "Test Dawn Glade").is_some());
    for p in [A, B] {
        assert!(s.find(p, Exile, "Test Dawn Fox").is_some());
    }
    assert_eq!(s.st.delayed.len(), 1);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    let n = s.events.len();
    for g in [&mut s, &mut loaded] {
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.stack[0].controller, A);
        g.pass_all();
        for p in [A, B] {
            let id = g.find(p, Battlefield, "Test Dawn Fox").unwrap();
            assert!(g.st.object(id).tapped);
            assert_eq!(controller_of(&g.st, id), p);
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(&s.events[n..], loaded.events);
}
#[test]
fn empty_selection_still_protects_only_the_caster_until_their_turn() {
    let mut sc = lit();
    sc.card(A, Battlefield, "Test Dawn Fox");
    sc.cards(A, Hand, &["Test Dawn Spark"; 3]);
    sc.card(B, Hand, "Test Dawn Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Glade")
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert!(s.find(A, Exile, "Test Dawn Glade").is_some());
    assert!(s.find(A, Battlefield, "Test Dawn Fox").is_some());
    s.cast("Test Dawn Spark").target_player(A).pass_all();
    s.cast("Test Dawn Spark").target_player(B).pass_all();
    assert_eq!(s.st.player(A).life, 40);
    assert_eq!(s.st.player(B).life, 37);
    for active in [B, A] {
        for _ in 0..80 {
            if s.st.turn.active == active
                && s.st.turn.step == Step::PrecombatMain
                && s.kind() == ChoiceKind::Priority
            {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(Response::Pick(vec![]))
                }
                kind => panic!("unexpected {kind:?}"),
            };
        }
        assert_eq!(s.st.turn.active, active);
        s.cast("Test Dawn Spark").target_player(A).pass_all();
        assert_eq!(s.st.player(A).life, if active == A { 37 } else { 40 });
    }
}

#[test]
fn losing_the_only_target_cancels_the_shield_but_a_partial_group_resolves() {
    for partial in [false, true] {
        let mut sc = lit();
        let id = sc.card(A, Battlefield, "Test Dawn Fox");
        if partial {
            sc.card(B, Battlefield, "Test Dawn Fox");
        }
        sc.card(B, Hand, "Test Dawn Fall");
        sc.card(A, Hand, "Test Dawn Spark");
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn Glade")
            .respond(Response::Pick(if partial { vec![0, 1] } else { vec![0] }))
            .pay();
        s.pass()
            .cast("Test Dawn Fall")
            .target_object(id)
            .pass_all()
            .pass_all();
        assert!(
            s.find(
                A,
                if partial { Exile } else { Graveyard },
                "Test Dawn Glade"
            )
            .is_some()
        );
        assert_eq!(s.find(B, Exile, "Test Dawn Fox").is_some(), partial);
        s.cast("Test Dawn Spark").target_player(A).pass_all();
        assert_eq!(s.st.player(A).life, if partial { 40 } else { 37 });
        assert_eq!(s.st.delayed.len(), usize::from(partial));
    }
}

#[test]
fn reject_other_group_limits_destinations_and_shield_conditions() {
    for (from, to) in [
        ("Count$Valid Creature", "Count$Valid Elf"),
        ("TargetMin$ 0", "TargetMin$ 1"),
        ("Tapped$ True", "Tapped$ False"),
        ("RememberedLKI |", "Remembered |"),
        ("ValidTarget$ You", "ValidTarget$ Opponent"),
        ("UntilYourNextTurn", "UntilEndOfTurn"),
        (
            "ActiveZones$ Command",
            "ActiveZones$ Command | IsCombat$ True",
        ),
        ("Origin$ Stack", "Origin$ Hand"),
    ] {
        let bad = GLADE.replace(from, to);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn other_delayed_groups_still_use_their_own_return_instructions() {
    // D-1547 must leave the ordinary blink path alone.
    let cast = GLADE
        .replace("ValidTgts$ Creature", "ValidTgts$ Creature.YouCtrl")
        .replace("Oracle:Text.","Oracle:Exile any number of target creatures you control. Return them at the beginning of the next end step.")
        .replace("Count$Valid Creature", "Count$Valid Creature.YouCtrl")
        .replace("Tapped$ True | ", "")
        .replace(
            "ClearRemembered$ True | SubAbility$ Shield",
            "ClearRemembered$ True",
        );
    let cast = cast
        .lines()
        .filter(|line| {
            !line.starts_with("SVar:Shield:")
                && !line.starts_with("SVar:Prevent:")
                && !line.starts_with("SVar:Out:")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&cast, FOX], &[]),
        1547,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Dawn Glade");
    let own = sc.card(A, Battlefield, "Test Dawn Fox");
    let theirs = sc.card(B, Battlefield, "Test Dawn Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Dawn Glade");
    assert_eq!(s.options().len(), 1);
    s.target_object(own).pass_all();
    assert!(s.find(A, Graveyard, "Test Dawn Glade").is_some());
    assert!(s.find(A, Exile, "Test Dawn Fox").is_some());
    s.pass_all().pass_all();
    let new = s.find(A, Battlefield, "Test Dawn Fox").unwrap();
    assert_ne!(new, own);
    assert!(!s.st.object(new).tapped);
    assert_eq!(s.find(B, Battlefield, "Test Dawn Fox"), Some(theirs));
}
