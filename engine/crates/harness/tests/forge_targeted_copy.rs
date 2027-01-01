//! D-1744. A target of the spell becomes a choice on resolution.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MIRROR:&str="Name:Test River Mirror
ManaCost:2
Types:Artifact
T:Mode$ SpellCast | ValidActivatingPlayer$ You | ValidCard$ Instant,Sorcery | TargetsValid$ Permanent.YouCtrl+Other+inZoneBattlefield | TriggerZones$ Battlefield | Execute$ Reflect | TriggerDescription$ Text.
SVar:Reflect:DB$ CopyPermanent | Defined$ TriggeredSpellAbilityTargets | ConditionDefined$ TriggeredSpellAbility | ConditionPresent$ Spell.IsTargeting Valid Permanent.YouCtrl~Other | Choices$ Permanent.YouCtrl+Other
Oracle:Text.";
const BEAR: &str = "Name:Test Hills Bear
ManaCost:3
Types:Creature Bear
PT:3/3
Oracle:";
const TAP: &str = "Name:Test Rest
ManaCost:0
Types:Instant
A:SP$ Tap | ValidTgts$ Permanent | SpellDescription$ Text.
Oracle:Text.";
const PAIR: &str = "Name:Test Second Rest
ManaCost:0
Types:Sorcery
A:SP$ Tap | ValidTgts$ Permanent | TargetMin$ 2 | TargetMax$ 2 | SpellDescription$ Text.
Oracle:Text.";
const RETURN:&str="Name:Test Rising Water
ManaCost:0
Types:Instant
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.
Oracle:Text.";
const STOP: &str = "Name:Test Cease
ManaCost:0
Types:Instant
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.
Oracle:Text.";
const SHIFT: &str = "Name:Test New Rest
ManaCost:0
Types:Instant
A:SP$ ChangeTargets | TargetType$ Spell.singleTarget | ValidTgts$ Card | SpellDescription$ Text.
Oracle:Text.";
const CLOAK: &str = "Name:Test Hidden Hill
ManaCost:0
Types:Instant
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | KW$ Shroud | SpellDescription$ Text.
Oracle:Text.";

fn scene() -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MIRROR, BEAR, TAP, PAIR, RETURN, STOP, SHIFT, CLOAK], &[]),
        1744,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 9);
    }
    let src = sc.card(A, Battlefield, "Test River Mirror");
    let bear = sc.card(A, Battlefield, "Test Hills Bear");
    let land = sc.card(A, Battlefield, "Island");
    let other = sc.card(B, Battlefield, "Mountain");
    sc.cards(
        A,
        Hand,
        &[
            "Test Rest",
            "Test Second Rest",
            "Test New Rest",
            "Test Cease",
        ],
    );
    sc.cards(
        B,
        Hand,
        &["Test Rising Water", "Test Hidden Hill", "Test Rest"],
    );
    (Script::new(sc.build()), src, bear, land, other)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn a_choice_not_a_target_and_a_single_trigger_for_two_targets() {
    let (mut s, src, bear, land, other) = scene();
    s.cast("Test Second Rest")
        .target_object(bear)
        .target_object(land);
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.stack[1].all_targets().next().is_none());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCopyModel);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==src||*card==other)));
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pick(
        "model",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==land),
    );
    let t = tokens(&s);
    assert_eq!(t.len(), 1);
    assert_eq!(s.name(t[0]), "Island");
    s.pass_all();
    assert!(s.st.object(bear).tapped && s.st.object(land).tapped && !s.st.object(t[0]).tapped);
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains(
            "instant or sorcery spell, if it targets one or more other permanents you control"
        ) && text.contains("a copy of one of those permanents"),
        "{text}"
    );
}

#[test]
fn final_targets_of_a_countered_spell_survive_but_a_changed_target_can_fail_the_condition() {
    for enemy in [true, false] {
        let (mut s, _, bear, land, other) = scene();
        s.cast("Test Rest").target_object(bear);
        let id = s.st.stack[0].id;
        s.cast("Test New Rest")
            .target_object(id)
            .pass_all()
            .target_object(if enemy { other } else { land });
        s.cast("Test Cease").target_object(id).pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        let t = tokens(&s);
        assert_eq!(t.len(), usize::from(!enemy));
        if !enemy {
            assert_eq!(s.name(t[0]), "Island");
        }
    }
}

#[test]
fn only_existing_permanents_count_even_if_illegal_for_the_spell() {
    for bounce in [true, false] {
        let (mut s, _, bear, _, _) = scene();
        s.cast("Test Rest").target_object(bear);
        s.pass()
            .cast(if bounce {
                "Test Rising Water"
            } else {
                "Test Hidden Hill"
            })
            .target_object(bear)
            .pass_all()
            .pass_all();
        let t = tokens(&s);
        assert_eq!(t.len(), usize::from(!bounce));
        if !bounce {
            assert!(chars(&s.st, bear).has(Keyword::Shroud));
            assert_eq!(chars(&s.st, bear).power, Some(6));
            assert!(!chars(&s.st, t[0]).has(Keyword::Shroud));
            assert_eq!(chars(&s.st, t[0]).power, Some(3));
            s.pass_all();
            assert!(!s.st.object(bear).tapped);
        }
    }
}
#[test]
fn self_and_opposing_targets_do_not_count_but_a_mixed_pair_does() {
    let (mut s, src, bear, _, other) = scene();
    s.cast("Test Rest").target_object(src);
    assert_eq!(s.st.stack.len(), 1);
    s.pass().cast("Test Rest").target_object(bear);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    s.cast("Test Second Rest")
        .target_object(bear)
        .target_object(other)
        .pass_all();
    assert_eq!(tokens(&s).len(), 1);
}
#[test]
fn reject_inconsistent_conditions_and_other_creators() {
    for variant in [
        MIRROR.replace("YouCtrl~Other", "YouCtrl"),
        MIRROR.replace("Choices$ Permanent.YouCtrl+Other", "Choices$ Card"),
        MIRROR.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        MIRROR.replace("TriggerZones$ Battlefield", "TriggerZones$ Graveyard"),
        MIRROR.replace("Choices$", "TokenAmount$ 2 | Choices$"),
    ] {
        assert!(!forge_test_blockers(&variant).is_empty(), "{variant}");
    }
}
