//! D-2300. CR 101.4, 118.12, 119.4, 701.21. See docs/rules-notes/d2300-life-per-permanent.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Crimson Levy";
const LEVY: &str = "Name:Test Crimson Levy
ManaCost:X
Types:Instant
A:SP$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Save | SubAbility$ Collect | SpellDescription$ Text.
SVar:Save:DB$ ChooseCard | Choices$ Creature.RememberedPlayerCtrl | Defined$ Remembered | Amount$ Count$Valid Creature.RememberedPlayerCtrl | MinAmount$ 0 | RememberChosen$ True
SVar:Collect:DB$ RepeatEach | RepeatSubAbility$ Price | RepeatPlayers$ Player | LoseLifeMap$ True | SubAbility$ Remove
SVar:Price:DB$ Pump | UnlessPayer$ Remembered | UnlessCost$ PayLife<Fee> | ForgetObjects$ Valid Creature.RememberedPlayerCtrl
SVar:Remove:DB$ SacrificeAll | ValidCards$ Creature.!IsRemembered | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
SVar:Fee:SVar$X/Times.Saved
SVar:Saved:Count$Valid Creature.RememberedPlayerCtrl+IsRemembered
Oracle:Text unless paid.";
const BIRD: &str = "Name:Test Dusk Owl\nManaCost:1\nTypes:Creature Bird\nPT:2/2\nK:Hexproof\nK:Indestructible\nOracle:Text.";
const LOCK: &str = "Name:Test Safe Heart\nManaCost:2\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
const PIN: &str = "Name:Test Safe Perch\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\nS:Mode$ CantSacrifice | ValidCard$ Creature.EquippedBy | Description$ Text.\nOracle:Text.";
const GAUGE: &str = "Name:Test Heart Gauge\nManaCost:2\nTypes:Artifact\nT:Mode$ PayLife | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\nSVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:TriggerCount$LifeAmount\nOracle:Text.";
fn scene(levy: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[levy, BIRD, LOCK, PIN, GAUGE], &[]),
        2300,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.life(p, 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn apnap_and_public_selections_before_a_single_batch() {
    let mut sc = scene(LEVY);
    sc.turn(B, Step::PrecombatMain);
    sc.life(B, 5);
    let x = sc.card(B, Battlefield, "Test Dusk Owl");
    let y = sc.card(B, Battlefield, "Test Dusk Owl");
    let z = sc.card(B, Battlefield, "Test Dusk Owl");
    let third = sc.card(C, Battlefield, "Test Dusk Owl");
    let own = sc.card(A, Battlefield, "Test Dusk Owl");
    sc.card(B, Battlefield, "Test Heart Gauge");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("unless they pay X life"), "{text}");
    s.pass().pass().cast(NAME).x(2).pay().pass_all();
    assert_eq!(s.who(), B);
    assert_eq!(s.kind(), ChoiceKind::PayLifeToKeep { life: 2 });
    assert_eq!(s.options(), [x, y, z].map(|card| OptionDesc::Card { card }));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 2 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![0, 1, 2])).is_err());
    assert_eq!(hash, s.st.state_hash());
    s.respond(Response::Pick(vec![0, 2]));
    assert_eq!(s.who(), C);
    assert_eq!(player_view(&s.st, C).public_choices, [(B, vec![x, z])]);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![]));
        assert_eq!(g.who(), A);
        assert_eq!(g.options(), [OptionDesc::Card { card: own }]);
        assert_eq!(
            player_view(&g.st, A).public_choices,
            [(B, vec![x, z]), (C, vec![])]
        );
        assert_eq!(g.st.player(B).life, 5);
        assert!(g.st.zones.battlefield.contains(&third));
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.st.player(B).life, 1);
        assert_eq!(g.st.player(A).life, 10);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::LifeChanged {
                    player: B,
                    delta: -4,
                    ..
                }
            )),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
        for id in [y, third] {
            assert!(!g.st.objects.contains_key(&id));
        }
        for id in [x, z, own] {
            assert!(g.st.zones.battlefield.contains(&id));
        }
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert_eq!(g.st.player(B).life, 5);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn zero_price_may_still_be_declined_and_cannot_sacrifice_does_not_force_payment() {
    for price in [0, 2] {
        let mut sc = scene(LEVY);
        sc.card(B, Battlefield, "Test Safe Heart");
        let locked = sc.card(B, Battlefield, "Test Dusk Owl");
        let pinned = sc.card(C, Battlefield, "Test Dusk Owl");
        let pin = sc.card(C, Battlefield, "Test Safe Perch");
        sc.attach(pin, pinned);
        let ordinary = sc.card(C, Battlefield, "Test Dusk Owl");
        let mut s = Script::new(sc.build());
        s.cast(NAME).x(price).pay().pass_all();
        if price == 0 {
            assert_eq!(s.who(), B);
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.who(), C);
        assert_eq!(
            s.options(),
            [pinned, ordinary].map(|card| OptionDesc::Card { card })
        );
        s.respond(Response::Pick(vec![]));
        assert!(s.st.zones.battlefield.contains(&pinned));
        assert!(!s.st.zones.battlefield.contains(&ordinary));
        assert_eq!(s.st.zones.battlefield.contains(&locked), price == 0);
        assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
    }
}
#[test]
fn other_permanent_type_and_exact_or_insufficient_life() {
    let mut sc = scene(&LEVY.replace("Creature", "Artifact"));
    sc.life(B, 2);
    sc.life(C, 1);
    let bird = sc.card(A, Battlefield, "Test Dusk Owl");
    sc.card(B, Battlefield, "Test Safe Perch");
    sc.card(C, Battlefield, "Test Safe Perch");
    let mut s = Script::new(sc.build());
    s.cast(NAME).x(2).pay().pass_all();
    assert_eq!(s.who(), B);
    s.respond(Response::Pick(vec![0]));
    assert!(s.st.zones.battlefield.contains(&bird));
    assert!(!s.st.in_game(B));
    let moved = s.find(C, Graveyard, "Test Safe Perch").unwrap();
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { player: C, object } if *object == moved)),
        1
    );
}
#[test]
fn refuse_mismatched_bindings_or_extra_instructions() {
    for (from, to) in [
        ("X:Count$xPaid", "X:Count$YourLifeTotal"),
        ("MinAmount$ 0", "MinAmount$ 1"),
        ("LoseLifeMap$ True", "LoseLifeMap$ False"),
        ("UnlessPayer$ Remembered", "UnlessPayer$ You"),
        ("Times.Saved", "Plus.Saved"),
        ("Ctrl+IsRemembered", "Ctrl"),
        (
            "Valid Creature.RememberedPlayerCtrl",
            "Valid Land.RememberedPlayerCtrl",
        ),
        ("Creature.!IsRemembered", "Land.!IsRemembered"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("DB$ Pump", "DB$ Pump | NumAtt$ 2"),
        ("ManaCost:X", "ManaCost:0"),
        ("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        ("ForgetObjects$ Valid Creature", "ForgetObjects$ Valid Land"),
    ] {
        let bad = LEVY.replacen(from, to, 1);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
