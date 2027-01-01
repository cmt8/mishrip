//! D-2131. Independent status, combat rule, and end-of-turn effects.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    layers::chars,
    player_view,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const NAME: &str = "Test Amber Flag";
const FLAG: &str = "Name:Test Amber Flag\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Mark | TriggerDescription$ Text.\n\
SVar:Mark:DB$ AlterAttribute | ValidTgts$ Creature.OppCtrl | Attributes$ Suspected | SubAbility$ Keep\n\
SVar:Keep:DB$ Effect | StaticAbilities$ Force | RememberObjects$ Targeted | ForgetOnMoved$ Battlefield | Duration$ UntilHostLeavesPlay\n\
SVar:Force:Mode$ Continuous | Affected$ Creature.IsRemembered | Goad$ True | Description$ Text.\n\
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | CheckSVar$ PlayerCountHasLost$Amount | SVarCompare$ GE2 | TriggerZones$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ GainControl | AllValid$ Creature.IsGoaded,Creature.IsSuspected | LoseControl$ EOT | Untap$ True | AddKWs$ Haste\nOracle:Text.";
const FOX: &str = "Name:Test Amber Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const OTTER: &str = "Name:Test Amber Otter\nManaCost:0\nTypes:Creature Otter\nPT:1/2\nOracle:";
const BELL: &str = "Name:Test Amber Bell\nManaCost:1\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.Otter | Goad$ True | Description$ Text.\nOracle:Text.";
const CLEAR: &str = "Name:Test Amber End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Amber Charm\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const MARK: &str = "Name:Test Amber Seal\nManaCost:0\nTypes:Instant\nA:SP$ AlterAttribute | ValidTgts$ Creature | Attributes$ Suspected | SpellDescription$ Text.\nOracle:Text.";
const GOAD: &str = "Name:Test Amber Call\nManaCost:0\nTypes:Instant\nA:SP$ Goad | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const LOSE: &str = "Name:Test Amber Loss\nManaCost:0\nTypes:Instant\nA:SP$ LoseLife | ValidTgts$ Player | LifeAmount$ 60 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(
            &[FLAG, FOX, OTTER, BELL, CLEAR, TAKE, MARK, GOAD, LOSE],
            &[],
        ),
        2131,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Island", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Hand, &[NAME, "Test Amber End", "Test Amber Seal"]);
    sc
}
fn goad(s: &Script, id: ObjectId, by: &[PlayerId]) {
    for p in [A, B] {
        let view = player_view(&s.st, p);
        let o = view.battlefield.iter().find(|o| o.id == id).unwrap();
        assert_eq!(o.goaded, by);
    }
}
#[test]
fn cr_611_2b_removing_the_source_before_or_after_resolution_keeps_suspicion() {
    for early in [true, false] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Test Amber Fox");
        let mine = sc.card(A, Battlefield, "Test Amber Fox");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("suspect target creature an opponent controls")
                && text.contains("remains on the battlefield")
                && text.contains("is goaded")
                && text.contains("players who have lost")
                && text.contains("goaded and/or suspected")
                && text.contains("untap them")
                && text.contains("haste"),
            "{text}"
        );
        s.cast(NAME).pass_all();
        assert!(!s.options().contains(&OptionDesc::Target {
            target: Target::Object(mine)
        }));
        s.target_object(id);
        if !early {
            s.pass_all();
            goad(&s, id, &[A]);
        }
        s.cast("Test Amber End").target(NAME).pass_all();
        if early {
            s.pass_all();
        }
        assert!(s.st.object(id).suspected);
        assert!(chars(&s.st, id).has(Keyword::Menace));
        goad(&s, id, &[]);
    }
}
#[test]
fn cr_701_60_a_second_suspicion_can_goad_and_control_changes_do_not_transfer_it() {
    let mut sc = scene();
    let id = sc.card(B, Battlefield, "Test Amber Fox");
    sc.card(B, Hand, "Test Amber Charm");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Seal")
        .target_object(id)
        .pass_all()
        .cast(NAME)
        .pass_all()
        .target_object(id)
        .pass_all();
    goad(&s, id, &[A]);
    s.pass().cast("Test Amber Charm").target(NAME).pass_all();
    let flag = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, flag).controller, B);
    goad(&s, id, &[A]);
}
#[test]
fn cr_702_26f_source_phasing_ends_the_duration_permanently() {
    for early in [true, false] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Test Amber Fox");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().target_object(id);
        let flag = s.find(A, Battlefield, NAME).unwrap();
        if !early {
            s.pass_all();
            goad(&s, id, &[A]);
        }
        execute(
            &mut s.st,
            GameAction::PhaseOut {
                objects: vec![flag],
            },
        );
        if early {
            s.pass_all();
        }
        execute(
            &mut s.st,
            GameAction::PhaseIn {
                objects: vec![flag],
            },
        );
        goad(&s, id, &[]);
        assert!(s.st.object(id).suspected);
    }
}
#[test]
fn cr_603_4_the_trigger_requires_two_losses_before_combat_begins() {
    for losses in 0..=2 {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Amber Loss"; 2]);
        let mut s = Script::new(sc.build());
        for p in [C, D].into_iter().take(losses) {
            s.cast("Test Amber Loss").target_player(p).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::BeginningOfCombat);
        assert_eq!(s.st.stack.len(), usize::from(losses == 2));
    }
}
#[test]
fn cr_611_2c_the_same_union_changes_control_untaps_and_gains_haste_once() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Amber Bell");
    sc.cards(
        A,
        Hand,
        &[
            "Test Amber Loss",
            "Test Amber Loss",
            "Test Amber Call",
            "Test Amber Seal",
        ],
    );
    let both = sc.card(B, Battlefield, "Test Amber Fox");
    let suspected = sc.card(B, Battlefield, "Test Amber Fox");
    let action = sc.card(B, Battlefield, "Test Amber Fox");
    let rule = sc.card(B, Battlefield, "Test Amber Otter");
    let own = sc.card(A, Battlefield, "Test Amber Fox");
    let untouched = sc.card(B, Battlefield, "Test Amber Fox");
    for id in [both, suspected, action, rule, own, untouched] {
        sc.tapped(id);
    }
    sc.counters(both, CounterKind::STUN, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all().target_object(both).pass_all();
    s.cast("Test Amber Call").target_object(action).pass_all();
    s.cast("Test Amber Seal").target_object(own).pass_all();
    for p in [C, D] {
        s.cast("Test Amber Loss").target_player(p).pass_all();
    }
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Amber Seal")
        .target_object(suspected)
        .pass_all();
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.pass_all();
        for id in [both, suspected, action, rule, own] {
            assert_eq!(chars(&g.st, id).controller, A);
            assert!(chars(&g.st, id).has(Keyword::Haste));
            assert_eq!(g.st.object(id).tapped, id == both);
        }
        assert_eq!(g.st.object(both).counters_of(CounterKind::STUN), 0);
        assert_eq!(chars(&g.st, untouched).controller, B);
        assert!(g.st.object(untouched).tapped);
        assert!(!chars(&g.st, untouched).has(Keyword::Haste));
        execute(&mut g.st, GameAction::ExpireEndOfTurn);
        for id in [both, suspected, action, rule] {
            assert_eq!(chars(&g.st, id).controller, B);
            assert!(!chars(&g.st, id).has(Keyword::Haste));
        }
        goad(g, both, &[A]);
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn unrelated_recipients_and_durations_stay_blocked() {
    for bad in [
        FLAG.replace("Goad$ True", "Goad$ False"),
        FLAG.replace("UntilHostLeavesPlay", "Permanent"),
        FLAG.replace("Untap$ True", "Untap$ False"),
        FLAG.replace("Creature.IsSuspected", "Artifact.IsSuspected"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
