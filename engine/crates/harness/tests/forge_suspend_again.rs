//! D-998. See docs/rules-notes/d998-suspend-again.md.
use card_model::{CounterKind as C, ManaType::Red, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FEAST: &str = "Name:Test Amber Feast\nManaCost:0\nTypes:Sorcery\nK:Suspend:3:G\n\
 A:SP$ Draw | NumCards$ 1 | SubAbility$ Rest | SpellDescription$ Text.\n\
 SVar:Rest:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | WithCountersType$ TIME | WithCountersAmount$ 1\nOracle:Text.";
const FIRE: &str = "Name:Test Amber Glow\nManaCost:0\nTypes:Sorcery\nK:Suspend:4:R\n\
 A:SP$ Mana | ValidTgts$ Opponent | Produced$ R | Amount$ H | PersistentMana$ True | Defined$ You | SubAbility$ Rest | SpellDescription$ Text.\n\
 SVar:H:TargetedPlayer$CardsInHand\n\
 SVar:Rest:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | WithCountersType$ TIME | WithCountersAmount$ 2\nOracle:Text.";
const KILL: &str = "Name:Test Amber Dust\nManaCost:0\nTypes:Instant\nK:Suspend:3:B\n\
 A:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Rest | SpellDescription$ Text.\n\
 SVar:Rest:DB$ ChangeZone | Origin$ Stack | Destination$ Exile | WithCountersType$ TIME | WithCountersAmount$ 2\nOracle:Text.";
const COPY: &str = "Name:Test Amber Pool\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy it. You may choose new targets for the copy.";
const SWAN: &str = "Name:Test Amber Swan\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nOracle:";
const STOP: &str = "Name:Test Amber Wall\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const DRAW: &str = "Name:Test Amber Gift\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FEAST, FIRE, KILL, COPY, SWAN, STOP, DRAW], &[]),
        998,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 14);
    }
    sc
}
fn go(s: &mut Script, who: PlayerId, step: Step) {
    for _ in 0..100 {
        if s.st.turn.active == who && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
    }
    panic!("unreached step");
}
fn check(s: &Script, name: &str, expected: u32) -> ObjectId {
    let id = s.find(A, Exile, name).unwrap();
    assert_eq!(s.st.object(id).counters_of(C::TIME), expected);
    id
}
#[test]
fn normal_cast_then_free_cast_produces_another_suspended_card_each_time() {
    let mut sc = setup();
    let card = sc.card(A, Hand, "Test Amber Feast");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("Suspend 3") && text.contains("time counter on it"),
        "{text}"
    );
    s.cast("Test Amber Feast").pass_all();
    let first = check(&s, "Test Amber Feast", 1);
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    go(&mut s, A, Step::Upkeep);
    s.pass_all().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Pick(vec![0])).pass_all();
        let second = check(g, "Test Amber Feast", 1);
        assert_ne!(first, second);
        assert_eq!(g.st.zones.hands[A.index()].len(), 2);
        assert!(g.find(A, Graveyard, "Test Amber Feast").is_none());
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn a_copy_draws_but_only_the_real_spell_card_can_stay_in_exile() {
    let mut sc = setup();
    sc.cards(A, Hand, &["Test Amber Feast", "Test Amber Pool"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Feast");
    let original = s.st.stack[0].id;
    s.cast("Test Amber Pool")
        .target_object(original)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.zones.exile.is_empty());
    s.pass_all();
    check(&s, "Test Amber Feast", 1);
    assert_eq!(s.st.zones.exile.len(), 1);
    assert_eq!(s.st.zones.hands[0].len(), 2);
    assert_eq!(
        s.count(|e| matches!(e,Event::Resolved{spell} if *spell==original)),
        1
    );
}
#[test]
fn a_countered_spell_or_one_whose_only_target_is_illegal_goes_to_the_graveyard() {
    let mut sc = setup();
    sc.cards(
        A,
        Hand,
        &[
            "Test Amber Feast",
            "Test Amber Wall",
            "Test Amber Dust",
            "Test Amber Dust",
        ],
    );
    let swan = sc.card(B, Battlefield, "Test Amber Swan");
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Feast");
    let id = s.st.stack[0].id;
    s.cast("Test Amber Wall").target_object(id).pass_all();
    assert!(s.find(A, Graveyard, "Test Amber Feast").is_some());
    assert!(s.st.zones.exile.is_empty());
    s.cast("Test Amber Dust")
        .target_object(swan)
        .cast("Test Amber Dust")
        .target_object(swan)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    check(&s, "Test Amber Dust", 2);
    assert!(s.find(A, Graveyard, "Test Amber Dust").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn the_spell_uses_the_updated_hand_and_retains_only_its_own_units_until_cleanup() {
    let mut sc = setup();
    sc.card(A, Battlefield, "Mountain");
    sc.card(A, Hand, "Test Amber Glow");
    sc.cards(B, Hand, &["Forest", "Test Amber Gift"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Amber Glow")
        .target_player(B)
        .pass()
        .cast("Test Amber Gift")
        .pass_all()
        .pass_all();
    check(&s, "Test Amber Glow", 2);
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    s.tap("Mountain", Red);
    assert_eq!(s.st.player(A).mana_pool.total(), 4);
    go(&mut s, A, Step::End);
    assert_eq!(s.st.player(A).mana_pool.total(), 3);
    assert!(player_view(&s.st, B).players[0].carried_mana[0].persistent);
    go(&mut s, B, Step::Upkeep);
    assert_eq!(s.st.player(A).mana_pool.total(), 0);
}
#[test]
fn other_counters_and_unbound_quantities_stay_blocked() {
    for bad in [
        FEAST.replace("TIME", "P1P1"),
        FEAST.replace("Amount$ 1", "Amount$ X"),
        FEAST.replace("Amount$ 1", "Amount$ 0"),
        FEAST.replace("Destination$ Exile", "Destination$ Hand"),
        FIRE.replace("Defined$ You", "Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
