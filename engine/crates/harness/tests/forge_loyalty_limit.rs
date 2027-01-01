//! D-953. See docs/rules-notes/d953-loyalty-twice.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Marsh Beacon";
const FIRST: &str = "Test Marsh Artist";
const OTHER: &str = "Test Marsh Weaver";
const LIGHT: &str = "Name:Test Marsh Beacon\nManaCost:0\nTypes:Enchantment\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Away | TriggerDescription$ Text.\n\
 SVar:Away:DB$ ChangeZone | ValidTgts$ Permanent.Other+YouCtrl | Mandatory$ True | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Wait\n\
 SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Back | TriggerDescription$ Text. | RememberObjects$ RememberedLKI | SubAbility$ Forget\n\
 SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Forget:DB$ Cleanup | ClearRemembered$ True\n\
 S:Mode$ NumLoyaltyAct | ValidCard$ Planeswalker.YouCtrl | Twice$ True | Description$ Text.\nOracle:Choose another target permanent you control.";
const ARTIST: &str = "Name:Test Marsh Artist\nManaCost:1\nTypes:Planeswalker Artist\nLoyalty:3\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\n\
 A:AB$ Draw | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WEAVER: &str = "Name:Test Marsh Weaver\nManaCost:2\nTypes:Planeswalker Weaver\nLoyalty:2\n\
 S:Mode$ NumLoyaltyAct | ValidCard$ Card.Self | Twice$ True | Description$ Text.\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Marsh Snuff\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const STEAL: &str = "Name:Test Marsh Piracy\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

const QUICK: &str = "Name:Test Marsh Duelist\nManaCost:1\nTypes:Planeswalker Duelist\nLoyalty:3\n\
 S:Mode$ CastWithFlash | ValidCard$ Card.Self | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LIGHT, ARTIST, WEAVER, BREAK, STEAL, QUICK], &[]),
        953,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}
fn walker(sc: &mut Scenario, p: PlayerId, name: &str) -> ObjectId {
    let id = sc.card(p, Battlefield, name);
    sc.counters(id, CounterKind::LOYALTY, 3);
    id
}
fn offered(s: &Script, id: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
        .count()
}

#[test]
fn cr_606_3_two_limits_still_allow_only_two_activations_per_object() {
    let mut sc = setup(Step::PrecombatMain);
    let beacon = sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, NAME);
    let artist = walker(&mut sc, A, FIRST);
    let weaver = walker(&mut sc, A, OTHER);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(beacon)).join(" ");
    assert!(
        text.contains("loyalty abilities of planeswalkers you control twice each turn"),
        "{text}"
    );
    s.activate(FIRST);
    assert_eq!(offered(&s, artist), 0);
    s.pass_all();
    assert_eq!(offered(&s, artist), 2);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        let (idx, _) = g
            .options()
            .iter()
            .enumerate()
            .rev()
            .find(|(_, o)| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==artist))
            .unwrap();
        g.respond(engine_core::Response::Pick(vec![idx])).pass_all();
        assert_eq!(offered(g, artist), 0);
        assert_eq!(g.st.zones.hands[A.index()].len(), 1);
        g.activate(OTHER).pass_all().activate(OTHER).pass_all();
        assert_eq!(offered(g, weaver), 0);
        assert_eq!(g.st.loyalty_activated, vec![artist, artist, weaver, weaver]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_611_3a_a_permission_must_still_apply_when_acting() {
    let mut sc = setup(Step::PrecombatMain);
    let beacon = sc.card(A, Battlefield, NAME);
    let artist = walker(&mut sc, A, FIRST);
    let weaver = walker(&mut sc, A, OTHER);
    sc.card(A, Hand, "Test Marsh Snuff");
    let mut s = Script::new(sc.build());
    s.activate(FIRST).pass_all();
    assert_eq!(offered(&s, artist), 2);
    s.cast("Test Marsh Snuff").target_object(beacon).pass_all();
    assert_eq!(offered(&s, artist), 0);
    s.activate(OTHER).pass_all();
    assert_eq!(offered(&s, weaver), 1);
    s.activate(OTHER).pass_all();
    assert_eq!(offered(&s, weaver), 0);
}

#[test]
fn cr_400_7_the_delayed_return_survives_the_permission_source() {
    let mut sc = setup(Step::PostcombatMain);
    sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Marsh Snuff");
    let artist = walker(&mut sc, B, FIRST);
    sc.st.objects.get_mut(&artist).unwrap().controller = A;
    let mut s = Script::new(sc.build());
    s.activate(FIRST).pass_all();
    assert_eq!(offered(&s, artist), 0);
    s.cast(NAME).pass_all().target_object(artist).pass_all();
    assert!(s.find(B, Exile, FIRST).is_some());
    s.cast("Test Marsh Snuff").target(NAME).pass_all();
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    s.pass_all();
    let fresh = s.find(B, Battlefield, FIRST).unwrap();
    assert_ne!(fresh, artist);
    assert_eq!(chars(&s.st, fresh).controller, B);
    assert!(!s.st.loyalty_activated.contains(&fresh));
}

#[test]
fn cr_606_3_each_controller_needs_its_own_permission() {
    let mut sc = setup(Step::PrecombatMain);
    sc.card(B, Battlefield, NAME);
    let artist = walker(&mut sc, A, FIRST);
    sc.card(A, Hand, "Test Marsh Piracy");
    let mut s = Script::new(sc.build());
    s.activate(FIRST).pass_all();
    assert_eq!(offered(&s, artist), 0);
    s.cast("Test Marsh Piracy").target(NAME).pass_all();
    assert_eq!(offered(&s, artist), 2);
    s.activate(FIRST).pass_all();
    assert_eq!(offered(&s, artist), 0);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn cr_606_3_a_change_of_controller_does_not_reset_the_count() {
    for permission in [false, true] {
        let mut sc = setup(Step::PrecombatMain);
        if permission {
            sc.card(A, Battlefield, NAME);
        }
        let walker = walker(&mut sc, B, "Test Marsh Duelist");
        sc.card(A, Hand, "Test Marsh Piracy");
        let mut s = Script::new(sc.build());
        s.cast("Test Marsh Piracy").target_object(walker).pass();
        s.activate("Test Marsh Duelist").pass_all().pass_all();
        assert_eq!(chars(&s.st, walker).controller, A);
        assert_eq!(offered(&s, walker), usize::from(permission));
        if permission {
            s.activate("Test Marsh Duelist");
            assert_eq!(offered(&s, walker), 0);
        }
    }
}

#[test]
fn unsupported_amounts_conditions_and_ability_scopes_are_rejected() {
    for bad in [
        LIGHT.replace("Twice$ True", "Twice$ False"),
        LIGHT.replace("Twice$ True", "Additional$ 1"),
        LIGHT.replace("Twice$ True", "Twice$ True | OnlySourceAbs$ True"),
        LIGHT.replace("Planeswalker.YouCtrl", "Planeswalker"),
        LIGHT.replace("Twice$ True", "Twice$ True | CheckSVar$ X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
