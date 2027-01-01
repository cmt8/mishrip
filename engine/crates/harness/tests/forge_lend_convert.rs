//! D-1388. See docs/rules-notes/d1388-lend-convert.md.
use card_model::{CardType, CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FRONT: &str = "Test Flint Runner";
const BACK: &str = "Test Flint Cart";
const LEND: &str = "Name:Test Flint Runner\nManaCost:2\nTypes:Creature Scout\nPT:1/4\nK:Haste\nK:More Than Meets the Eye:1\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Opponent | Execute$ Pass | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Pass:DB$ GainControl | Optional$ True | NewController$ TriggeredPlayer | LoseControl$ EOT | Untap$ True | RememberControlled$ True | SubAbility$ Urge\n\
SVar:Urge:DB$ Goad | Defined$ Remembered | SubAbility$ Ban\n\
SVar:Ban:DB$ Effect | RememberObjects$ Remembered | ForgetOnMoved$ Battlefield | EffectOwner$ TriggeredPlayer | StaticAbilities$ Safe | SubAbility$ Flip\n\
SVar:Safe:Mode$ CantSacrifice | ValidCard$ Card.IsRemembered | Description$ Text.\n\
SVar:Flip:DB$ SetState | ConditionDefined$ Remembered | ConditionPresent$ Card | ConditionCompare$ EQ0 | Mode$ Transform | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
AlternateMode:DoubleFaced\nOracle:More Than Meets the Eye {1}\\nHaste\\nAt the beginning of an opponent's upkeep, you may lend this permanent to them until end of turn. If you do, untap and goad it. It can't be sacrificed this turn. Otherwise convert it.\n\n\
ALTERNATE\n\nName:Test Flint Cart\nManaCost:no cost\nTypes:Artifact Vehicle\nPT:2/1\nK:Living metal\nK:Double Strike\nK:Haste\n\
T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | TriggerZones$ Battlefield | CombatDamage$ True | Execute$ Prepare | TriggerDescription$ Text.\n\
SVar:Prepare:DB$ DelayedTrigger | Mode$ Phase | Phase$ EndCombat | ValidPlayer$ Player | Execute$ Switch | TriggerDescription$ Text.\n\
SVar:Switch:DB$ SetState | Mode$ Transform\n\
A:AB$ SetState | Cost$ 0 | Defined$ Self | Mode$ Transform | SpellDescription$ Text.\nOracle:Living metal\\nDouble strike, haste\\nWhenever this permanent deals combat damage to a player, convert it at end of combat.";
const ALTAR: &str = "Name:Test Flint Mill\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SAC: &str = "Name:Test Last Wind\nManaCost:0\nTypes:Instant\nA:SP$ SacrificeAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Last Night\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LEND, ALTAR, SAC, KILL], &[]),
        1388,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::End);
    sc
}
fn setup() -> (Script, ObjectId) {
    let mut sc = scene();
    let id = sc.card(A, Battlefield, FRONT);
    sc.counters(id, CounterKind::PlusOne, 1);
    sc.tapped(id);
    sc.card(A, Battlefield, "Test Flint Mill");
    sc.card(B, Battlefield, "Test Flint Mill");
    sc.cards(B, Hand, &["Test Last Wind", "Test Last Night"]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.active, B);
    assert_eq!(s.st.stack.len(), 1);
    (s, id)
}
fn altar(s: &Script) -> bool {
    s.has(|s,o|matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)=="Test Flint Mill"))
}
#[test]
fn the_trigger_controller_lends_the_permanent_and_sacrifice_stays_illegal() {
    let (mut s, id) = setup();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("goad")
            && text.contains("can't be sacrificed")
            && text.contains("until end of turn"),
        "{text}"
    );
    s.pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, A));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("lend", |_, o| *o == OptionDesc::Accept);
        assert_eq!(chars(&g.st, id).controller, B);
        assert_eq!(g.st.object(id).face, 0);
        assert!(!g.st.object(id).tapped);
        assert_eq!(g.st.object(id).goaded, [A]);
        assert!(!altar(g));
        g.cast("Test Last Wind").pay().pass_all();
        assert!(g.st.objects.contains_key(&id));
        g.pass_all().pass_all().pass_all().pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        assert!(!g.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
        g.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: C,
            }
        });
        for _ in 0..18 {
            if g.st.turn.active == C {
                break;
            }
            match g.kind() {
                ChoiceKind::Priority => g.pass_all(),
                ChoiceKind::DeclareBlockers => g.respond(Response::Pick(vec![])),
                k => panic!("{k:?}"),
            };
        }
        assert_eq!(g.st.turn.active, C);
        assert_eq!(chars(&g.st, id).controller, A);
        assert_eq!(g.st.player(C).life, 38);
        assert_eq!(g.st.object(id).goaded, [A]);
        g.pass();
        assert_eq!(g.who(), A);
        assert!(altar(g));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn decline_converts_only_the_same_permanent() {
    let (mut s, id) = setup();
    s.pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(chars(&s.st, id).controller, A);
    assert!(!chars(&s.st, id).is(CardType::Creature));
    assert_eq!(s.st.object(id).face, 1);
    assert!(s.st.object(id).tapped && s.st.object(id).goaded.is_empty());
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
    let (mut s, id) = setup();
    s.cast("Test Last Night")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, FRONT).is_some());
}
#[test]
fn delayed_conversion_checks_from_creation_even_before_it_triggers() {
    for early in [false, true] {
        let mut sc = scene();
        sc.turn(A, Step::PrecombatMain);
        sc.card(A, Battlefield, "Island");
        sc.card(A, Hand, FRONT);
        let mut s = Script::new(sc.build());
        s.cast_with(BACK).pay().pass_all();
        let id = s.find(A, Battlefield, BACK).unwrap();
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: id,
                defender: B,
            }
        });
        for want in [1, 2] {
            for _ in 0..8 {
                if s.st.delayed.len() == want {
                    break;
                }
                s.pass_all();
            }
            assert_eq!(s.st.delayed.len(), want);
        }
        assert_eq!(s.st.player(B).life, 36);
        if early {
            s.activate(BACK).pay().pass_all();
            assert_eq!(s.st.object(id).transforms, 1);
        }
        let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::EndOfCombat);
        if s.kind() == ChoiceKind::OrderTriggers {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.object(id).transforms, 1);
        assert_eq!(s.st.object(id).face, 0);
    }
}
#[test]
fn refuse_an_unsupported_duration_or_transfer_condition() {
    for bad in [
        LEND.replace("LoseControl$ EOT", "LoseControl$ EndCombat"),
        LEND.replace("ValidCard$ Card.IsRemembered", "ValidCard$ Creature"),
        LEND.replace("ConditionCompare$ EQ0", "ConditionCompare$ GT0"),
        LEND.replace("RememberControlled$ True", "RememberControlled$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
