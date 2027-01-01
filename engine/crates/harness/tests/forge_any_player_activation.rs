//! D-1291. Activation permission is independent of the permanent's controller.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Errant Hawk";
const HAWK:&str="Name:Test Errant Hawk
ManaCost:0
Types:Creature Bird
PT:2/3
R:Event$ Moved | ValidCard$ Card.Self | Destination$ Battlefield | ReplaceWith$ Ask | Layer$ Control | Description$ Text.
SVar:Ask:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent | SubAbility$ Pass
SVar:Pass:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Battlefield | Defined$ ReplacedCard | GainControl$ ChosenPlayer
S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ Text.
S:Mode$ CantAttack | ValidCard$ Card.Self | Target$ Player.CardOwner,Planeswalker.ControlledBy Player.CardOwner | Description$ Text.
A:AB$ LoseLife | Cost$ 3 | LifeAmount$ 2 | Defined$ CardController | Activator$ Player | SubAbility$ Cards | SpellDescription$ Text.
SVar:Cards:DB$ Draw | NumCards$ 1 | Defined$ You
A:AB$ GainLife | Cost$ 1 | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Dispel\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Guide\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HAWK, TAKE, KILL, WALKER], &[]),
        1291,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.cards(p, Battlefield, &["Forest", "Forest", "Forest"]);
    }
    for p in [A, C] {
        let walker = sc.card(p, Battlefield, "Test Guide");
        sc.counters(walker, CounterKind::LOYALTY, 5);
    }
    sc.cards(A, Hand, &[NAME, "Test Borrow", "Test Dispel"]);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .pick("give to B", |_, o| *o == OptionDesc::Player { player: B });
    let hawk = s.find(A, Battlefield, NAME).unwrap();
    assert_eq!(chars(&s.st, hawk).controller, B);
    let text = rules_text(s.st.card_def(hawk)).join(" ");
    assert!(
        text.contains("Any player may activate")
            && text.contains("planeswalkers its owner controls")
            && text.contains("controller loses 2 life"),
        "{text}"
    );
    (s, hawk)
}
fn activations(s: &Script, hawk: ObjectId) -> usize {
    s.options()
        .iter()
        .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==hawk))
        .count()
}
#[test]
fn the_activator_pays_and_draws_without_gaining_the_controller_only_ability() {
    let (mut s, hawk) = scene();
    assert_eq!(activations(&s, hawk), 1);
    s.pass();
    assert_eq!(activations(&s, hawk), 2);
    s.pass();
    assert_eq!((s.who(), activations(&s, hawk)), (C, 1));
    s.activate(NAME).pay();
    assert_eq!(s.st.stack.last().unwrap().controller, C);
    assert_eq!(activations(&s, hawk), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let loss = g
            .events
            .iter()
            .position(|e| {
                matches!(
                    e,
                    Event::LifeChanged {
                        player: B,
                        delta: -2,
                        ..
                    }
                )
            })
            .unwrap();
        let draw = g
            .events
            .iter()
            .position(|e| matches!(e, Event::Drew { player: C, .. }))
            .unwrap();
        assert!(loss < draw);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn updated_or_last_controller_loses_life_even_if_the_source_has_left() {
    for (borrow, kill) in [(true, false), (true, true), (false, true)] {
        let (mut s, hawk) = scene();
        s.pass().pass().activate(NAME).pay().pass();
        assert_eq!(s.who(), A);
        if borrow {
            s.cast("Test Borrow").target_object(hawk).pass_all();
            assert_eq!(chars(&s.st, hawk).controller, A);
        }
        if kill {
            s.cast("Test Dispel").target_object(hawk).pass_all();
            assert!(s.find(A, Graveyard, NAME).is_some());
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        saved.pass_all();
        let loser = if borrow { A } else { B };
        assert_eq!(
            saved.count(|e| matches!(e,Event::LifeChanged{player,delta:-2,..}if *player==loser)),
            1
        );
        assert_eq!(
            saved.count(|e| matches!(e, Event::Drew { player: C, .. })),
            1
        );
    }
}
#[test]
fn must_attack_excludes_the_owner_and_their_planeswalkers() {
    let (mut s, hawk) = scene();
    for _ in 0..28 {
        if s.kind() == ChoiceKind::DeclareAttackers {
            break;
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
    }
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::DeclareAttackers));
    let a = s.find(A, Battlefield, "Test Guide").unwrap();
    let c = s.find(C, Battlefield, "Test Guide").unwrap();
    assert!(!s.has(|_, o| matches!(o, OptionDesc::Attack { defender: A, .. })));
    assert!(!s.has(
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==a)
    ));
    assert!(s.has(
        |_, o| matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker==c)
    ));
    assert!(
        s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,defender:C,..} if *attacker==hawk))
    );
    assert_eq!(
        player_view(&s.st, B)
            .declaration_rules
            .unwrap()
            .rules
            .best(&[]),
        Some(1)
    );
}
#[test]
fn a_paid_pump_is_applied_to_the_source_even_for_an_opponent() {
    let hawk = "Name:Test Small Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/1\nA:AB$ Pump | Cost$ 1 | Defined$ Self | NumAtt$ +1 | NumDef$ +1 | Activator$ Player | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[hawk], &[]),
        1291,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let id = sc.card(B, Battlefield, "Test Small Fox");
    sc.card(A, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.activate("Test Small Fox").pay().pass_all();
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert_eq!(chars(&s.st, id).controller, B);
}
#[test]
fn other_costs_player_references_and_restrictions_remain_blocked() {
    for bad in [
        HAWK.replace("Activator$ Player", "Activator$ Player.Opponent"),
        HAWK.replace("Cost$ 3", "Cost$ 3 T"),
        HAWK.replace("Cost$ 3", "Cost$ X"),
        HAWK.replace("Defined$ You", "Defined$ CardOwner"),
        HAWK.replace("CardController", "You"),
        HAWK.replace("Planeswalker.ControlledBy", "Battle.ControlledBy"),
        HAWK.replace(
            "Activator$ Player",
            "Activator$ Player | SorcerySpeed$ True",
        ),
        HAWK.replace("LifeAmount$ 2", "LifeAmount$ 2 | Optional$ True"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
