//! D-784. Prohibitions must consider announced X and the actual blocker.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    layers::chars,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LAW: &str = "Name:Test Odd Edict\nManaCost:3\nTypes:Enchantment\n\
S:Mode$ CantBeCast | ValidCard$ Card.cmcEven | Caster$ Opponent | Description$ Text.\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature | ValidBlocker$ Creature.OppCtrl+cmcEven | Description$ Text.\nOracle:Text.";
const ZERO: &str = "Name:Test Painted Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nOracle:";
const ODD: &str = "Name:Test River Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const EVEN: &str = "Name:Test Cedar Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/2\nOracle:";
const LIFE: &str = "Name:Test Odd Growth\nManaCost:X\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FREE: &str = "Name:Test Garden Gate\nManaCost:1\nTypes:Instant\n\
A:SP$ Draw | NumCards$ 1 | SubAbility$ Use | SpellDescription$ Text.\n\
SVar:Use:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
const TAP: &str = "Name:Test Odd Fog\nManaCost:X\nTypes:Instant\nA:SP$ Tap | ValidTgts$ Creature | TargetMin$ X | TargetMax$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
fn setup(law: PlayerId, life: &str, n: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LAW, ZERO, ODD, EVEN, life, FREE, TAP], &[]),
        784,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(law, Battlefield, "Test Odd Edict");
    for _ in 0..n {
        sc.card(A, Battlefield, "Forest");
    }
    sc
}
#[test]
fn fixed_costs_zero_and_opponents_only() {
    for p in [A, B] {
        let mut sc = setup(p, LIFE, 3);
        sc.cards(
            A,
            Hand,
            &["Test Painted Fox", "Test River Fox", "Test Cedar Fox"],
        );
        let s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Painted Fox"), p == A);
        assert!(s.can_cast("Test River Fox"));
        assert_eq!(s.can_cast("Test Cedar Fox"), p == A);
        let text =
            rules_text(s.st.card_def(s.find(p, Battlefield, "Test Odd Edict").unwrap())).join(" ");
        assert!(
            text.contains("spells with even mana values") && text.contains("can't block"),
            "{text}"
        );
    }
}
#[test]
fn only_payable_values_giving_odd_mana_value_are_offered() {
    for (cost, legal) in [("X", [1, 3]), ("X G", [0, 2])] {
        let mut sc = setup(
            B,
            &LIFE.replace("ManaCost:X", &format!("ManaCost:{cost}")),
            4,
        );
        sc.card(A, Hand, "Test Odd Growth");
        let mut s = Script::new(sc.build());
        s.cast("Test Odd Growth");
        assert_eq!(s.kind(), ChoiceKind::ChooseX);
        assert_eq!(
            s.options(),
            legal
                .iter()
                .map(|&value| OptionDesc::AnnounceX { value })
                .collect::<Vec<_>>()
        );
        s.st = harness::load_json(&harness::save_json(&s.st)).unwrap();
        s.respond(Response::Pick(vec![1])).pay();
        assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 3);
        s.pass_all();
        assert_eq!(s.st.player(A).life, 40 + legal[1] as i32);
    }
}
#[test]
fn no_legal_x_when_unpayable_when_fixed_or_with_insufficient_targets() {
    for (cost, n, expected) in [("X", 0, false), ("X X", 4, false), ("X X G", 4, true)] {
        let mut sc = setup(
            B,
            &LIFE.replace("ManaCost:X", &format!("ManaCost:{cost}")),
            n,
        );
        sc.card(A, Hand, "Test Odd Growth");
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Odd Growth"), expected);
        if expected {
            s.cast("Test Odd Growth");
            assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
        }
    }
    for present in [false, true] {
        let mut sc = setup(B, LIFE, 4);
        sc.card(A, Hand, "Test Odd Fog");
        if present {
            sc.card(A, Battlefield, "Test Cedar Fox");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(s.can_cast("Test Odd Fog"), present);
        if present {
            s.cast("Test Odd Fog");
            assert_eq!(s.options(), [OptionDesc::AnnounceX { value: 1 }]);
        }
    }
}
#[test]
fn casting_for_free_locks_the_printed_x_at_zero() {
    let mut sc = setup(B, LIFE, 4);
    sc.cards(
        A,
        Hand,
        &["Test Garden Gate", "Test Odd Growth", "Test River Fox"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Garden Gate").pay().pass_all();
    let cards: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(s.name(*card)),
            _ => None,
        })
        .collect();
    assert_eq!(cards, ["Test River Fox"]);
}
#[test]
fn restriction_also_applies_to_opponents_blocking_each_other() {
    for p in [B, C] {
        let mut sc = setup(p, LIFE, 0);
        sc.turn(A, Step::BeginningOfCombat);
        let attacker = sc.card(A, Battlefield, "Test Cedar Fox");
        let blockers = sc.cards(
            B,
            Battlefield,
            &["Test Painted Fox", "Test River Fox", "Test Cedar Fox"],
        );
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack B", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            })
            .pass_all();
        // Blockers are declared one by one. Skip each offered
        // creature, so the next eligible creature can be checked.
        let mut offered = Vec::new();
        while s.kind() == ChoiceKind::DeclareBlockers {
            let [OptionDesc::Block { blocker, .. }] = s.options() else {
                panic!("one attacking creature")
            };
            offered.push(*blocker);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(offered, if p == B { blockers } else { vec![blockers[1]] });
    }
}
#[test]
fn unknown_parities_and_qualified_prohibitions_stay_blocked() {
    assert!(forge_test_blockers(LAW).is_empty());
    for bad in [
        LAW.replace("cmcEven", "cmcUnknown"),
        LAW.replace("Card.cmcEven", "Card.cmcEven | Origin$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
