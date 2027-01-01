//! D-1836. Combat damage by name is game history, not an ability on the source.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::DamageTarget,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Reed, Voyager";
const REED:&str="Name:Test Reed, Voyager
ManaCost:0
Types:Creature Bird
PT:2/2
T:Mode$ DamageDone | CombatDamage$ True | ValidSource$ Card.namedTest Reed; Voyager | ValidTarget$ Player | Static$ True | Execute$ Record
SVar:Record:DB$ Effect | Name$ Damaged by Test Reed, Voyager | Duration$ Permanent | EffectOwner$ TriggeredTarget | Unique$ True
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | Execute$ Remember | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Remember:DB$ LoseLife | LifeAmount$ N | Defined$ Opponent.HasCardsInCommand_Effect.namedDamaged by Test Reed; Voyager_GE1
SVar:N:Count$LifeYouGainedThisTurn
Oracle:Text.";
const GAIN: &str = "Name:Test Ripples\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Mirror Lake\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MUTE: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const BOUNCE: &str = "Name:Test Recede\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const FOG: &str = "Name:Test Grey Mist\nManaCost:0\nTypes:Instant\nA:SP$ Fog | SpellDescription$ Text.\nOracle:Text.";
const HERON: &str = "Name:Test Heron\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:";
fn scene(p: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[REED, GAIN, COPY, MUTE, BOUNCE, FOG, HERON], &[]),
        1836,
    );
    sc.turn(p, Step::BeginningOfCombat);
    for seat in [A, B, C] {
        sc.library(seat, "Forest", 10);
    }
    sc.card(A, Hand, "Test Ripples");
    sc
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..180 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("{other:?}"),
        };
    }
    panic!("did not reach {p:?} {step:?}");
}
#[test]
fn a_later_copy_sees_an_earlier_turn_even_if_the_dealer_had_no_abilities() {
    let mut sc = scene(B);
    let bird = sc.card(B, Battlefield, NAME);
    sc.card(B, Hand, "Test Hush");
    sc.card(A, Hand, "Test Mirror Lake");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(
        text.contains("combat damage this game by a creature named Test Reed, Voyager")
            && text.contains("life you gained this turn"),
        "{text}"
    );
    assert!(player_view(&s.st, A).named_combat_damage.is_empty());
    s.cast("Test Hush")
        .target_object(bird)
        .pass_all()
        .pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: bird,
            defender: C,
        }
    });
    until(&mut s, B, Step::PostcombatMain);
    assert_eq!(s.st.player(C).life, 38);
    assert_eq!(
        player_view(&s.st, C).named_combat_damage,
        vec![(NAME.into(), C)]
    );
    until(&mut s, A, Step::PrecombatMain);
    s.cast("Test Mirror Lake").target_object(bird).pass_all();
    until(&mut s, A, Step::End);
    let mark = s.events.len();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.cast("Test Ripples").pass_all().pass_all();
        assert_eq!(g.st.player(A).life, 43);
        assert_eq!(g.st.player(C).life, 35);
        assert_eq!(g.st.player(B).life, 40);
    }
    assert_eq!(&s.events[mark..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn repeated_hits_count_once_and_a_changed_object_can_use_the_same_history() {
    let mut sc = scene(A);
    let bird = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Recede");
    let mut st = sc.build();
    for target in [A, B, B, C] {
        execute(
            &mut st,
            GameAction::Damage {
                source: bird,
                target: DamageTarget::Player(target),
                amount: 1,
                combat: true,
                deathtouch: false,
                infect: false,
                wither: false,
            },
        );
    }
    let mut s = Script::new(st);
    s.cast("Test Recede").target_object(bird).pass_all();
    until(&mut s, A, Step::PostcombatMain);
    s.cast(NAME).pass_all();
    assert_ne!(s.find(A, Battlefield, NAME), Some(bird));
    let before = [A, B, C].map(|p| s.st.player(p).life);
    s.cast("Test Ripples").pass_all();
    until(&mut s, A, Step::End);
    s.pass_all();
    assert_eq!(
        [A, B, C].map(|p| s.st.player(p).life),
        [before[0] + 3, before[1] - 3, before[2] - 3]
    );
}
#[test]
fn prevented_noncombat_and_other_names_do_not_qualify() {
    let mut sc = scene(A);
    let bird = sc.card(A, Battlefield, NAME);
    let other = sc.card(A, Battlefield, "Test Heron");
    sc.card(A, Hand, "Test Grey Mist");
    let mut st = sc.build();
    for (source, combat, amount) in [(bird, false, 2), (other, true, 2), (bird, true, 0)] {
        execute(
            &mut st,
            GameAction::Damage {
                source,
                target: DamageTarget::Player(B),
                amount,
                combat,
                deathtouch: false,
                infect: false,
                wither: false,
            },
        );
    }
    let mut s = Script::new(st);
    let before = s.st.player(B).life;
    s.cast("Test Grey Mist").pass_all().pass_all();
    s.pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: bird,
            defender: C,
        }
    });
    until(&mut s, A, Step::PostcombatMain);
    assert!(player_view(&s.st, B).named_combat_damage.is_empty());
    s.cast("Test Ripples").pass_all();
    until(&mut s, A, Step::End);
    s.pass_all();
    assert_eq!(s.st.player(B).life, before);
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn reject_a_mismatched_source_marker_or_lifetime() {
    for (old, new) in [
        ("Card.namedTest Reed; Voyager", "Card.namedTest Heron"),
        ("CombatDamage$ True", "CombatDamage$ False"),
        ("Duration$ Permanent", "Duration$ UntilEndOfTurn"),
        ("EffectOwner$ TriggeredTarget", "EffectOwner$ You"),
        ("Voyager_GE1", "Voyager_GE2"),
        ("LifeYouGainedThisTurn", "LifeYouLostThisTurn"),
        ("Unique$ True", "Unique$ False"),
    ] {
        assert!(
            !forge_test_blockers(&REED.replace(old, new)).is_empty(),
            "{old}"
        );
    }
}
