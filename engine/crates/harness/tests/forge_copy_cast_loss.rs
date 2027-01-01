//! D-2231. See docs/rules-notes/d2231-copy-cast-loss.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HOST:&str="Name:Test Night Archive
ManaCost:2
Types:Artifact
T:Mode$ CommitCrime | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Find
SVar:Find:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card.Black+YouOwn | TargetMin$ 0 | TargetMax$ 1 | Imprint$ True | SubAbility$ Offer
SVar:Offer:DB$ Play | ValidZone$ Exile | Valid$ Card.IsImprinted | CopyCard$ True | Optional$ True | ValidSA$ Spell | RememberPlayed$ True | SubAbility$ Lose
SVar:Lose:DB$ LoseLife | LifeAmount$ 2 | ConditionDefined$ Remembered | ConditionPresent$ Card | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearImprinted$ True
Oracle:Text.";
const SPARK: &str = "Name:Test Night Message
ManaCost:0
Types:Instant
A:SP$ LoseLife | LifeAmount$ 1 | ValidTgts$ Player
Oracle:Text.";
const CAT: &str = "Name:Test Night Cat
ManaCost:X B
Types:Creature Cat
PT:1/2
Oracle:";
const FOX: &str = "Name:Test Night Fox
ManaCost:W
Types:Creature Fox
PT:1/1
Oracle:";
const REMOVE: &str = "Name:Test Night Removal
ManaCost:0
Types:Instant
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Graveyard | Destination$ Exile
Oracle:Text.";

fn crime(mana: usize) -> (Script, ObjectId) {
    assert_eq!(forge_test_blockers(HOST), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HOST, SPARK, CAT, FOX, REMOVE], &[]),
        2231,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &vec!["Swamp"; mana]);
    let host = sc.card(A, Battlefield, "Test Night Archive");
    sc.cards(A, Hand, &["Test Night Message", "Test Night Removal"]);
    sc.card(A, Exile, "Test Night Cat");
    sc.card(B, Graveyard, "Test Night Cat");
    sc.card(A, Graveyard, "Test Night Fox");
    let target = sc.card(A, Graveyard, "Test Night Cat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(host)).join(" ");
    assert!(
        text.contains("cast the copy") && text.contains("lose 2 life"),
        "{text}"
    );
    s.cast("Test Night Message").target_player(B);
    assert!(s.options().iter().all(|o|matches!(o,OptionDesc::Target{target:engine_core::stack::Target::Object(id)} if *id==target)));
    (s, target)
}
fn copied(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::CopiedInExile { .. }))
}

#[test]
fn cr_707_12_the_copy_is_paid_with_x_then_life_is_lost_before_the_copy_resolves() {
    let (mut s, target) = crime(2);
    s.target_object(target).pass_all();
    assert_eq!(copied(&s), 1);
    assert_eq!(s.st.player(A).life, 40);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("one copy")
    };
    assert!(s.st.object(*card).spell_copy);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.player(A).life, 40);
        g.x(1).pay();
        assert_eq!(g.st.stack.len(), 2);
        assert_eq!(g.st.stack.last().unwrap().x, 1);
        assert_eq!(g.st.player(A).life, 38);
        assert_eq!(g.st.player(B).life, 40);
        assert_eq!(g.st.zones.exile.len(), 2);
        g.pass_all();
        let permanent = g.find(A, Battlefield, "Test Night Cat").unwrap();
        assert!(g.st.object(permanent).is_token);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 39);
        assert_eq!(g.st.player(A).life, 38);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_704_5e_declined_or_unaffordable_copy_costs_no_life() {
    for mana in [0, 1] {
        let (mut s, target) = crime(mana);
        s.target_object(target).pass_all();
        assert_eq!(copied(&s), 1);
        if mana > 0 {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.zones.exile.len(), 2);
        assert!(
            s.st.zones
                .exile
                .iter()
                .all(|&id| !s.st.object(id).spell_copy)
        );
    }
}

#[test]
fn cr_608_2b_absent_and_illegal_targets_never_copy_an_older_exile() {
    for choose in [false, true] {
        let (mut s, target) = crime(2);
        if choose {
            s.target_object(target)
                .cast("Test Night Removal")
                .target_object(target)
                .pass_all();
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(copied(&s), 0);
        assert_eq!(s.st.player(A).life, 40);
        assert_eq!(s.st.zones.exile.len(), 1 + usize::from(choose));
    }
}

#[test]
fn reject_different_prices_targets_and_result_conditions() {
    for bad in [
        HOST.replace("TargetMax$ 1", "TargetMax$ 2"),
        HOST.replace("LifeAmount$ 2", "LifeAmount$ X"),
        HOST.replace(
            "ConditionDefined$ Remembered",
            "ConditionDefined$ Imprinted",
        ),
        HOST.replace("CopyCard$ True", "CopyCard$ False"),
        HOST.replace("CopyCard$ True", "CopyCard$ True | WithoutManaCost$ True"),
        HOST.replace("RememberPlayed$ True", "RememberPlayed$ False"),
        HOST.replace("ClearImprinted$ True", "ClearImprinted$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
