//! D-477. Optional copies controlled by another player.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WAVE: &str = "Name:Test Rolling Wave\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand | Origin$ Battlefield | Destination$ Hand | SubAbility$ Offer | SpellDescription$ Text.\n\
 SVar:Offer:DB$ CopySpellAbility | Defined$ Parent | Controller$ TargetedController | Optional$ True | UnlessPayer$ TargetedController | UnlessCost$ Sac<1/Land> | UnlessSwitched$ True | MayChooseTarget$ True\nOracle:Text.";
const FOG: &str = "Name:Test Whisper Chain\nManaCost:0\nTypes:Instant\n\
 A:SP$ Discard | ValidTgts$ Player | NumCards$ 1 | Mode$ TgtChoose | SubAbility$ Again | SpellDescription$ Text.\n\
 SVar:Again:DB$ CopySpellAbility | Defined$ Parent | Controller$ TargetedPlayer | Optional$ True | MayChooseTarget$ True\nOracle:Text.";
const MIRROR: &str = "Name:Test Gift Mirror\nManaCost:0\nTypes:Instant\n\
 A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | Controller$ TargetedController | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Text.";
const SIGN: &str = "Name:Test Elm Marker\nManaCost:0\nTypes:Artifact\nOracle:Text.";
const FLICK: &str = "Name:Test Abrupt Exit\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const LOSS: &str = "Name:Test Swamp Gas\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | LifeAmount$ 2 | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Mirroring Song\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
 SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Controller$ TriggeredCardController | MayChooseTarget$ True\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[WAVE, FOG, MIRROR, SIGN, FLICK, LOSS, WATCH], &[]),
        477,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}

fn choose(s: &mut Script, accept: bool) {
    let answer = if accept {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("offer", |_, o| *o == answer);
}

fn reload(s: &mut Script) {
    let h = s.st.state_hash();
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(s.st.state_hash(), h);
    s.st.check_invariants().unwrap();
}

fn wave(lands: bool) -> (Script, ObjectId, ObjectId) {
    let mut sc = setup();
    let first = sc.card(C, Battlefield, "Test Elm Marker");
    let other = sc.card(A, Battlefield, "Test Elm Marker");
    sc.card(A, Hand, "Test Rolling Wave");
    if lands {
        sc.card(B, Battlefield, "Forest");
    }
    let mut st = sc.build();
    let o = st.objects.get_mut(&first).unwrap();
    o.controller = B;
    o.last_controller = B;
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Rolling Wave")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(s.find(C, Hand, "Test Elm Marker").is_some());
    (s, first, other)
}

#[test]
fn last_controller_can_decline_before_or_after_sacrificing() {
    for (has_land, pay) in [(false, false), (true, false), (true, true)] {
        let (mut s, _, _) = wave(has_land);
        if has_land {
            assert_eq!((s.who(), s.kind()), (B, ChoiceKind::PayUnlessCost));
            choose(&mut s, pay);
            if pay {
                assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
                s.pick("land", |_, _| true);
                assert_eq!(
                    (s.who(), s.kind()),
                    (B, ChoiceKind::MayCopySpell { is_copy: false })
                );
                reload(&mut s);
                choose(&mut s, false);
            }
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(B, Graveyard, "Forest").is_some(), pay);
        assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    }
}

#[test]
fn copier_chooses_targets_and_may_keep_an_illegal_one() {
    for retarget in [false, true] {
        let (mut s, first, other) = wave(true);
        choose(&mut s, true);
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::Sacrifice));
        s.pick("land", |_, _| true);
        assert_eq!(s.kind(), ChoiceKind::MayCopySpell { is_copy: false });
        choose(&mut s, true);
        assert_eq!(s.who(), B);
        assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
        reload(&mut s);
        s.target_object(if retarget { other } else { first });
        assert_eq!(s.st.stack.len(), 1);
        let copy = s.st.stack.last().unwrap();
        assert_eq!(copy.controller, B);
        assert_eq!(s.st.object(copy.id).owner, B);
        assert!(s.st.object(copy.id).spell_copy);
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.find(A, Hand, "Test Elm Marker").is_some(), retarget);
        assert_eq!(
            s.count(|e| matches!(e, Event::CopiedOnStack { controller: B, .. })),
            1
        );
        assert!(s.st.player(B).named_casts.is_empty());
    }
}

#[test]
fn an_illegal_original_target_never_offers_payment() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Rolling Wave", "Test Abrupt Exit"]);
    let id = sc.card(B, Battlefield, "Test Elm Marker");
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Rolling Wave")
        .target_object(id)
        .pay()
        .cast("Test Abrupt Exit")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(B, Battlefield, "Forest").is_some());
}

#[test]
fn an_empty_hand_can_pass_the_choice_on_to_a_new_player() {
    let mut sc = setup();
    sc.card(A, Hand, "Test Whisper Chain");
    let mut s = Script::new(sc.build());
    s.cast("Test Whisper Chain")
        .target_player(B)
        .pay()
        .pass_all();
    for (payer, recipient, is_copy) in [(B, C, false), (C, A, true)] {
        assert_eq!(
            (s.who(), s.kind()),
            (payer, ChoiceKind::MayCopySpell { is_copy })
        );
        choose(&mut s, true);
        assert_eq!(s.who(), payer);
        s.target_player(recipient);
        assert_eq!(s.st.stack.last().unwrap().controller, payer);
        s.pass_all();
    }
    assert_eq!(
        (s.who(), s.kind()),
        (A, ChoiceKind::MayCopySpell { is_copy: true })
    );
    choose(&mut s, false);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 2);
}

#[test]
fn the_caster_gets_the_copy_for_a_trigger_or_a_targeted_spell() {
    for trigger in [false, true] {
        let mut sc = setup();
        sc.card(B, Hand, "Test Swamp Gas");
        if trigger {
            sc.card(A, Battlefield, "Test Mirroring Song");
        } else {
            sc.card(C, Hand, "Test Gift Mirror");
        }
        let mut s = Script::new(sc.build());
        s.pass().cast("Test Swamp Gas").target_player(A).pay();
        if !trigger {
            let spell = s.st.stack.last().unwrap().id;
            s.pass().cast("Test Gift Mirror").target_object(spell).pay();
        }
        s.pass_all();
        assert_eq!(s.who(), B);
        assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
        s.target_player(C);
        assert_eq!(s.st.stack.len(), 2);
        assert_eq!(s.st.stack.last().unwrap().controller, B);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).life, 38);
        assert_eq!(s.st.player(B).life, 40);
        assert_eq!(s.st.player(C).life, 38);
    }
}

#[test]
fn unguarded_recursion_or_the_wrong_kind_of_controller_blocks() {
    for bad in [
        WAVE.replace("Optional$ True | ", ""),
        WAVE.replace(
            "Controller$ TargetedController",
            "Controller$ TargetedPlayer",
        ),
        FOG.replace("TargetedPlayer", "TargetedController"),
        MIRROR.replace("TargetedController", "Opponent"),
        MIRROR.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        WATCH.replace("TriggeredCardController", "TargetedController"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
