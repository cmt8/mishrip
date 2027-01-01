//! D-1113. Choose a maximal set, then untap together.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LAND: &str = "Name:Test Early Frost\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ Continuous | Affected$ Player | AddKeyword$ UntapAdjust:Land:1 | IsPresent$ Card.Self+untapped | Description$ Text.\nSVar:NonStackingEffect:True\nOracle:Text.";
const NONBASIC: &str = "Name:Test Shallow Frost\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Player | AddKeyword$ UntapAdjust:Land.nonBasic:1 | Description$ Text.\nOracle:Text.";
const ANIMALS: &str = "Name:Test Long Night\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Player | AddKeyword$ UntapAdjust:Creature:1 | Description$ Text.\nOracle:Text.";
const ITEMS: &str = "Name:Test Long Dawn\nManaCost:2\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ You | AddKeyword$ UntapAdjust:Artifact:1 | Description$ Text.\nOracle:Text.";
const SEAL: &str = "Name:Test Frost Seal\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | Name$ Emblem — Test Frost Seal | StaticAbilities$ Limit | Stackable$ False | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Limit:Mode$ Continuous | Affected$ Player.Opponent | AddKeyword$ UntapAdjust:Permanent:2 | Description$ Text.\nOracle:Text.";
const DAWN: &str = "Name:Test Other Dawn\nManaCost:2\nTypes:Artifact\nS:Mode$ UntapOtherPlayer | ValidCard$ Permanent.YouCtrl | Description$ Text.\nOracle:Text.";
const THAW: &str = "Name:Test Thawing Sun\nManaCost:0\nTypes:Instant\nA:SP$ UntapAll | ValidCards$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Red Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/3\nOracle:";
const HILL: &str =
    "Name:Test Red Hill\nManaCost:no cost\nTypes:Land Creature Beast\nPT:2/4\nOracle:";
const CRAG: &str = "Name:Test Red Crag\nManaCost:no cost\nTypes:Land Mountain\nOracle:";
const SNOW: &str = "Name:Test Snow Gear\nManaCost:2\nTypes:Artifact\nR:Event$ Untap | ValidCard$ Card.Self | ValidStepTurnToController$ You | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                LAND, NONBASIC, ANIMALS, ITEMS, SEAL, DAWN, THAW, FOX, HILL, CRAG, SNOW,
            ],
            &[],
        ),
        1113,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn tapped(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, name);
    sc.tapped(id);
    id
}
fn advance(s: &mut Script) {
    for _ in 0..15 {
        if s.st.turn.active == B {
            return;
        }
        s.pass();
    }
    panic!("no new turn");
}
fn choose(s: &mut Script, id: ObjectId) {
    assert_eq!(
        (s.st.turn.step, s.kind(), s.who()),
        (Step::Untap, ChoiceKind::ChooseUntap, B)
    );
    s.pick("untap this permanent", |_, o| {
        *o == OptionDesc::Card { card: id }
    });
}
#[test]
fn overlapping_limits_allow_one_land_creature_or_two_separate_permanents() {
    for together in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Early Frost");
        sc.card(A, Battlefield, "Test Long Night");
        let hill = tapped(&mut sc, B, "Test Red Hill");
        let fox = tapped(&mut sc, B, "Test Red Fox");
        let land = tapped(&mut sc, B, "Forest");
        let free = tapped(&mut sc, B, "Test Other Dawn");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("one land") && text.contains("untapped"),
            "{text}"
        );
        advance(&mut s);
        assert_eq!(s.options().len(), 3);
        let hash = s.st.state_hash();
        assert!(engine_core::step(&mut s.st, Response::Pick(vec![])).is_err());
        assert_eq!(s.st.state_hash(), hash);
        assert!(s.st.object(free).tapped);
        choose(&mut s, if together { hill } else { fox });
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert!(!s.st.object(free).tapped);
        assert_eq!(s.st.object(hill).tapped, !together);
        assert_eq!(s.st.object(fox).tapped, together);
        assert_eq!(s.st.object(land).tapped, together);
    }
}
#[test]
fn a_stun_replaces_the_chosen_attempt_and_never_opens_a_second_slot() {
    for take_stun in [false, true] {
        let mut sc = scene();
        let source = sc.card(A, Battlefield, "Test Shallow Frost");
        sc.card(B, Battlefield, "Test Shallow Frost");
        let hill = tapped(&mut sc, B, "Test Red Hill");
        let crag = tapped(&mut sc, B, "Test Red Crag");
        let basic = tapped(&mut sc, B, "Mountain");
        sc.counters(hill, CounterKind::STUN, 1);
        sc.card(B, Hand, "Test Thawing Sun");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(text.contains("one nonbasic land"), "{text}");
        advance(&mut s);
        assert_eq!(
            s.options(),
            [
                OptionDesc::Card { card: hill },
                OptionDesc::Card { card: crag }
            ]
        );
        choose(&mut s, if take_stun { hill } else { crag });
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert!(s.st.object(hill).tapped);
        assert_eq!(
            s.st.object(hill).counters_of(CounterKind::STUN),
            u32::from(!take_stun)
        );
        assert_eq!(s.st.object(crag).tapped, take_stun);
        assert!(!s.st.object(basic).tapped);
        s.cast("Test Thawing Sun").pass_all();
        assert!(!s.st.object(crag).tapped);
        assert_eq!(s.st.object(hill).tapped, !take_stun);
    }
}
#[test]
fn a_source_untapping_with_the_lands_does_not_retroactively_limit_them() {
    let mut sc = scene();
    let source = tapped(&mut sc, B, "Test Early Frost");
    let first = tapped(&mut sc, B, "Mountain");
    let second = tapped(&mut sc, B, "Island");
    let mut s = Script::new(sc.build());
    advance(&mut s);
    assert_eq!(s.st.turn.step, Step::Upkeep);
    for id in [source, first, second] {
        assert!(!s.st.object(id).tapped);
    }
}
#[test]
fn nonparticipants_and_prohibited_untaps_do_not_use_an_allowance() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Long Dawn");
    let cannot = tapped(&mut sc, B, "Test Snow Gear");
    sc.counters(cannot, CounterKind::STUN, 1);
    let only = tapped(&mut sc, B, "Test Early Frost");
    let other = tapped(&mut sc, A, "Test Other Dawn");
    let item = tapped(&mut sc, A, "Test Early Frost");
    let mut s = Script::new(sc.build());
    advance(&mut s);
    assert_eq!(s.st.turn.step, Step::Upkeep);
    assert!(s.st.object(cannot).tapped);
    assert_eq!(s.st.object(cannot).counters_of(CounterKind::STUN), 1);
    for id in [only, other, item] {
        assert!(!s.st.object(id).tapped);
    }
}
#[test]
fn an_emblem_limit_resumes_after_the_first_of_two_choices() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Frost Seal");
    let hill = tapped(&mut sc, B, "Test Red Hill");
    let fox = tapped(&mut sc, B, "Test Red Fox");
    let land = tapped(&mut sc, B, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Frost Seal").pass_all();
    advance(&mut s);
    choose(&mut s, fox);
    assert_eq!(s.options().len(), 2);
    assert!(s.st.object(fox).tapped);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, land);
        assert_eq!(g.st.turn.step, Step::Upkeep);
        assert!(g.st.object(hill).tapped);
        assert!(!g.st.object(fox).tapped);
        assert!(!g.st.object(land).tapped);
        assert_eq!(g.count(|e| matches!(e, Event::Untapped { .. })), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn unsupported_scopes_and_variable_limits_remain_blocked() {
    for bad in [
        LAND.replace("Land:1", "Land:X"),
        LAND.replace("Land:1", "Land:0"),
        LAND.replace("Land:1", "Creature.OppCtrl:1"),
        LAND.replace("Land:1", "Land:1:Card"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
