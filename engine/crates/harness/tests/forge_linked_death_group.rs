//! D-2244. CR 603.4, 603.10a, 607.2a, 118.12, 701.21a.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::controller_of,
    objects::MergedPart, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SOURCE: &str = "Test Amber Vessel";
const VESSEL: &str = "Name:Test Amber Vessel
ManaCost:2
Types:Artifact
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.toughnessGE3+YouOwn | TriggerZones$ Battlefield | Execute$ Collect | OptionalDecider$ You
SVar:Collect:DB$ ChangeZone | Origin$ Graveyard | Defined$ TriggeredNewCardLKICopy | Destination$ Exile
T:Mode$ Phase | TriggerZones$ Battlefield | Phase$ End of Turn | CheckSVar$ Total | SVarCompare$ GE2 | Execute$ Release
SVar:Release:AB$ ChangeZone | Defined$ ExiledWith | Cost$ Mandatory Sac<1/CARDNAME> | Origin$ Exile | Destination$ Battlefield
SVar:Total:ExiledWith$Amount
Oracle:Text.";
const CAT: &str = "Name:Test Amber Cat\nManaCost:2\nTypes:Creature Cat\nPT:1/3\nOracle:";
const DOG: &str = "Name:Test Amber Dog\nManaCost:3\nTypes:Creature Dog\nPT:4/4\nOracle:";
const SMALL: &str = "Name:Test Amber Rat\nManaCost:1\nTypes:Creature Rat\nPT:4/1\nOracle:";
const BREAK: &str = "Name:Test Amber Shatter\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";
const STEAL: &str = "Name:Test Amber Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent\nOracle:Text.";
const PULL: &str = "Name:Test Amber Release\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard\nOracle:Text.";
const COPY: &str = "Name:Test Amber Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature\nOracle:Text.";
const CAT_NAME: &str = "Test Amber Cat";
const DOG_NAME: &str = "Test Amber Dog";
const DESTROY: &str = "Test Amber Shatter";

fn scene() -> Scenario {
    assert_eq!(forge_test_blockers(VESSEL), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VESSEL, CAT, DOG, SMALL, BREAK, STEAL, PULL, COPY], &[]),
        2244,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Hand, "Test Amber Borrow");
    }
    sc.card(A, Battlefield, SOURCE);
    sc.cards(A, Hand, &[DESTROY; 4]);
    sc.cards(A, Hand, &["Test Amber Release", "Test Amber Echo"]);
    sc
}

fn collect(s: &mut Script, id: ObjectId) {
    s.cast(DESTROY).target_object(id).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("exile the graveyard card", |_, o| *o == OptionDesc::Accept);
}

fn ready() -> Script {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, CAT_NAME);
    let dog = sc.card(A, Battlefield, DOG_NAME);
    let mut s = Script::new(sc.build());
    collect(&mut s, cat);
    collect(&mut s, dog);
    assert_eq!(s.st.zones.exile.len(), 2);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s
}

#[test]
fn the_threshold_is_checked_again_before_the_sacrifice() {
    for remove in [true, false] {
        let mut s = ready();
        let host = s.find(A, Battlefield, SOURCE).unwrap();
        let text = rules_text(s.st.card_def(host)).join(" ").to_lowercase();
        assert!(
            text.contains("you own")
                && text.contains("exile")
                && text.contains("sacrifice")
                && text.contains("end step"),
            "{text}"
        );
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for game in [&mut s, &mut restored] {
            if remove {
                let exiled = game.find(A, Exile, CAT_NAME).unwrap();
                game.cast("Test Amber Release")
                    .target_object(exiled)
                    .pass_all();
            }
            game.pass_all();
            assert_eq!(game.find(A, Battlefield, SOURCE).is_some(), remove);
            assert_eq!(game.find(A, Graveyard, SOURCE).is_some(), !remove);
            assert_eq!(game.st.zones.exile.len(), usize::from(remove));
            for name in [CAT_NAME, DOG_NAME] {
                assert_eq!(game.find(A, Battlefield, name).is_some(), !remove);
            }
        }
        assert_eq!(&s.events[mark..], restored.events);
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn removing_or_stealing_the_artifact_prevents_the_return() {
    for steal in [false, true] {
        let mut s = ready();
        let host = s.find(A, Battlefield, SOURCE).unwrap();
        if steal {
            s.pass()
                .cast("Test Amber Borrow")
                .target_object(host)
                .pass_all();
            assert_eq!(controller_of(&s.st, host), B);
        } else {
            s.cast(DESTROY).target_object(host).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.zones.exile.len(), 2);
        assert_eq!(s.find(A, Battlefield, SOURCE).is_some(), steal);
        assert!(s.find(A, Battlefield, CAT_NAME).is_none());
    }
}

#[test]
fn the_count_persists_across_turns_and_the_next_end_step_can_be_an_opponents() {
    let mut sc = scene();
    let cat = sc.card(A, Battlefield, CAT_NAME);
    let dog = sc.card(A, Battlefield, DOG_NAME);
    let unrelated = sc.card(A, Exile, CAT_NAME);
    let mut s = Script::new(sc.build());
    // The card goes to A's graveyard despite B controlling the creature.
    s.pass()
        .cast("Test Amber Borrow")
        .target_object(cat)
        .pass_all();
    assert_eq!(controller_of(&s.st, cat), B);
    collect(&mut s, cat);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(s.st.stack.is_empty());
    for _ in 0..75 {
        if s.st.turn.active == B && s.st.turn.step == Step::PostcombatMain {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    assert_eq!(
        (s.st.turn.active, s.st.turn.step),
        (B, Step::PostcombatMain)
    );
    s.pass();
    collect(&mut s, dog);
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile, [unrelated]);
    for name in [CAT_NAME, DOG_NAME] {
        assert_eq!(
            controller_of(&s.st, s.find(A, Battlefield, name).unwrap()),
            A
        );
    }
}

#[test]
fn toughness_owner_and_declining_are_independent_checks() {
    let mut sc = scene();
    let small = sc.card(A, Battlefield, "Test Amber Rat");
    let theirs = sc.card(B, Battlefield, DOG_NAME);
    let cat = sc.card(A, Battlefield, CAT_NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Borrow").target_object(theirs).pass_all();
    for id in [small, theirs] {
        s.cast(DESTROY).target_object(id).pass_all();
        assert!(s.st.stack.is_empty());
    }
    s.cast(DESTROY).target_object(cat).pass_all().pass_all();
    s.pick("leave in graveyard", |_, o| *o == OptionDesc::Decline);
    assert!(s.find(A, Graveyard, CAT_NAME).is_some());
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn a_token_triggers_but_never_counts_as_an_exiled_card() {
    let mut sc = scene();
    let model = sc.card(B, Battlefield, CAT_NAME);
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Echo").target_object(model).pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    s.cast(DESTROY).target_object(token).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("accept", |_, o| *o == OptionDesc::Accept);
    }
    assert!(s.st.zones.exile.is_empty());
}

#[test]
fn one_merged_death_can_supply_two_cards_for_the_threshold() {
    let mut sc = scene();
    let top = sc.card(A, Battlefield, CAT_NAME);
    let under = sc.card(A, Battlefield, "Test Amber Rat");
    let part = MergedPart::of(sc.st.object(under));
    sc.st.zones.battlefield.retain(|&id| id != under);
    sc.st.objects.remove(&under);
    sc.st.objects.get_mut(&top).unwrap().merged.push(part);
    let mut s = Script::new(sc.build());
    s.cast(DESTROY)
        .target_object(top)
        .pass_all()
        .respond(Response::Order(vec![0, 1]));
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.zones.exile.len(), 2);
    s.pass_all().pass_all();
    assert!(s.find(A, Graveyard, SOURCE).is_some());
    assert!(
        s.find(A, Battlefield, CAT_NAME).is_some()
            && s.find(A, Battlefield, "Test Amber Rat").is_some()
    );
}

#[test]
fn reject_different_group_membership_threshold_or_sacrifice_cost() {
    for bad in [
        VESSEL.replace("+YouOwn", "+YouCtrl"),
        VESSEL.replace("OptionalDecider$ You", "OptionalDecider$ Opponent"),
        VESSEL.replace("TriggeredNewCardLKICopy", "Self"),
        VESSEL.replace("GE2", "LE2"),
        VESSEL.replace("ExiledWith$Amount", "Number$2"),
        VESSEL.replace("Mandatory Sac", "Sac"),
        VESSEL.replace("1/CARDNAME", "1/Artifact"),
        VESSEL.replace("Destination$ Battlefield", "Destination$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
