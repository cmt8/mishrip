//! D-2256. CR 603.7c. One group, one delayed trigger, no new targets.
use card_model::{CardType, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    layers::{chars, controller_of},
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE: &str = "Test Timekeeper";
const OTHER: &str = "Test Companion";
const PHASE:&str="A:AB$ Pump | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Planeswalker.YouCtrl+Other | TargetMin$ 0 | TargetMax$ 2 | SubAbility$ Later | SpellDescription$ Text.
SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End Of Turn | ValidPlayer$ Player | Execute$ Hide | RememberObjects$ Targeted
SVar:Hide:DB$ Phases | Defined$ DelayTriggerRememberedLKI";
const RETURN:&str="A:AB$ ChangeZone | Origin$ Battlefield | Destination$ Hand | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | ValidTgts$ Permanent.nonLand+OppCtrl | TargetMin$ 0 | TargetMax$ Each | TargetsForEachPlayer$ True | SpellDescription$ Text.
SVar:Each:PlayerCountOpponents$Amount";
const CHANGE:&str="A:AB$ Animate | Cost$ SubCounter<7/LOYALTY> | Planeswalker$ True | Ultimate$ True | ValidTgts$ Artifact.YouCtrl | Power$ 9 | Toughness$ 9 | Types$ Artifact,Creature,Construct | RemoveCreatureTypes$ True | Keywords$ Vigilance & Indestructible | Duration$ Permanent | staticAbilities$ Sneak | SpellDescription$ Text.
SVar:Sneak:Mode$ CantBlockBy | ValidAttacker$ Creature.Self";
const WALKER: &str =
    "Name:Test Companion\nManaCost:0\nTypes:Planeswalker Teferi\nLoyalty:3\nOracle:";
const TAG: &str = "Name:Test Tag\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Permanent\nOracle:Enchant permanent";
const RETURN_ONE: &str = "Name:Test Retreat\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | ValidTgts$ Permanent | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const THEFT: &str = "Name:Test Transfer\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STONE: &str = "Name:Test Stone\nManaCost:1\nTypes:Artifact Creature Treasure Fish\nK:Flying\nPT:1/1\nOracle:Flying";
fn source(ability: &str) -> String {
    let text = match ability {
        RETURN => "Return a target permanent controlled by each opponent.",
        CHANGE => "Change target artifact you control.",
        _ => "Phase out up to two other target planeswalkers you control later.",
    };
    format!(
        "Name:{SOURCE}\nManaCost:3 U\nTypes:Legendary Planeswalker Jace\nLoyalty:8\n{ability}\nOracle:{text}"
    )
}
fn scene(ability: &str) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[&source(ability), WALKER, TAG, THEFT, RETURN_ONE, STONE],
            &[],
        ),
        2256,
    );
    let id = sc.card(A, Battlefield, SOURCE);
    sc.counters(id, CounterKind::LOYALTY, 8);
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 12);
    }
    (sc, id)
}
fn companion(sc: &mut Scenario, owner: PlayerId) -> ObjectId {
    let id = sc.card(owner, Battlefield, OTHER);
    sc.counters(id, CounterKind::LOYALTY, 3);
    id
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..240 {
        if s.kind() == ChoiceKind::Priority && s.st.turn.active == p && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("did not reach {step:?}");
}
fn target(id: ObjectId) -> OptionDesc {
    OptionDesc::Target {
        target: Target::Object(id),
    }
}

#[test]
fn cr_603_7c_one_trigger_and_the_current_controller_determines_the_untap() {
    let (mut sc, source) = scene(PHASE);
    let x = companion(&mut sc, A);
    let y = companion(&mut sc, A);
    companion(&mut sc, B);
    let tag = sc.card(C, Battlefield, "Test Tag");
    sc.attach(tag, x);
    sc.card(B, Hand, "Test Transfer");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("Up to two other target planeswalkers you control phase out at the beginning of the next end step"),
        "{text}"
    );
    s.activate(SOURCE);
    assert_eq!(s.options(), [target(x), target(y)]);
    s.target_object(x);
    assert_eq!(s.options(), [target(y)]);
    s.target_object(y).pass_all();
    assert_eq!(s.st.object(source).counters_of(CounterKind::LOYALTY), 9);
    assert_eq!(s.st.delayed.len(), 1);
    s.pass().cast("Test Transfer").target_object(x).pass_all();
    assert_eq!(controller_of(&s.st, x), B);
    assert_eq!(s.st.object(x).zone, Battlefield);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for s in [&mut s, &mut loaded] {
        advance(s, A, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].all_targets().count(), 0);
        assert_eq!(s.st.stack[0].remembered, vec![x, y]);
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::PhasedOut { .. })), 1);
        for id in [x, y, tag] {
            assert_eq!(s.st.object(id).zone, PhasedOut);
        }
        advance(s, B, Step::PrecombatMain);
        for id in [x, tag] {
            assert_eq!(s.st.object(id).zone, Battlefield);
        }
        assert_eq!(s.st.object(y).zone, PhasedOut);
        advance(s, A, Step::PrecombatMain);
        for id in [x, y] {
            assert_eq!(s.st.object(id).zone, Battlefield);
            assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 3);
        }
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn cr_608_2b_illegal_targets_are_excluded_before_scheduling() {
    for choose_both in [true, false] {
        let (mut sc, _) = scene(PHASE);
        let x = companion(&mut sc, A);
        let y = companion(&mut sc, A);
        sc.card(B, Hand, "Test Transfer");
        let mut s = Script::new(sc.build());
        s.activate(SOURCE).target_object(x);
        if choose_both {
            s.target_object(y);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pass()
            .cast("Test Transfer")
            .target_object(x)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(choose_both));
        advance(&mut s, A, Step::End);
        if choose_both {
            assert_eq!(s.st.stack[0].remembered, vec![y]);
            s.pass_all();
            assert_eq!(s.st.object(y).zone, PhasedOut);
        } else {
            assert!(s.st.stack.is_empty());
        }
        assert_eq!(s.st.object(x).zone, Battlefield);
    }
}

#[test]
fn cr_400_7_the_returned_object_and_a_zero_target_group_are_unaffected() {
    for choose in [false, true] {
        let (mut sc, _) = scene(PHASE);
        let x = companion(&mut sc, A);
        companion(&mut sc, A);
        sc.card(A, Hand, "Test Retreat");
        let mut s = Script::new(sc.build());
        s.activate(SOURCE);
        if choose {
            s.target_object(x);
        }
        s.respond(Response::Pick(vec![])).pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        s.cast("Test Retreat")
            .target_object(x)
            .pass_all()
            .cast(OTHER)
            .pass_all();
        advance(&mut s, A, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::PhasedOut { .. })), 0);
    }
}

#[test]
fn cr_601_2c_return_one_nonland_per_opponent() {
    let (mut sc, _) = scene(RETURN);
    let x = companion(&mut sc, B);
    let y = companion(&mut sc, B);
    let z = companion(&mut sc, C);
    sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate(SOURCE);
    assert_eq!(s.options(), [target(x), target(y)]);
    s.target_object(x);
    assert_eq!(s.options(), [target(z)]);
    s.target_object(z).pass_all();
    assert_eq!(s.st.object(y).zone, Battlefield);
    for p in [B, C] {
        assert!(s.find(p, Hand, OTHER).is_some());
    }
}

#[test]
fn cr_205_1b_animate_replaces_only_creature_subtypes() {
    let (mut sc, source) = scene(CHANGE);
    // An untapped flyer could otherwise block.
    sc.card(B, Battlefield, "Test Stone");
    let id = sc.card(A, Battlefield, "Test Stone");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(text.contains("can't be blocked"), "{text}");
    s.activate(SOURCE).target_object(id).pass_all();
    let before = s.st.player(B).life;
    advance(&mut s, A, Step::BeginningOfCombat);
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: id,
            defender: B,
        }
    });
    advance(&mut s, B, Step::PrecombatMain);
    assert_eq!(s.st.player(B).life, before - 9);
    assert!(!s.st.object(id).tapped);
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
    assert!(c.has_subtype("Construct") && c.has_subtype("Treasure") && !c.has_subtype("Fish"));
    assert_eq!((c.power, c.toughness), (Some(9), Some(9)));
    for k in [Keyword::Flying, Keyword::Vigilance, Keyword::Indestructible] {
        assert!(c.has(k));
    }
}

#[test]
fn cr_603_7c_the_end_of_combat_trigger_tracks_a_single_attacker() {
    let veil="Name:Test Hidden Path
ManaCost:2
Types:Enchantment
T:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ Delay | TriggerDescription$ Text.
SVar:Delay:DB$ DelayedTrigger | Mode$ Phase | Phase$ EndCombat | ValidPlayer$ Player | Execute$ Hide | RememberObjects$ TriggeredAttackerLKICopy
SVar:Hide:DB$ Phases | Defined$ DelayTriggerRememberedLKI
Oracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[veil, STONE], &[]),
        2260,
    );
    sc.turn(A, Step::BeginningOfCombat);
    let path = sc.card(A, Battlefield, "Test Hidden Path");
    let [x, y]: [ObjectId; 2] = sc
        .cards(A, Battlefield, &["Test Stone"; 2])
        .try_into()
        .unwrap();
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(path)).join(" ");
    assert!(text.contains("at end of combat, it phases out"), "{text}");
    s.pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: x,
            defender: B,
        }
    });
    s.respond(Response::Pick(vec![])).pass_all();
    advance(&mut s, A, Step::EndOfCombat);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.object(x).zone, PhasedOut);
    assert_eq!(s.st.object(y).zone, Battlefield);
}

#[test]
fn reject_changed_filters_and_delays() {
    for (old, new) in [
        (
            "Planeswalker.YouCtrl+Other",
            "Planeswalker.YouCtrl+Other+Tapped",
        ),
        ("ValidPlayer$ Player", "ValidPlayer$ You"),
        ("RememberObjects$ Targeted", "RememberObjects$ Self"),
        ("DelayTriggerRememberedLKI", "Self"),
        ("DB$ Phases", "DB$ Phases | PhaseIn$ True"),
    ] {
        let bad = source(&PHASE.replace(old, new));
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
