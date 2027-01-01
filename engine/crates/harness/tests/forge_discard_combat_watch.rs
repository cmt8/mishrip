//! D-1347. A single discard group creates one temporary damage watch.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WATCH:&str="Name:Test Gale Rider
ManaCost:0
Types:Creature Human
PT:1/3
A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.
T:Mode$ DiscardedAll | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Boost | TriggerDescription$ Text.
SVar:Boost:DB$ Pump | ValidTgts$ Creature | NumAtt$ +N | SubAbility$ Watch
SVar:Watch:DB$ Effect | RememberObjects$ Targeted | Triggers$ Hit
SVar:Hit:Mode$ DamageDone | ValidSource$ Creature.IsRemembered | ValidTarget$ Player | Execute$ Gift | CombatDamage$ True | TriggerDescription$ Text.
SVar:Gift:DB$ Draw
SVar:N:TriggerCount$Amount/Twice
Oracle:Whenever you discard one or more cards, target creature gets +2/+0 until end of turn for each card discarded this way. Whenever that creature deals combat damage to a player this turn, you draw a card.";
const WIND: &str = "Name:Test Spare Leaves\nManaCost:0\nTypes:Instant\nA:SP$ Discard | Defined$ You | Mode$ Random | NumCards$ 2 | SpellDescription$ Text.\nOracle:Discard two cards at random.";
const KNIGHT: &str = "Name:Test Wind Knight\nManaCost:0\nTypes:Creature Knight\nPT:1/2\nK:Double Strike\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn setup(n: usize) -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, WIND, KNIGHT], &[]),
        1347,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Hand, "Test Spare Leaves");
    for _ in 0..n {
        sc.card(A, Hand, "Forest");
    }
    let source = sc.card(A, Battlefield, "Test Gale Rider");
    let id = sc.card(A, Battlefield, "Test Wind Knight");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("that permanent deals combat damage to a player this turn"),
        "{text}"
    );
    s.cast("Test Spare Leaves")
        .pay()
        .pass_all()
        .keep_graveyard_order()
        .target_object(id);
    assert_eq!(s.st.stack.len(), 1);
    (s, id, source)
}
#[test]
fn scale_the_modifier_but_draw_just_once_per_hit() {
    for (n, watched) in [(2, true), (1, true), (2, false)] {
        let (mut s, id, source) = setup(n);
        let attacker = if watched {
            s.activate("Test Gale Rider").pay().pass_all();
            assert!(!s.st.still_there(source));
            id
        } else {
            source
        };
        s.pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(chars(&s.st, id).power, Some(1 + 2 * n as i32));
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            for _ in 0..100 {
                if g.st.turn.step == Step::EndOfCombat {
                    break;
                }
                match g.kind() {
                    ChoiceKind::DeclareAttackers
                        if g.has(|_, o| {
                            *o == OptionDesc::Attack {
                                attacker,
                                defender: B,
                            }
                        }) =>
                    {
                        g.pick("attack", |_, o| {
                            *o == OptionDesc::Attack {
                                attacker,
                                defender: B,
                            }
                        })
                    }
                    ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                        g.respond(Response::Pick(vec![]))
                    }
                    ChoiceKind::Priority => g.pass(),
                    other => panic!("{other:?}"),
                };
            }
            assert_eq!(g.st.turn.step, Step::EndOfCombat);
            assert_eq!(g.st.player(A).drawn_this_turn, if watched { 2 } else { 0 });
            for _ in 0..50 {
                if g.st.turn.active == B {
                    break;
                }
                g.pass();
            }
            assert_eq!(g.st.turn.active, B);
            assert_eq!(
                g.st.player(B).life,
                if watched {
                    40 - 2 * (1 + 2 * n as i32)
                } else {
                    39
                }
            );
            assert!(g.st.delayed.is_empty());
            assert_eq!(chars(&g.st, id).power, Some(1));
        }
        assert_eq!(s.events[mark..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn a_departed_target_never_prepares_a_watch() {
    let (mut s, id, _) = setup(2);
    s.activate("Test Wind Knight").pay().pass_all().pass_all();
    assert!(!s.st.still_there(id));
    assert!(s.st.delayed.is_empty());
}
#[test]
fn each_delayed_clause_requires_its_own_compiled_dealer() {
    for bad in [
        WATCH.replace("CombatDamage$ True", "CombatDamage$ False"),
        WATCH.replace("a player this turn", "a planeswalker this turn"),
        format!(
            "{WATCH} Whenever that creature deals combat damage to a player this turn, draw a card."
        ),
        format!("{WATCH} That creature deals 1 damage to each opponent."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
