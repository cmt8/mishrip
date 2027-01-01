//! D-1411. The attacked player's hand at resolution, not the hand at declaration.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const RAID: &str = "Name:Test Brass Thief\nManaCost:3 U\nTypes:Creature Rogue\nPT:2/4\n\
T:Mode$ Attacks | Attacked$ Player | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\n\
SVar:Take:DB$ ChangeZoneAll | Origin$ Hand | Destination$ Exile | Defined$ TriggeredDefendingPlayer | ChangeType$ Card | RememberChanged$ True | SubAbility$ Refill\n\
SVar:Refill:DB$ Draw | NumCards$ Count | Defined$ TriggeredDefendingPlayer | SubAbility$ Permit\n\
SVar:Count:Remembered$Amount\n\
SVar:Permit:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Use | ForgetOnMoved$ Exile | Duration$ Permanent | SubAbility$ End\n\
SVar:Use:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreColor$ True | Description$ Text.\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Whenever this creature attacks a player, exile that player's hand. That player draws that many cards. You may play those cards for as long as they remain exiled. You may spend mana as though it were mana of any color to cast spells this way.";
const BREAK: &str = "Name:Test Rush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TEA: &str = "Name:Test Hot Tea\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Sage\nManaCost:4\nTypes:Legendary Planeswalker Toy\nLoyalty:4\nA:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[RAID, BREAK, TEA, WALKER], &[]),
        1411,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Brass Thief");
    sc.card(A, Battlefield, "Island");
    sc.card(C, Hand, "Swamp");
    sc
}
fn attack(s: &mut Script) {
    s.pass_all();
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn exile_then_count_then_grant_permission_even_after_the_thief_leaves() {
    let mut sc = setup();
    sc.cards(B, Hand, &["Test Rush", "Test Hot Tea", "Plains"]);
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, "Test Brass Thief").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("attacks a player")
            && text.contains("hand")
            && text.contains("mana of any color"),
        "{text}"
    );
    attack(&mut s);
    s.pass()
        .cast("Test Rush")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: B, .. })), 2);
    assert!(s.find(B, Graveyard, "Test Rush").is_some());
    assert!(s.find(C, Hand, "Swamp").is_some());
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        let land = g.find(B, Exile, "Plains").unwrap();
        assert!(!g.options().contains(&OptionDesc::PlayLand { card: land }));
        g.cast("Test Hot Tea").pay().pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert!(g.find(B, Graveyard, "Test Hot Tea").is_some());
        for _ in 0..12 {
            if g.st.turn.step == Step::PostcombatMain {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => g.pass_all(),
                ChoiceKind::DeclareBlockers => g.respond(Response::Pick(vec![])),
                other => panic!("{other:?}"),
            };
        }
        assert_eq!(g.st.turn.step, Step::PostcombatMain);
        g.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        assert!(g.st.zones.exile.is_empty());
        let played = g.find(B, Battlefield, "Plains").unwrap();
        assert_eq!(engine_core::layers::controller_of(&g.st, played), A);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn an_attack_on_a_planeswalker_does_not_exile_its_controllers_cards() {
    let mut sc = setup();
    sc.card(B, Hand, "Test Hot Tea");
    let walker = sc.card(B, Battlefield, "Test Sage");
    sc.counters(walker, CounterKind::LOYALTY, 4);
    let mut s = Script::new(sc.build());
    s.pass_all().pick(
        "walker",
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..}if *planeswalker==walker),
    );
    assert!(s.st.stack.is_empty());
    assert!(s.find(B, Hand, "Test Hot Tea").is_some());
}
#[test]
fn an_empty_hand_gives_nothing_and_draws_nothing() {
    let mut s = Script::new(setup().build());
    attack(&mut s);
    s.pass_all();
    assert!(s.st.zones.exile.is_empty());
    assert!(s.st.zones.hands[1].is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
}
#[test]
fn other_zone_and_event_bindings_remain_blocked() {
    for bad in [
        RAID.replace("TriggeredDefendingPlayer", "TriggeredAttackingPlayer"),
        RAID.replace("Origin$ Hand", "Origin$ Graveyard"),
        RAID.replace("ChangeType$ Card", "ChangeType$ Creature"),
        RAID.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
