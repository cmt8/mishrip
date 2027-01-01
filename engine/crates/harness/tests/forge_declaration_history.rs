//! D-260. Invented scripts. See docs/rules-notes/d260-declarations.md.

use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    stack::Target, testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD: &str = "Name:Test Hill Patrol\nManaCost:0\nTypes:Creature Scout\nPT:1/5\n\
    S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Card.attackedThisTurn | AddKeyword$ Indestructible | Description$ Text.\nOracle:Text.";
const MARK: &str = "Name:Test Frontier Mark\nManaCost:0\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Creature.blockedThisTurn | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Change Sides\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SEND: &str = "Name:Test Hill Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup(extra: &[&str]) -> Scenario {
    let mut cards = vec![GUARD, MARK, TAKE, SEND];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&cards, &[]),
        260,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc
}

fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..70 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        s.pass();
    }
    panic!("didn't reach {step:?}");
}

fn attack(s: &mut Script) {
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { defender: B, .. })
    });
}

fn block(s: &mut Script, id: ObjectId) {
    s.pick(
        "block",
        |_, o| matches!(o, OptionDesc::Block { attacker,.. } if *attacker == id),
    );
}

#[test]
fn after_combat_and_a_change_of_control_the_blocker_is_the_only_legal_target() {
    let mut sc = setup(&[]);
    let id = sc.card(A, Zone::Battlefield, "Test Hill Patrol");
    let other = sc.card(B, Zone::Battlefield, "Test Hill Patrol");
    sc.cards(A, Zone::Hand, &["Test Change Sides", "Test Frontier Mark"]);
    let mut s = Script::new(sc.build());
    assert!(!chars(&s.st, id).has(Keyword::Indestructible));
    assert!(!s.can_cast("Test Frontier Mark"));
    s.pass_all();
    attack(&mut s);
    assert!(chars(&s.st, id).has(Keyword::Indestructible));
    s.pass_all();
    block(&mut s, id);
    advance(&mut s, A, Step::PostcombatMain);
    s.cast("Test Change Sides").target_object(other).pass_all();
    assert_eq!(chars(&s.st, other).controller, A);
    s.st = load_json(&save_json(&s.st)).unwrap();
    let view = player_view(&s.st, B);
    let past = |id| {
        view.battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .declarations
    };
    assert!(past(id).attacked && !past(id).blocked);
    assert!(past(other).blocked && !past(other).attacked);
    assert!(!chars(&s.st, other).has(Keyword::Indestructible));
    let card = s.find(A, Zone::Hand, "Test Frontier Mark").unwrap();
    assert!(rules_text(s.st.card_def(card))[0].contains("that blocked this turn"));
    s.cast("Test Frontier Mark");
    assert!(matches!(s.options(),[OptionDesc::Target{target:Target::Object(x)}] if *x==other));
    s.target_object(other).pass_all();
    advance(&mut s, B, Step::Upkeep);
    assert!(!chars(&s.st, id).has(Keyword::Indestructible));
    assert_eq!(chars(&s.st, other).declarations, Default::default());
}

#[test]
fn returning_to_the_battlefield_does_not_carry_over_an_attack() {
    let mut sc = setup(&[]);
    let id = sc.card(A, Zone::Battlefield, "Test Hill Patrol");
    sc.card(A, Zone::Hand, "Test Hill Recall");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s);
    s.cast("Test Hill Recall").target_object(id).pass_all();
    advance(&mut s, A, Step::PostcombatMain);
    s.cast("Test Hill Patrol").pass_all();
    let now = s.find(A, Zone::Battlefield, "Test Hill Patrol").unwrap();
    assert_ne!(id, now);
    assert!(!chars(&s.st, now).has(Keyword::Indestructible));
    assert!(s.st.player(A).attackers_declared_this_turn.contains(&id));
}

#[test]
fn intervening_if_checks_this_permanent_even_with_a_second_copy_in_play() {
    for (filter, hits) in [
        ("Card.Self+attackedThisTurn", true),
        ("Card.Self+!attackedThisTurn", false),
        ("Card.!attackedThisTurn+Self", false),
    ] {
        let test = format!(
            "Name:Test Dusk Muster\nManaCost:0\nTypes:Creature Scout\nPT:2/5\n\
            T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | IsPresent$ {filter} | TriggerZones$ Battlefield | Execute$ Reward | TriggerDescription$ Text.\n\
            SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text."
        );
        let mut sc = setup(&[&test]);
        let first = sc.card(A, Zone::Battlefield, "Test Dusk Muster");
        let last = sc.card(A, Zone::Battlefield, "Test Dusk Muster");
        let mut s = Script::new(sc.build());
        s.pass_all();
        attack(&mut s);
        s.respond(Response::Pick(vec![]));
        advance(&mut s, A, Step::End);
        assert_eq!(s.st.stack.len(), 1);
        assert!(
            matches!(s.st.stack[0].kind, engine_core::stack::StackKind::Ability {source,..} if source==if hits {first} else {last})
        );
        s.pass_all();
        assert_eq!(s.st.player(A).life, 23);
    }
}

#[test]
fn alternatives_match_each_permanent_and_conflicting_tests_stay_blocked() {
    let both = MARK
        .replace(
            "Creature.blockedThisTurn",
            "Creature.attackedThisTurn,Creature.blockedThisTurn",
        )
        .replace("DealDamage", "Tap")
        .replace("NumDmg$ 1 | ", "");
    let mut sc = setup(&[&both.replace("Test Frontier Mark", "Test Hillside Tap")]);
    let a = sc.card(A, Zone::Battlefield, "Test Hill Patrol");
    let b = sc.card(B, Zone::Battlefield, "Test Hill Patrol");
    sc.card(B, Zone::Battlefield, "Test Hill Patrol");
    sc.card(A, Zone::Hand, "Test Hillside Tap");
    let mut s = Script::new(sc.build());
    s.pass_all();
    attack(&mut s);
    s.pass_all();
    block(&mut s, a);
    s.respond(Response::Pick(vec![]));
    advance(&mut s, A, Step::PostcombatMain);
    s.cast("Test Hillside Tap");
    let ids: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(ids, vec![a, b]);
    let conflict = MARK.replace(".blockedThisTurn", ".blockedThisTurn+!blockedThisTurn");
    assert!(!forge_test_blockers(&conflict).is_empty());
}
