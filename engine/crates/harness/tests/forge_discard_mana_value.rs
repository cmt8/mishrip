//! D-806. CR 202.3e, 601.2b–h, 602.2b, 707.10 (2026-11-06).
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mirror Owl";
const OWL: &str = "Name:Test Mirror Owl\nManaCost:3\nTypes:Creature Bird\nPT:2/3\n\
 A:AB$ Counter | Cost$ Discard<1/Card.cmcEQX/payment> | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\n\
 SVar:X:Targeted$CardManaCost\nOracle:Text.";
const FIRE: &str = "Name:Test Mirror Flame\nManaCost:1\nTypes:Enchantment\n\
 A:AB$ DealDamage | Cost$ X Discard<1/Card.cmcEQX/payment> | ValidTgts$ Any | NumDmg$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const WAVE: &str = "Name:Test Mirror Wave\nManaCost:X\nTypes:Instant\nA:SP$ Draw | NumCards$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const TWO: &str = "Name:Test Mirror Torch\nManaCost:2\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const ZERO: &str = "Name:Test Mirror Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const MANA: &str = "Name:Test Mirror Spark\nManaCost:R\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ R | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test Mirror Turn\nManaCost:0\nTypes:Instant\nA:SP$ ChangeTargets | TargetType$ Spell,Activated,Triggered | Optional$ True | ValidTgts$ Card,Emblem | SpellDescription$ Text.\nOracle:Text.";

fn setup(source: &str, mana: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[OWL, FIRE, WAVE, TWO, ZERO, CHANGE, MANA], &[]),
        806,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Battlefield, &vec!["Forest"; mana]);
    sc.card(A, Battlefield, source);
    sc
}
#[test]
fn cr_202_3e_discrete_payable_values_then_one_matching_target_and_one_matching_discard() {
    let mut sc = setup(NAME, 2);
    let hand = sc.cards(
        A,
        Hand,
        &[
            "Test Mirror Wave",
            "Test Mirror Rain",
            "Test Mirror Torch",
            "Test Mirror Wave",
            NAME,
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(hand[4])).join(" ");
    assert!(
        text.contains("Discard a card with mana value X")
            && text.contains("target spell with mana value X"),
        "{text}"
    );
    s.cast("Test Mirror Wave")
        .x(2)
        .pay()
        .cast("Test Mirror Rain");
    let targets = [s.st.stack[1].id, s.st.stack[0].id];
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(
        s.options(),
        [
            OptionDesc::AnnounceX { value: 0 },
            OptionDesc::AnnounceX { value: 2 }
        ]
    );
    assert!(player_view(&s.st, B).decision.is_none());
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(1)).is_err());
    assert_eq!(hash, s.st.state_hash());
    let saved = save_json(&s.st);
    for (x, target, discard) in [(0, targets[0], hand[3]), (2, targets[1], hand[2])] {
        let mut game = Script::new(load_json(&saved).unwrap());
        game.x(x);
        assert_eq!(
            game.options(),
            [OptionDesc::Target {
                target: Target::Object(target)
            }]
        );
        game.target_object(target);
        assert_eq!(game.kind(), ChoiceKind::Discard);
        assert_eq!(game.options(), [OptionDesc::Card { card: discard }]);
        assert_eq!(game.st.stack.last().unwrap().x, x);
        assert!(player_view(&game.st, B).decision.is_none());
        game.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(game.st.stack.len(), 1);
        assert_ne!(game.st.stack[0].id, target);
        assert_eq!(game.count(|e| matches!(e, Event::Discarded { .. })), 1);
        assert_eq!(game.st.zones.list(Graveyard, A).len(), 2);
    }
}
#[test]
fn no_activation_without_a_complete_payment_and_target() {
    for has_matching_card in [false, true] {
        let mut sc = setup(NAME, 2);
        sc.card(A, Hand, "Test Mirror Torch");
        sc.card(
            A,
            Hand,
            if has_matching_card {
                "Test Mirror Torch"
            } else {
                "Forest"
            },
        );
        let mut s = Script::new(sc.build());
        let active = |s: &Script| {
            s.has(
                |g, o| matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)==NAME),
            )
        };
        assert!(!active(&s));
        s.cast("Test Mirror Torch").pay();
        assert_eq!(active(&s), has_matching_card);
    }
}
#[test]
fn a_redirect_keeps_the_announced_value_without_discarding_again() {
    let mut sc = setup(NAME, 4);
    sc.cards(
        A,
        Hand,
        &[
            "Test Mirror Wave",
            "Test Mirror Rain",
            "Test Mirror Torch",
            "Test Mirror Torch",
            "Test Mirror Turn",
        ],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mirror Wave")
        .x(2)
        .pay()
        .cast("Test Mirror Rain")
        .cast("Test Mirror Torch")
        .pay();
    let first = s.st.stack[0].id;
    let other = s.st.stack[2].id;
    s.activate(NAME)
        .x(2)
        .target_object(first)
        .respond(Response::Pick(vec![0]));
    let ability = s.st.stack.last().unwrap().id;
    s.cast("Test Mirror Turn").target_object(ability).pass_all();
    for o in s.options() {
        if let OptionDesc::Target {
            target: Target::Object(t),
        } = o
        {
            assert!([first, other].contains(t));
        }
    }
    s.target_object(other).pass_all();
    assert!(s.st.stack_object(first).is_some());
    assert!(s.st.stack_object(other).is_none());
    assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
}
#[test]
fn cr_601_2h_mana_and_discard_are_both_required_including_one_card_at_zero() {
    for x in [0, 2] {
        let mut sc = setup("Test Mirror Flame", 2);
        let hand = sc.cards(A, Hand, &["Forest", "Test Mirror Torch", NAME]);
        let mut s = Script::new(sc.build());
        s.activate("Test Mirror Flame");
        assert_eq!(
            s.options(),
            [
                OptionDesc::AnnounceX { value: 0 },
                OptionDesc::AnnounceX { value: 2 }
            ]
        );
        s.x(x).target_player(B).pay();
        assert_eq!(
            s.options(),
            [OptionDesc::Card {
                card: hand[usize::from(x == 2)]
            }]
        );
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.st.player(B).life, 20 - x as i32);
        assert_eq!(s.st.zones.list(Graveyard, A).len(), 1);
    }
}
#[test]
fn the_only_matching_card_cannot_also_pay_the_mana_cost() {
    for n in [1, 2] {
        let mut sc = setup("Test Mirror Flame", 0);
        sc.cards(A, Hand, &vec!["Test Mirror Spark"; n]);
        let mut s = Script::new(sc.build());
        assert_eq!(s.has(|g,o|matches!(o,OptionDesc::ActivateAbility{source,..} if g.name(*source)=="Test Mirror Flame")), n==2);
        if n == 2 {
            s.activate("Test Mirror Flame").x(1).target_player(B).pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            assert_eq!(s.options().len(), 1);
            s.respond(Response::Pick(vec![0])).pass_all();
            assert_eq!(s.st.player(B).life, 19);
            assert_eq!(s.st.zones.list(Exile, A).len(), 1);
            assert_eq!(s.st.zones.list(Graveyard, A).len(), 1);
        }
    }
}
#[test]
fn unbound_or_mismatched_costs_stay_blocked() {
    for bad in [
        OWL.replace("Targeted$CardManaCost", "Count$xPaid"),
        OWL.replace("TargetType$ Spell", "TargetType$ Activated"),
        OWL.replace("1/Card.cmcEQX", "2/Card.cmcEQX"),
        FIRE.replace("X Discard", "2 Discard"),
        FIRE.replace("NumDmg$ X", "NumDmg$ X | SubAbility$ Undefined"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
