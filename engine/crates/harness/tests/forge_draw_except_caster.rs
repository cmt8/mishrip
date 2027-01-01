//! D-920. CR 121.2, 601.2i and 603.2.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, PlayerId, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Name:Test Open Archive\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidCard$ Card.MultiColor | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | ActivatorThisTurnCast$ EQ1 | Execute$ Share | TriggerDescription$ Text.\n\
 SVar:Share:DB$ Draw | Defined$ NonTriggeredCardController\nOracle:Text.";
const RED: &str = "Name:Test Red Spark\nManaCost:R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Fire Rain\nManaCost:R G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Faint Echo\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Study Time\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";

fn setup(watch: &str, active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, RED, BOTH, STOP, LIMIT], &[]),
        920,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.cards(
            p,
            Battlefield,
            &["Mountain", "Mountain", "Mountain", "Forest", "Forest"],
        );
    }
    sc.turn(active, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Open Archive");
    sc
}
fn draws(s: &Script) -> Vec<PlayerId> {
    s.events
        .iter()
        .filter_map(|e| {
            if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn only_the_first_matching_spell_excludes_its_caster_even_for_an_opponent() {
    for (caster, other) in [(A, [B, C]), (B, [C, A]), (C, [A, B])] {
        let mut sc = setup(WATCH, caster);
        sc.cards(
            caster,
            Hand,
            &["Test Red Spark", "Test Fire Rain", "Test Fire Rain"],
        );
        let mut s = Script::new(sc.build());
        let id = s.find(A, Battlefield, "Test Open Archive").unwrap();
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("each player other than that spell's caster draws a card"),
            "{text}"
        );
        s.cast("Test Red Spark").pay().pass_all();
        assert!(draws(&s).is_empty());
        s.cast("Test Fire Rain").pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert_eq!(draws(&s), other);
        assert_eq!(s.st.stack.len(), 1);
        let view = player_view(&s.st, caster);
        for p in other {
            assert_eq!(view.players[p.index()].hand_size, 1);
            assert!(view.players[p.index()].hand.is_none());
        }
        s.pass_all();
        s.cast("Test Fire Rain").pay().pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(draws(&s), other);
    }
}

#[test]
fn a_countered_spell_still_uses_its_original_caster_across_restore() {
    let mut sc = setup(WATCH, A);
    sc.cards(B, Hand, &["Test Fire Rain", "Test Faint Echo"]);
    let mut s = Script::new(sc.build());
    s.pass().cast("Test Fire Rain").pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Faint Echo")
        .target_object(spell)
        .pay()
        .pass_all();
    assert!(s.find(B, Graveyard, "Test Fire Rain").is_some());
    assert_eq!(s.st.stack.len(), 1);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.pass_all();
        assert_eq!(draws(game), [A, C]);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn draw_limits_apply_per_recipient_and_the_next_player_can_also_cast_their_first_spell() {
    let two = WATCH.replace("DB$ Draw", "DB$ Draw | NumCards$ 2");
    let mut sc = setup(&two, A);
    sc.card(C, Battlefield, "Test Study Time");
    sc.card(A, Hand, "Test Fire Rain");
    sc.card(B, Hand, "Test Fire Rain");
    let mut s = Script::new(sc.build());
    s.cast("Test Fire Rain").pay().pass_all().pass_all();
    assert_eq!(draws(&s), [B, C, C]);
    s.pass().cast("Test Fire Rain").pay().pass_all();
    assert_eq!(draws(&s), [B, C, C, A, C, C]);
}

#[test]
fn require_an_actual_cast_and_an_untargeted_fixed_draw() {
    for card in [
        WATCH
            .replace("SpellCast", "SpellCastOrCopy")
            .replace("ActivatorThisTurnCast$ EQ1 | ", ""),
        WATCH.replace("NonTriggeredCardController", "NonTriggeredActivator"),
        WATCH.replace("DB$ Draw", "DB$ Draw | ValidTgts$ Player"),
        WATCH.replace("DB$ Draw", "DB$ Draw | NumCards$ X"),
        WATCH.replace("DB$ Draw", "DB$ Draw | NumCards$ 0"),
        WATCH.replace("DB$ Draw", "DB$ GainLife | LifeAmount$ 2"),
        WATCH
            .replace(
                "SpellCast | ValidCard$ Card.MultiColor | ValidActivatingPlayer$ Player",
                "Phase | Phase$ Upkeep",
            )
            .replace("ActivatorThisTurnCast$ EQ1 | ", ""),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
