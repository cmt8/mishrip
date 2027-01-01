//! D-594. See docs/rules-notes/d594-remembered-dealer.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sprout Lens";
const LENS: &str = "Name:Test Sprout Lens\nManaCost:0\nTypes:Instant\n\
 A:SP$ Effect | ValidTgts$ Creature.YouCtrl | Triggers$ Reward | RememberObjects$ Targeted | SpellDescription$ Text.\n\
 SVar:Reward:Mode$ DamageDone | ValidSource$ Creature.IsRemembered | ValidTarget$ Player,Planeswalker | Execute$ Draw | CombatDamage$ True | TriggerDescription$ Text.\n\
 SVar:Draw:DB$ Draw | Defined$ You | NumCards$ N\nSVar:N:TriggerCount$DamageAmount\n\
 Oracle:Choose target creature you control. Whenever that creature deals combat damage to a player or planeswalker this turn, draw that many cards.";
const KNIGHT: &str = "Name:Test Sprout Knight\nManaCost:1\nTypes:Creature Knight\nPT:2/7\nK:Double Strike\n\
 A:AB$ DealDamage | Cost$ 0 | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SAGE: &str = "Name:Test Sprout Sage\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\n\
 A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Test Sprout Knight";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, KNIGHT, SAGE], &[]),
        594,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 13);
    }
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn each_damage_step_to_a_player_or_planeswalker_counts_only_the_chosen_creature() {
    for (walker, block, other, draw) in [
        (false, false, false, 4),
        (true, false, false, 4),
        (false, true, false, 0),
        (false, false, true, 0),
    ] {
        let mut sc = scene();
        let watched = sc.card(A, Battlefield, BODY);
        let attacker = if other {
            sc.tapped(watched);
            sc.card(A, Battlefield, BODY)
        } else {
            watched
        };
        let sage = sc.card(B, Battlefield, "Test Sprout Sage");
        sc.counters(sage, CounterKind::LOYALTY, 5);
        sc.card(B, Battlefield, BODY);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("that permanent deals combat damage")
                && text.contains("this turn, draw that many cards"),
            "{text}"
        );
        s.cast(NAME).target_object(watched).pay().pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        let n = s.events.len();
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            for _ in 0..80 {
                if g.st.turn.step == Step::EndOfCombat {
                    break;
                }
                match g.kind() {
                    ChoiceKind::DeclareAttackers if walker => g.pick("walker", |_, o| {
                        *o == OptionDesc::AttackPlaneswalker {
                            attacker,
                            planeswalker: sage,
                        }
                    }),
                    ChoiceKind::DeclareAttackers => g.pick("player", |_, o| {
                        *o == OptionDesc::Attack {
                            attacker,
                            defender: B,
                        }
                    }),
                    ChoiceKind::DeclareBlockers if block => g.pick(
                        "block",
                        |_, o| matches!(o,OptionDesc::Block{attacker:a,..} if *a==attacker),
                    ),
                    ChoiceKind::DeclareBlockers => g.respond(Response::Pick(Vec::new())),
                    ChoiceKind::Priority => g.pass(),
                    k => panic!("{k:?}"),
                };
            }
            assert_eq!(g.st.turn.step, Step::EndOfCombat);
            assert_eq!(g.st.player(A).drawn_this_turn, draw);
            for _ in 0..50 {
                if g.st.turn.active == B {
                    break;
                }
                g.pass();
            }
            assert!(g.st.delayed.is_empty());
        }
        assert_eq!(&s.events[n..], loaded.events);
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn its_noncombat_damage_does_not_trigger() {
    let mut sc = scene();
    let watched = sc.card(A, Battlefield, BODY);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_object(watched).pay().pass_all();
    s.activate(BODY).target_player(B).pay().pass_all();
    assert_eq!(s.st.player(B).life, 39);
    assert!(s.st.stack.is_empty());
}
#[test]
fn wrong_source_duration_and_additional_dealer_stay_blocked() {
    for bad in [
        LENS.replace("Creature.IsRemembered", "Creature.YouCtrl"),
        LENS.replace("Player,Planeswalker", "Player"),
        LENS.replace("CombatDamage$ True", "CombatDamage$ False"),
        LENS.replace(
            "RememberObjects$ Targeted",
            "RememberObjects$ Targeted | Duration$ Permanent",
        ),
        format!("{LENS} Then that creature deals damage to you equal to its power."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
