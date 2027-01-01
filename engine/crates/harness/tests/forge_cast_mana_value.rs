//! D-383, CR 202.3, 603.2, 613.4. Invented Forge scripts.
//! See docs/rules-notes/d383-cast-mana-value.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{GameConfig, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const WATCH: &str = "Name:Test River Guide\nManaCost:3\nTypes:Creature Otter\nPT:1/3\n\
 T:Mode$ SpellCast | ValidCard$ Card.nonCreature+cmcLTX | ValidActivatingPlayer$ Opponent | TriggerZones$ Battlefield | Execute$ Prize | TriggerDescription$ Text.\n\
 SVar:Prize:DB$ Draw\nSVar:X:Count$CardPower\nOracle:Text.";
const PULSE: &str = "Name:Test River Pulse\nManaCost:X X G\nTypes:Sorcery\n\
 A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const GIFT: &str = "Name:Test River Gift\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const DISPEL: &str = "Name:Test River Fog\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test River Cub\nManaCost:0\nTypes:Creature Otter\nPT:1/1\nOracle:";

fn setup(watcher: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watcher, PULSE, GIFT, DISPEL, CUB], &[]),
        383,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.cards(P, Battlefield, &["Forest"; 6]);
    sc.cards(
        P,
        Hand,
        &["Test River Pulse", "Test River Gift", "Test River Cub"],
    );
    for player in [P, Q] {
        sc.library(player, "Forest", 10);
    }
    sc
}

#[test]
fn strict_bound_uses_current_power_and_each_announced_x() {
    for (counters, triggers) in [(3, false), (4, false), (5, true)] {
        let mut sc = setup(WATCH);
        let src = sc.card(Q, Battlefield, "Test River Guide");
        sc.counters(src, CounterKind::PlusOne, counters);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(src)).join(" ");
        assert!(text.contains("an opponent casts a noncreature spell with mana value less than this creature's power"), "{text}");
        s.cast("Test River Pulse").x(2).pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(triggers));
        if triggers {
            assert_eq!(s.st.stack[1].facts.spell_mana_value, 5);
            s.pass_all();
            assert!(s.find(Q, Hand, "Forest").is_some());
        }
        s.pass_all();
        assert_eq!(s.st.player(P).life, 42);
    }
}

#[test]
fn removing_the_source_cannot_undo_the_cast_trigger() {
    let mut sc = setup(WATCH);
    sc.card(Q, Battlefield, "Test River Guide");
    sc.card(Q, Hand, "Test River Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test River Gift")
        .pay()
        .pass()
        .cast("Test River Fog")
        .target("Test River Guide")
        .pay()
        .pass_all();
    assert!(s.find(Q, Graveyard, "Test River Guide").is_some());
    assert_eq!(s.st.stack.len(), 2);
    let mark = s.events.len();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all().pass_all();
        assert!(g.find(Q, Hand, "Forest").is_some());
        assert_eq!(g.st.player(P).life, 42);
    }
    assert_eq!(&s.events[mark..], restored.events);
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn the_wrong_player_and_creature_spells_do_not_qualify() {
    let mut sc = setup(WATCH);
    for player in [P, Q] {
        sc.card(player, Battlefield, "Test River Guide");
    }
    let mut s = Script::new(sc.build());
    s.cast("Test River Cub").pay();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().cast("Test River Gift").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.stack[1].controller, Q);
}

#[test]
fn zero_and_negative_power_are_distinct_in_equality_tests() {
    for (power, op, qualifies) in [
        (-1, "EQ", false),
        (0, "EQ", true),
        (1, "EQ", false),
        (-1, "LT", false),
        (0, "LT", false),
        (1, "LT", true),
    ] {
        let watch = WATCH
            .replace("1/3", &format!("{power}/3"))
            .replace("cmcLT", &format!("cmc{op}"));
        let mut sc = setup(&watch);
        sc.card(Q, Battlefield, "Test River Guide");
        let mut s = Script::new(sc.build());
        s.cast("Test River Gift").pay();
        assert_eq!(s.st.stack.len(), 1 + usize::from(qualifies), "{power} {op}");
    }
}

#[test]
fn exact_counter_match_saves_mana_value_even_if_the_trigger_counters_the_spell() {
    let watch=WATCH.replace("Card.nonCreature+cmcLTX","Card.cmcEQX")
        .replace("Count$CardPower","Count$CardCounters.CHARGE")
        .replace("DB$ Draw","DB$ Counter | Defined$ TriggeredSpellAbility | SubAbility$ Bonus\nSVar:Bonus:DB$ GainLife | LifeAmount$ Y\nSVar:Y:TriggeredCardLKI$CardManaCost");
    for charges in [2, 3, 4] {
        let mut sc = setup(&watch);
        let id = sc.card(Q, Battlefield, "Test River Guide");
        sc.counters(id, CounterKind::CHARGE, charges);
        sc.counters(id, CounterKind::PlusOne, 2);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("mana value equal to the number of charge counters on this creature"),
            "{text}"
        );
        s.cast("Test River Pulse").x(1).pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(Q).life, if charges == 3 { 43 } else { 40 });
        assert_eq!(s.st.player(P).life, if charges == 3 { 40 } else { 41 });
    }
}

#[test]
fn unrelated_variables_and_unbound_comparisons_stay_blocked() {
    for bad in [
        WATCH.replace("CardPower","CardToughness"),
        WATCH.replace("cmcLTX","cmcLTY"),
        WATCH.replace("cmcLTX","cmcLTX+cmcGE2"),
        WATCH.replace("cmcLTX","cmcLTX,Instant"),
        WATCH.replace("cmcLTX","cmcLTX | ActivatorThisTurnCast$ EQ1"),
        WATCH.replace("SpellCast","SpellCastOrCopy"),
        WATCH.replace("Oracle:Text.","Oracle:Whenever an opponent casts a spell, if its mana value is less than this creature's power, draw a card."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
