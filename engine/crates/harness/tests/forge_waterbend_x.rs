//! D-1598. CR 107.3a, 602.2b, 613.4b and 701.67 (2026-11-06).
//! See docs/rules-notes/d1598-waterbend-x.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive,
    layers::chars,
    mana::ManaType::Green,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAGE: &str = "Name:Test Tide Pilot\nManaCost:2\nTypes:Creature Human\nPT:1/2\n\
 A:AB$ AnimateAll | Cost$ Waterbend<X> | XMin$ 1 | ValidCards$ Creature.YouCtrl | PlayerTurn$ True | Power$ X | Toughness$ X | SpellDescription$ Text.\n\
 SVar:X:Count$xPaid\nOracle:Text.";
const GOLEM: &str = "Name:Test Tide Statue\nManaCost:1\nTypes:Artifact Creature Golem\nPT:1/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Tide Gull\nManaCost:0\nTypes:Creature Bird\nPT:1/1\nOracle:";
const STONE: &str = "Name:Test Tide Jewel\nManaCost:1\nTypes:Artifact\nOracle:";
const NAME: &str = "Test Tide Pilot";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAGE, GOLEM, BIRD, STONE], &[]),
        1598,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn tap(s: &mut Script, source: ObjectId) {
    s.pick("waterbend", |_, o| {
        *o == OptionDesc::TapToPay { source, mana: None }
    });
}
fn offered(s: &Script) -> bool {
    s.has(|s, o| matches!(o,OptionDesc::ActivateAbility{source,..} if s.name(*source)==NAME))
}
#[test]
fn announce_before_paying_and_use_the_same_x_on_resolution() {
    let mut sc = scene();
    let mage = sc.card(A, Battlefield, NAME);
    sc.sick(mage);
    let statue = sc.card(A, Battlefield, "Test Tide Statue");
    sc.counters(statue, CounterKind::PlusOne, 1);
    let jewel = sc.card(A, Battlefield, "Test Tide Jewel");
    let their = sc.card(B, Battlefield, "Test Tide Gull");
    sc.card(A, Hand, "Test Tide Gull");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(mage)).join(" ");
    assert!(
        text.contains("Waterbend {X}")
            && text.contains("X can't be 0")
            && text.contains("your turn"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 1, max: 3 });
    s.x(3).tap("Test Tide Statue", Green);
    assert!(!s.options().contains(&OptionDesc::TapToPay {
        source: statue,
        mana: None
    }));
    tap(&mut s, mage);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        tap(g, jewel);
        assert_eq!(g.st.stack.last().unwrap().x, 3);
        assert!(
            g.st.object(jewel).tapped && g.st.object(mage).tapped && g.st.object(statue).tapped
        );
        g.pass_all();
        let stats = |id| {
            let c = chars(&g.st, id);
            (c.power, c.toughness)
        };
        assert_eq!(stats(mage), (Some(3), Some(3)));
        assert_eq!(stats(statue), (Some(4), Some(4)));
        assert_eq!(stats(their), (Some(1), Some(1)));
        g.cast("Test Tide Gull").pass_all();
        let after = g.find(A, Battlefield, "Test Tide Gull").unwrap();
        assert_eq!(chars(&g.st, after).power, Some(1));
        g.st.check_invariants().unwrap();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(
        s.count(|e| matches!(e,Event::ManaAdded{source:Some(id),..}if *id==mage||*id==jewel)),
        0
    );
}
#[test]
fn no_free_zero_or_off_turn_activation() {
    for off_turn in [false, true] {
        let mut sc = scene();
        let mage = sc.card(A, Battlefield, NAME);
        if off_turn {
            sc.turn(B, Step::PrecombatMain);
        } else {
            sc.tapped(mage);
        }
        sc.card(B, Battlefield, "Test Tide Jewel");
        let mut s = Script::new(sc.build());
        if off_turn {
            s.pass();
        }
        assert_eq!(s.who(), A);
        assert!(!offered(&s));
    }
}
#[test]
fn reject_ambiguous_prices_and_unbound_amounts() {
    for bad in [
        MAGE.replace("XMin$ 1 | ", ""),
        MAGE.replace("XMin$ 1", "XMin$ 0"),
        MAGE.replace("Waterbend<X>", "Waterbend<X> 1"),
        MAGE.replace("Waterbend<X>", "Waterbend<2>"),
        MAGE.replace("Count$xPaid", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

// D-1467. Announce a variable waterbend cost in addition to a fixed price.
const SURF: &str = r#"Name:Test Quiet Surf
ManaCost:1 U
Types:Instant
S:Mode$ RaiseCost | ValidCard$ Card.Self | Activator$ You | Type$ Spell | Cost$ Waterbend<X> | EffectZone$ All | Description$ Text.
A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Announce$ X | TargetMin$ X | TargetMax$ X | Origin$ Battlefield | Destination$ Exile | SubAbility$ Wait | RememberChanged$ True | SpellDescription$ Text.
SVar:Wait:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Rejoin | RememberObjects$ RememberedLKI | TriggerDescription$ Text. | SubAbility$ Done
SVar:Rejoin:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI
SVar:Done:DB$ Cleanup | ClearRemembered$ True
SVar:X:Count$xPaid
Oracle:As an additional cost to cast this spell, waterbend {X}.\nExile X target creatures you control. Return those cards to the battlefield under their owners' control at the beginning of the next end step."#;

fn wave(lands: usize) -> (Script, Vec<ObjectId>, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SURF, BIRD, STONE], &[]),
        1467,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.cards(A, Battlefield, &vec!["Island"; lands]);
    let flock = sc.cards(A, Battlefield, &["Test Tide Gull"; 2]);
    sc.sick(flock[0]);
    let rock = sc.card(A, Battlefield, "Test Tide Jewel");
    sc.card(B, Battlefield, "Test Tide Gull");
    let spell = sc.card(A, Hand, "Test Quiet Surf");
    let g = Script::new(sc.build());
    let text = rules_text(g.st.card_def(spell)).join(" ");
    assert!(
        text.contains("waterbend {X}")
            && text.contains("X target creatures")
            && text.contains("next end step"),
        "{text}"
    );
    (g, flock, rock)
}
#[test]
fn additional_x_limits_both_targets_and_payment_and_the_group_returns() {
    use engine_core::{Response, mana::ManaType::Blue};
    let (mut s, birds, jewel) = wave(2);
    s.cast("Test Quiet Surf");
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.x(2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    assert_eq!(s.options().len(), 2);
    s.respond(Response::Pick(vec![1, 0]))
        .tap("Island", Blue)
        .tap("Island", Blue);
    s.pick("first", |_, o| {
        *o == OptionDesc::Waterbend { source: birds[0] }
    });
    let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut again] {
        g.pick("second", |_, o| {
            *o == OptionDesc::Waterbend { source: jewel }
        });
        let spell = &g.st.stack[0];
        assert_eq!(spell.x, 2);
        assert_eq!(chars(&g.st, spell.id).mana_value(), 2);
        assert!(!g.st.object(birds[1]).tapped);
        g.pass_all();
        assert_eq!(g.st.zones.exile.len(), 2);
        assert_eq!(g.st.delayed.len(), 1);
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), 1);
        g.pass_all();
        assert!(g.st.zones.exile.is_empty());
        assert_eq!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| g.name(id) == "Test Tide Gull"
                    && g.st.object(id).owner == A
                    && !birds.contains(&id))
                .count(),
            2
        );
    }
    assert_eq!(s.st.state_hash(), again.st.state_hash());
}
#[test]
fn extra_taps_do_not_pay_the_printed_price_even_at_zero() {
    use engine_core::mana::ManaType::Blue;
    let (s, _, _) = wave(1);
    assert!(!s.can_cast("Test Quiet Surf"));
    for n in [0, 1] {
        let (mut g, birds, jewel) = wave(2);
        g.cast("Test Quiet Surf").x(n);
        if n == 1 {
            g.target_object(birds[0]);
        }
        g.tap("Island", Blue);
        assert!(
            !g.options()
                .iter()
                .any(|o| matches!(o, OptionDesc::Waterbend { .. }))
        );
        g.tap("Island", Blue);
        if n == 1 {
            g.pick("bend", |_, o| *o == OptionDesc::Waterbend { source: jewel });
        }
        assert_eq!(g.kind(), ChoiceKind::Priority);
        g.pass_all();
        assert_eq!(g.st.zones.exile.len(), n as usize);
    }
}
#[test]
fn other_waterbend_scopes_and_variables_are_not_this_payment() {
    for bad in [
        SURF.replace("Announce$ X | ", ""),
        SURF.replace("EffectZone$ All", "EffectZone$ Battlefield"),
        SURF.replace("Count$xPaid", "Count$YourHand"),
        SURF.replace("Cost$ Waterbend<X>", "Cost$ Waterbend<X> T"),
        SURF.replace("Activator$ You", "Activator$ Opponent"),
        SURF.replace("ManaCost:1 U", "ManaCost:X U"),
        SURF.replace("TargetMin$ X", "TargetMin$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn a_free_cast_still_announces_and_pays_the_additional_x() {
    let gate = "Name:Test Calm Straits\nManaCost:0\nTypes:Instant\nA:SP$ Draw | NumCards$ 1 | SubAbility$ Offer | SpellDescription$ Text.\nSVar:Offer:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SURF, BIRD, gate], &[]),
        1467,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    let bird = sc.card(A, Battlefield, "Test Tide Gull");
    let surf = sc.card(A, Hand, "Test Quiet Surf");
    sc.card(A, Hand, "Test Calm Straits");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Quiet Surf"));
    s.cast("Test Calm Straits").pass_all();
    s.pick("cast without printed mana", |_, o| {
        *o == OptionDesc::Card { card: surf }
    });
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
    s.x(1).target_object(bird).pick("waterbend", |_, o| {
        *o == OptionDesc::Waterbend { source: bird }
    });
    assert!(s.st.object(bird).tapped);
    assert_eq!(s.st.stack.last().unwrap().x, 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
}
