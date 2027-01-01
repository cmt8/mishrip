//! D-1177. Instant timing never grants a second loyalty activation.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUIDE: &str = "Name:Test Midnight Guide\nManaCost:0\nTypes:Planeswalker Ajani\nLoyalty:2\n\
 A:AB$ Effect | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Name$ Emblem — Test Midnight Guide | StaticAbilities$ Open | Stackable$ False | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Open:Mode$ CastWithFlash | ValidCard$ Planeswalker.YouCtrl | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.\nOracle:Text.";
const DAWN: &str = "Name:Test Dawn Guide\nManaCost:0\nTypes:Planeswalker Jace\nLoyalty:2\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const CHIME: &str = "Name:Test Chime\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(walker: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GUIDE, walker, CHIME], &[]),
        1177,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn dawn(sc: &mut Scenario, p: PlayerId) -> ObjectId {
    let id = sc.card(p, Battlefield, "Test Dawn Guide");
    sc.counters(id, CounterKind::LOYALTY, 2);
    id
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
}
fn upkeep(s: &mut Script, p: PlayerId) {
    for _ in 0..24 {
        if s.st.turn.active == p && s.st.turn.step == Step::Upkeep {
            return;
        }
        s.pass();
    }
    panic!("did not reach upkeep");
}
#[test]
fn the_emblem_works_after_the_maker_leaves_and_only_for_its_controller() {
    let mut sc = scene(DAWN);
    let guide = sc.card(A, Battlefield, "Test Midnight Guide");
    sc.counters(guide, CounterKind::LOYALTY, 2);
    let first = dawn(&mut sc, A);
    let other = dawn(&mut sc, B);
    sc.card(B, Hand, "Test Chime");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(guide)).join(" ");
    assert!(
        text.contains("loyalty abilities of planeswalkers you control any time"),
        "{text}"
    );
    s.activate("Test Midnight Guide");
    assert!(!offered(&s, first));
    s.pass_all();
    assert!(!s.st.still_there(guide));
    upkeep(&mut s, B);
    assert!(!offered(&s, other));
    s.cast("Test Chime").pass();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for t in [&mut s, &mut saved] {
        assert!(offered(t, first));
        t.activate("Test Dawn Guide");
        assert_eq!(t.st.stack.len(), 2);
        assert!(!offered(t, first));
        t.pass_all();
        assert_eq!(t.st.player(A).life, 44);
        assert!(!offered(t, other));
        t.pass();
        assert!(!offered(t, first));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
fn arrival() -> String {
    DAWN.replace("Loyalty:2","Loyalty:2\nK:Flash\nS:Mode$ CastWithFlash | ValidCard$ Card.Self+ThisTurnEntered | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.")
}
#[test]
fn entering_turn_changes_only_this_object_and_expires_at_the_turn_boundary() {
    let mut sc = scene(&arrival());
    let prior = dawn(&mut sc, B);
    sc.card(B, Hand, "Test Dawn Guide");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Dawn Guide").pass_all().pass();
    let fresh =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| id != prior)
            .unwrap();
    let text = rules_text(s.st.card_def(fresh)).join(" ");
    assert!(
        text.contains("as long as this planeswalker entered this turn"),
        "{text}"
    );
    assert!(offered(&s, fresh));
    assert!(!offered(&s, prior));
    upkeep(&mut s, B);
    assert!(!offered(&s, fresh));
}
#[test]
fn reject_changed_controller_zone_and_source() {
    for bad in [
        GUIDE.replace("Caster$ You", "Caster$ Opponent"),
        GUIDE.replace("Planeswalker.YouCtrl", "Planeswalker"),
        GUIDE.replace("Activated.Loyalty", "Activated"),
        GUIDE.replace("Caster$ You", "Caster$ You | EffectZone$ Graveyard"),
        arrival().replace("ThisTurnEntered", "ThisTurnEnteredFrom_Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2638. A granted activation creates an emblem. Its controller
// can differ from the controller of the Aura and its draw trigger.
const MANTLE: &str = "Name:Test Bright Mantle\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Planeswalker\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Planeswalker | AddAbility$ Make\n\
SVar:Make:AB$ Effect | Cost$ SubCounter<4/LOYALTY> | Planeswalker$ True | Name$ Emblem — Test Bright Mantle | StaticAbilities$ Fast | Stackable$ False | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Fast:Mode$ CastWithFlash | ValidCard$ Planeswalker.YouCtrl | ValidSA$ Activated.Loyalty | Caster$ You\n\
T:Mode$ Drawn | ValidCard$ Card.YouCtrl | TriggerZones$ Battlefield | Execute$ Charge | TriggerDescription$ Text.\n\
SVar:Charge:DB$ PutCounter | Defined$ Enchanted | CounterType$ LOYALTY | CounterNum$ 1\nOracle:Grant \"Create an emblem with 'You may activate the abilities faster.'\"";
const BOOK: &str = "Name:Test Book\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn mantle(counters: u32) -> (Script, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MANTLE, DAWN, GUIDE, CHIME, BOOK], &[]),
        2638,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let host = sc.card(A, Battlefield, "Test Dawn Guide");
    sc.counters(host, CounterKind::LOYALTY, counters);
    let aura = sc.card(B, Battlefield, "Test Bright Mantle");
    sc.attach(aura, host);
    let other = sc.card(A, Battlefield, "Test Midnight Guide");
    sc.counters(other, CounterKind::LOYALTY, 2);
    let rival = dawn(&mut sc, B);
    sc.card(A, Hand, "Test Chime");
    sc.card(B, Hand, "Test Book");
    (Script::new(sc.build()), host, aura, other, rival)
}
fn granted(s: &Script, id: ObjectId) -> bool {
    s.has(|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.granted))
}
fn grant_emblem(s: &mut Script, id: ObjectId) {
    s.pick("granted loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id && ability.granted)).pay();
}
#[test]
fn the_aura_controller_draws_and_the_enchanted_planeswalker_controller_gets_the_emblem() {
    let (mut s, host, aura, other, rival) = mantle(2);
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("emblem with 'You may activate loyalty abilities")
            && text.contains("enchanted planeswalker"),
        "{text}"
    );
    s.cast("Test Chime").pay().pass_all();
    assert!(s.st.stack.is_empty());
    assert!(!granted(&s, host));
    s.pass().cast("Test Book").pay().pass_all();
    if matches!(s.decision().prim, engine_core::Primitive::Order) {
        s.respond(engine_core::Response::Order(vec![0, 1]));
    }
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(host).counters_of(CounterKind::LOYALTY), 4);
    assert!(granted(&s, host));
    grant_emblem(&mut s, host);
    assert!(!s.st.still_there(host) && !s.st.still_there(aura));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        upkeep(g, B);
        assert!(!offered(g, rival));
        g.pass();
        assert!(offered(g, other));
        g.activate("Test Midnight Guide");
        assert_eq!(g.st.stack.len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_grant_and_printed_activation_share_the_turn_limit() {
    for first_granted in [false, true] {
        let (mut s, host, ..) = mantle(6);
        assert!(granted(&s, host));
        if first_granted {
            grant_emblem(&mut s, host);
        } else {
            s.pick("printed loyalty",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==host && !ability.granted));
        }
        s.pass_all();
        assert!(!offered(&s, host));
        upkeep(&mut s, B);
        s.pass();
        assert_eq!(offered(&s, host), first_granted);
    }
}
#[test]
fn preserve_optional_and_nested_grant_checks() {
    for bad in [
        MANTLE.replace("Caster$ You", "Caster$ Player"),
        MANTLE.replace("ValidSA$ Activated.Loyalty", "ValidSA$ Activated"),
        MANTLE.replace("Oracle:Grant", "Oracle:You may grant"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
