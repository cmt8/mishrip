//! D-771. See docs/rules-notes/d771-damage-players.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const HAWK: &str = "Name:Test White Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/4\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player.withMoreLandsThanYou | Execute$ Return | CombatDamage$ True | TriggerDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ Self | Origin$ Battlefield | Destination$ Hand | RememberChanged$ True | SubAbility$ Search\n\
SVar:Search:DB$ ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Card.Plains | Tapped$ True | ChangeNum$ 1 | ConditionCheckSVar$ X | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Remembered$Amount\n\
Oracle:When Test White Hawk deals combat damage to a player who controls more lands than you, return it to its owner's hand. If you do, you may search your library for a Plains card, put it onto the battlefield tapped, then shuffle.";
const ROD: &str = "Name:Test White Rod\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:2\n\
T:Mode$ DamageDone | ValidSource$ Creature.EquippedBy | ValidTarget$ Player,Battle | CombatDamage$ True | Execute$ Heal | TriggerDescription$ Text.\n\
SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const FROG: &str = "Name:Test White Frog\nManaCost:1\nTypes:Creature Frog\nPT:1/5\nOracle:";
const SAGE: &str = "Name:Test White Sage\nManaCost:1 W W\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test White Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                HAWK,
                ROD,
                FROG,
                SAGE,
                BREAK,
                "Name:Test White Plain\nManaCost:no cost\nTypes:Land Plains\nOracle:",
            ],
            &[],
        ),
        771,
    );
    for p in [A, B, C] {
        sc.library(p, "Plains", 7);
    }
    sc.turn(A, Step::BeginningOfCombat);
    sc.card(A, Battlefield, "Forest");
    sc.cards(C, Battlefield, &["Forest"; 4]);
    sc
}
fn hit(s: &mut Script, walker: bool, block: bool) {
    for _ in 0..90 {
        if s.st.turn.step == Step::EndOfCombat || !s.st.stack.is_empty() {
            return;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers if walker => s.pick("walker", |_, o| {
                matches!(o, OptionDesc::AttackPlaneswalker { .. })
            }),
            ChoiceKind::DeclareAttackers => s.pick("player", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            }),
            ChoiceKind::DeclareBlockers if block => {
                s.pick("block", |_, o| matches!(o, OptionDesc::Block { .. }))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            ChoiceKind::Priority => s.pass(),
            k => panic!("{k:?}"),
        };
    }
    panic!("unreached combat damage");
}
#[test]
fn the_actual_recipient_needs_more_lands_at_the_event() {
    for (lands, kill) in [(1, false), (2, true), (2, false)] {
        let mut sc = scene();
        let hawk = sc.card(A, Battlefield, "Test White Hawk");
        sc.card(A, Hand, "Test White Dust");
        let forest = sc.cards(B, Battlefield, &vec!["Forest"; lands])[0];
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(hawk)).join(" ");
        assert!(
            text.contains("a player who controls more lands than you"),
            "{text}"
        );
        hit(&mut s, false, false);
        if lands == 1 {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test White Dust")
            .target_object(if kill { hawk } else { forest })
            .pass_all()
            .pass_all();
        if kill {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            continue;
        }
        assert!(s.find(A, Hand, "Test White Hawk").is_some());
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("search", |_, o| *o == OptionDesc::Accept);
            assert!(player_view(&g.st, B).decision.is_none());
            g.pick("plains", |_, _| true);
            let id = g.find(A, Battlefield, "Plains").unwrap();
            assert!(g.st.object(id).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn player_or_battle_skips_creatures_and_planeswalkers() {
    for (walker, block, expected) in [(false, false, 41), (true, false, 40), (false, true, 40)] {
        let mut sc = scene();
        let frog = sc.card(A, Battlefield, "Test White Frog");
        let rod = sc.card(A, Battlefield, "Test White Rod");
        sc.attach(rod, frog);
        let sage = sc.card(B, Battlefield, "Test White Sage");
        sc.counters(sage, CounterKind::LOYALTY, 5);
        sc.card(B, Battlefield, "Test White Frog");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(rod)).join(" ");
        assert!(text.contains("a player or a battle"), "{text}");
        hit(&mut s, walker, block);
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, expected);
    }
}
#[test]
fn reject_mixed_recipient_as_player_and_unknown_comparisons() {
    for t in [
        ROD.replace("LifeAmount$ 1", "Defined$ TriggeredTarget | LifeAmount$ 1"),
        HAWK.replace("withMoreLandsThanYou", "withMoreCardsThanYou"),
        HAWK.replace("CombatDamage$ True", "CombatDamage$ False"),
    ] {
        assert!(!forge_test_blockers(&t).is_empty(), "{t}");
    }
}
