//! D-1651. Make a single copy in exile, then offer to cast that copy.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Amber Relic";
const COPY: &str = "Name:Test Amber Relic\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Start | TriggerDescription$ Text.\n\
 SVar:Start:DB$ Mill | NumCards$ 1 | Defined$ You | SubAbility$ Choose\n\
 SVar:Choose:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ You | AtRandom$ True | ChangeType$ Card.nonLand | ChangeNum$ 1 | Mandatory$ True | Hidden$ True | RememberChanged$ True | SubAbility$ Copy\n\
 SVar:Copy:DB$ Play | Defined$ Remembered | ValidSA$ Spell | Optional$ True | CopyCard$ True | WithoutManaCost$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Mill one card. Exile a nonland card from your graveyard at random, then copy it. You may cast that copy without paying its mana cost.";
const PAID: &str = "Name:Test Amber Relic\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Choose | TriggerDescription$ Text.\n\
 SVar:Choose:DB$ ChangeZone | Origin$ Graveyard | Destination$ Exile | DefinedPlayer$ You | ValidTgts$ Creature.YouOwn | TargetMin$ 0 | TargetMax$ 1 | ChangeNum$ 1 | RememberChanged$ True | SubAbility$ Copy\n\
 SVar:Copy:DB$ Play | Defined$ Remembered | Controller$ You | ValidSA$ Spell | CopyCard$ True | Optional$ True | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile up to one target creature card from your graveyard and copy it. You may cast the copy.";
const CAT: &str = "Name:Test Amber Cat\nManaCost:1 G\nTypes:Creature Cat\nPT:2/2\nOracle:";
const KIT: &str = "Test Amber Cat";
fn scene(relic: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[relic, CAT], &[]),
        1651,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(A, Exile, KIT);
    sc.turn(A, Step::PostcombatMain);
    sc
}

#[test]
fn cr_111_13_a_permanent_spell_copy_resolves_as_a_token() {
    let mut sc = scene(COPY);
    sc.card(A, Library, KIT);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(words.contains("cast the copy without paying"), "{words}");
    s.pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("unexpected choices")
    };
    assert!(s.st.object(*card).spell_copy);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.stack.len(), 1);
        assert_eq!(g.st.zones.exile.len(), 2);
        g.pass_all();
        let token = g.find(A, Battlefield, KIT).unwrap();
        assert!(g.st.object(token).is_token);
        assert_eq!(g.count(|e| matches!(e, Event::TokenCreated { .. })), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_704_5e_declining_leaves_only_the_original_or_no_card_to_copy() {
    for have in [false, true] {
        let mut sc = scene(COPY);
        if have {
            sc.card(A, Graveyard, KIT);
        }
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        if have {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(
            s.count(|e| matches!(e, Event::CopiedInExile { .. })),
            usize::from(have)
        );
        assert_eq!(s.st.zones.exile.len(), 1 + usize::from(have));
        assert!(
            s.st.zones
                .exile
                .iter()
                .all(|&id| !s.st.object(id).spell_copy)
        );
        assert!(s.st.stack.is_empty());
    }
}

#[test]
fn a_paid_copy_is_only_available_with_its_printed_price() {
    for can_pay in [false, true] {
        let mut sc = scene(PAID);
        let target = sc.card(A, Graveyard, KIT);
        if can_pay {
            sc.cards(A, Battlefield, &["Forest", "Forest"]);
        }
        let mut s = Script::new(sc.build());
        s.pass_all().target_object(target).pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 1);
        if can_pay {
            assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: false, .. }));
            s.respond(Response::Pick(vec![0])).pay().pass_all();
        }
        assert_eq!(s.find(A, Battlefield, KIT).is_some(), can_pay);
        assert_eq!(s.st.zones.exile.len(), 2);
    }
}

#[test]
fn ambiguous_or_mismatched_copy_instructions_remain_unsupported() {
    assert!(forge_test_blockers(COPY).is_empty());
    for (old, new) in [
        ("CopyCard$ True", "CopyCard$ False"),
        ("WithoutManaCost$ True", "WithoutManaCost$ True | Amount$ 2"),
        ("RememberChanged$ True", "RememberChanged$ False"),
        ("ChangeNum$ 1", "ChangeNum$ 3"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(
            !forge_test_blockers(&COPY.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
#[test]
fn choosing_no_target_does_not_copy_an_older_exile() {
    let mut sc = scene(PAID);
    sc.card(A, Graveyard, KIT);
    let mut s = Script::new(sc.build());
    s.pass_all().respond(Response::Pick(vec![])).pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedInExile { .. })), 0);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(A, Graveyard, KIT).is_some());
}
