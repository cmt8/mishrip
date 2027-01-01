//! D-1053. Chosen permanents and static turn actions. CR 114.4, 121.2c, 608.2b.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WALKER: &str = "Name:Test Dawn Weaver\nManaCost:3\nTypes:Legendary Planeswalker Jace\nLoyalty:3\n\
A:AB$ Pump | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | ValidTgts$ Artifact | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Beasts | SpellDescription$ Text.\n\
SVar:Beasts:DB$ Pump | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Lands\n\
SVar:Lands:DB$ Pump | ValidTgts$ Land | TargetMin$ 0 | TargetMax$ 1 | SubAbility$ Wake\n\
SVar:Wake:DB$ Untap | Defined$ Targeted.YouCtrl | SubAbility$ Rest\n\
SVar:Rest:DB$ Tap | Defined$ Targeted.YouDontCtrl | SubAbility$ Heal\n\
SVar:Heal:DB$ GainLife | Defined$ You | LifeAmount$ 3\n\
A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Dawn Weaver | Triggers$ Read | StaticAbilities$ Awaken | Stackable$ False | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Awaken:Mode$ UntapOtherPlayer | ValidCard$ Permanent.YouCtrl | ValidPlayer$ Opponent | Description$ Text.\n\
SVar:Read:Mode$ Phase | Phase$ Draw | ValidPlayer$ Opponent | Execute$ Cards | Static$ True | TriggerDescription$ Text.\n\
SVar:Cards:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Text.";
const GOLEM: &str =
    "Name:Test Alloy\nManaCost:1\nTypes:Artifact Creature Golem\nPT:2/2\nOracle:Text.";
const BEAR: &str = "Name:Test Cloud Bear\nManaCost:G\nTypes:Creature Bear\nPT:1/1\nOracle:Text.";
const TAKE: &str = "Name:Test Acquire\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Permanent | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SKIP: &str = "Name:Test Rest\nManaCost:1\nTypes:Enchantment\nR:Event$ BeginPhase | ActiveZones$ Battlefield | ValidPlayer$ You | Phase$ Draw | Skip$ True | Description$ Text.\nOracle:Skip your draw step.";
const DOUBLE: &str = "Name:Test Extra Page\nManaCost:1\nTypes:Artifact\n\
R:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Two | Description$ Text.\n\
SVar:Two:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:If you would draw a card, draw two cards instead.";
fn seal() -> String {
    format!(
        "Name:Test Seal\nManaCost:0\nTypes:Instant\nA:SP$ Effect | Name$ Emblem{}",
        WALKER.split_once("Name$ Emblem").unwrap().1
    )
}
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(
            &[WALKER, GOLEM, BEAR, TAKE, LIFT, SKIP, DOUBLE, &seal()],
            &[],
        ),
        1053,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 15);
    }
    let id = sc.card(A, Battlefield, "Test Dawn Weaver");
    sc.counters(id, CounterKind::LOYALTY, 3);
    (sc, id)
}
fn activate(s: &mut Script, id: ObjectId, index: u16) {
    s.pick("loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.index==index));
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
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
    panic!("did not reach {step:?}");
}
#[test]
fn control_is_checked_on_resolution_and_a_repeated_target_untaps_once() {
    for repeated in [false, true] {
        let (mut sc, id) = scene();
        let alloy = sc.card(A, Battlefield, "Test Alloy");
        sc.tapped(alloy);
        if repeated {
            sc.counters(alloy, CounterKind::STUN, 2);
        }
        let bear = sc.card(B, Battlefield, "Test Cloud Bear");
        sc.tapped(bear);
        let land = sc.card(C, Battlefield, "Forest");
        sc.card(A, Hand, "Test Acquire");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("up to one target artifact") && text.contains("opponent's draw step"),
            "{text}"
        );
        activate(&mut s, id, 1);
        s.target_object(alloy)
            .target_object(if repeated { alloy } else { bear })
            .target_object(land)
            .pay();
        if !repeated {
            s.cast("Test Acquire").target_object(bear).pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.st.object(alloy).tapped, repeated);
        assert_eq!(
            s.st.object(alloy).counters_of(CounterKind::STUN),
            u32::from(repeated)
        );
        assert_eq!(s.st.object(bear).tapped, repeated);
        assert!(s.st.object(land).tapped);
        assert_eq!(s.st.player(A).life, 23);
    }
}
#[test]
fn no_chosen_target_is_different_from_losing_all_legal_targets() {
    for (choose, keep) in [(false, false), (true, false), (true, true)] {
        let (mut sc, id) = scene();
        let alloy = sc.card(B, Battlefield, "Test Alloy");
        let land = sc.card(C, Battlefield, "Forest");
        sc.card(A, Hand, "Test Lift");
        let mut s = Script::new(sc.build());
        activate(&mut s, id, 1);
        s.respond(Response::Pick(vec![]));
        if choose {
            s.target_object(alloy);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        if keep {
            s.target_object(land);
        } else {
            s.respond(Response::Pick(vec![]));
        }
        s.pay();
        if choose {
            s.cast("Test Lift").target_object(alloy).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.object(land).tapped, keep);
        assert_eq!(s.st.player(A).life, if choose && !keep { 20 } else { 23 });
        assert_eq!(s.st.object(id).counters_of(CounterKind::LOYALTY), 4);
    }
}
#[test]
fn emblem_draws_follow_the_turn_draw_in_apnap_order_and_untaps_are_simultaneous() {
    let (mut sc, id) = scene();
    let land = sc.card(A, Battlefield, "Forest");
    let stunned = sc.card(A, Battlefield, "Island");
    let active = sc.card(B, Battlefield, "Mountain");
    for card in [land, stunned, active] {
        sc.tapped(card);
    }
    sc.counters(stunned, CounterKind::STUN, 2);
    sc.card(A, Hand, "Test Seal");
    sc.card(C, Hand, "Test Seal");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.pay().pass_all();
    assert!(s.find(A, Graveyard, "Test Dawn Weaver").is_some());
    s.cast("Test Seal").pass_all();
    s.pass().pass().cast("Test Seal").pass_all();
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    advance(&mut s, B, Step::Upkeep);
    assert!(!s.st.object(land).tapped && !s.st.object(active).tapped);
    assert!(s.st.object(stunned).tapped);
    assert_eq!(s.st.object(stunned).counters_of(CounterKind::STUN), 1);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert!(s.st.stack.is_empty());
    let drawn = s
        .events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(drawn, [B, C, A, A]);
    advance(&mut s, C, Step::Draw);
    assert_eq!(s.st.player(C).drawn_this_turn, 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
}
#[test]
fn each_emblem_draw_can_be_replaced() {
    let (mut sc, id) = scene();
    sc.card(A, Battlefield, "Test Extra Page");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.pay().pass_all();
    advance(&mut s, B, Step::Draw);
    assert_eq!(s.st.player(B).drawn_this_turn, 1);
    assert_eq!(s.st.player(A).drawn_this_turn, 2);
    assert!(s.st.stack.is_empty());
}
#[test]
fn skipping_the_draw_step_skips_the_emblem_draw() {
    let (mut sc, id) = scene();
    sc.card(B, Battlefield, "Test Rest");
    let mut s = Script::new(sc.build());
    activate(&mut s, id, 2);
    s.pay().pass_all();
    advance(&mut s, B, Step::PrecombatMain);
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    assert!(s.st.stack.is_empty());
}
#[test]
fn unsupported_subjects_or_extra_instructions_stay_blocked() {
    for bad in [
        WALKER.replace("Targeted.YouDontCtrl", "Targeted"),
        WALKER.replace("ValidTgts$ Artifact", "ValidTgts$ Player"),
        WALKER.replace("ValidTgts$ Land", "ValidTgts$ Land | NumAtt$ 1"),
        WALKER.replace(
            "ValidCard$ Permanent.YouCtrl",
            "ValidCard$ Permanent.OppCtrl",
        ),
        WALKER.replace("Defined$ You | NumCards$ 1", "Defined$ You | NumCards$ 2"),
        WALKER.replace(
            "Phase$ Draw | ValidPlayer$ Opponent",
            "Phase$ Draw | ValidPlayer$ You",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
