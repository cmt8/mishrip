//! D-1149. Spell casting, intervening conditions and each other player's choice.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const WATCH: &str = "Test Lantern Watch";
const TURN: &str = "Name:Test Lantern Watch\nManaCost:4\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ Battlefield | SetPower$ 5 | SetToughness$ 5 | AddType$ Ooze | Description$ Text.\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ Opponent.!Active | TriggerZones$ Battlefield | Execute$ Spawn | TriggerDescription$ Text.\n\
 SVar:Spawn:DB$ Token | TokenScript$ g_2_2_test_lantern_bear\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "g_2_2_test_lantern_bear",
    "Name:Test Lantern Bear\nManaCost:no cost\nColors:green\nTypes:Creature Bear\nPT:2/2\nOracle:Text.",
);
const DRAW: &str = "Name:Test Lantern Watch\nManaCost:2\nTypes:Creature Bear\nPT:2/3\n\
 T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ Player | Execute$ Study | TriggerDescription$ Text.\n\
 SVar:Study:DB$ Draw | Defined$ TriggeredCardOpponent | NumCards$ 1 | OptionalDecider$ True\nOracle:Text.";
const TAX: &str = "Name:Test Lantern Watch\nManaCost:3\nTypes:Artifact Creature Construct\nPT:2/4\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Player | TriggerZones$ Battlefield | Execute$ Collect | TriggerDescription$ Text.\n\
 SVar:Collect:DB$ LoseLife | Defined$ TriggeredActivator | LifeAmount$ X\n\
 SVar:X:TriggeredActivator$SpellsCastThisTurn\nOracle:Text.";
const INSTANT: &str = "Name:Test Lantern Gift\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CREATURE: &str = "Name:Test Lantern Foal\nManaCost:0\nTypes:Creature Horse\nPT:1/2\nOracle:";
const COUNTER: &str = "Name:Test Lantern Mist\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Lantern Glass\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const LIMIT: &str = "Name:Test Lantern Rule\nManaCost:1\nTypes:Artifact\nS:Mode$ CantDraw | ValidPlayer$ Opponent | DrawLimit$ 1 | Description$ Text.\nOracle:Text.";
fn setup(watch: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(3),
        forge_test_catalog(&[watch, INSTANT, CREATURE, COUNTER, COPY, LIMIT], &[TOKEN]),
        1149,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.cards(
            p,
            Hand,
            &[
                "Test Lantern Gift",
                "Test Lantern Gift",
                "Test Lantern Mist",
                "Test Lantern Foal",
                "Test Lantern Glass",
            ],
        );
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(B, Battlefield, WATCH);
    sc
}
fn text(s: &Script) -> String {
    rules_text(s.st.card_def(s.find(B, Battlefield, WATCH).unwrap())).join(" ")
}
fn answer(s: &mut Script, p: PlayerId, yes: bool) {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::MayAbility, p));
    s.pick("draw", |_, o| {
        *o == if yes {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        }
    });
}
#[test]
fn only_the_opponent_casting_on_a_different_opponents_turn_triggers() {
    for caster in [A, B, C] {
        let mut s = Script::new(setup(TURN).build());
        let description = text(&s);
        assert!(
            description
                .contains("Whenever an opponent casts a spell, if it isn't that player's turn"),
            "{description}"
        );
        for _ in 0..caster.0 {
            s.pass();
        }
        s.cast("Test Lantern Gift");
        assert_eq!(s.st.stack.len(), if caster == C { 2 } else { 1 });
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let token = s.find(B, Battlefield, "Test Lantern Bear");
        if caster == C {
            let body = chars(&s.st, token.unwrap());
            assert_eq!((body.power, body.toughness), (Some(5), Some(5)));
            s.pass_all();
        } else {
            assert!(token.is_none());
        }
        assert_eq!(s.st.player(caster).life, 22);
    }
}
#[test]
fn only_noncreatures_offer_the_casters_opponents_a_draw_in_apnap_order() {
    let mut s = Script::new(setup(DRAW).build());
    let description = text(&s);
    assert!(
        description.contains("each of that player's opponents may draw a card"),
        "{description}"
    );
    s.cast("Test Lantern Foal").pass_all();
    assert!(s.st.stack.is_empty());
    s.pass().cast("Test Lantern Gift").pass_all();
    answer(&mut s, A, true);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::MayChosen {
            player: A,
            yes: true,
            ..
        }
    )));
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        answer(game, C, false);
        assert_eq!(game.kind(), ChoiceKind::Priority);
        assert_eq!(
            [A, B, C].map(|p| game.st.player(p).drawn_this_turn),
            [1, 0, 0]
        );
        assert!(game.find(A, Hand, "Test Lantern Gift").is_some());
        assert!(player_view(&game.st, B).players[A.index()].hand.is_none());
        assert_eq!(game.st.player(A).life, 20);
    }
    assert_eq!(save_json(&s.st), save_json(&restored.st));
}
#[test]
fn each_recipient_must_still_be_able_to_draw() {
    let mut sc = setup(DRAW);
    sc.card(C, Battlefield, "Test Lantern Rule");
    let mut s = Script::new(sc.build());
    s.cast("Test Lantern Gift").pass_all();
    answer(&mut s, B, true);
    answer(&mut s, C, true);
    assert_eq!(
        s.events
            .iter()
            .filter_map(|e| if let Event::Drew { player, .. } = e {
                Some(*player)
            } else {
                None
            })
            .collect::<Vec<_>>(),
        [B, C]
    );
    s.pass_all().cast("Test Lantern Gift").pass_all();
    answer(&mut s, C, true);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!([A, B, C].map(|p| s.st.player(p).drawn_this_turn), [0, 1, 2]);
}
#[test]
fn count_at_resolution_includes_responses_and_countered_spells_by_the_same_caster() {
    let mut s = Script::new(setup(TAX).build());
    let description = text(&s);
    assert!(
        description.contains("the number of spells that player has cast this turn"),
        "{description}"
    );
    s.pass().pass().cast("Test Lantern Gift");
    let spell = s.st.stack[0].id;
    s.cast("Test Lantern Mist").target_object(spell);
    assert_eq!(s.st.stack.len(), 4);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(C).life, 18);
    assert!(s.find(C, Graveyard, "Test Lantern Gift").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Lantern Gift").pass_all();
    assert_eq!(s.st.player(A).life, 19);
    s.pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!([A, B, C].map(|p| s.st.player(p).life), [21, 20, 16]);
}
#[test]
fn a_spell_copy_neither_triggers_nor_adds_to_the_count() {
    let mut s = Script::new(setup(TAX).build());
    s.cast("Test Lantern Gift")
        .cast("Test Lantern Glass")
        .target("Test Lantern Gift");
    s.pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 18);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 20);
}
#[test]
fn reject_other_player_filters_copies_and_unsupported_optional_draws() {
    let turn = TURN.replace(
        "Token | TokenScript$ g_2_2_test_lantern_bear",
        "Draw | Defined$ You",
    );
    assert!(forge_test_blockers(&turn).is_empty());
    for bad in [
        turn.replace("Opponent.!Active", "Opponent.Active"),
        turn.replace("ValidCard$ Card", "ValidCard$ Creature"),
        turn.replace(
            "Opponent.!Active",
            "Opponent.!Active | ActivatorThisTurnCast$ EQ1",
        ),
        TAX.replace("SpellCast", "SpellCastOrCopy"),
        TAX.replace(
            "TriggeredActivator$SpellsCastThisTurn",
            "TriggeredPlayer$SpellsCastThisTurn",
        ),
        TAX.replace(
            "SpellCast | ValidActivatingPlayer$ Player",
            "Phase | Phase$ Upkeep",
        )
        .replace("Defined$ TriggeredActivator", "Defined$ You"),
        DRAW.replace("NumCards$ 1", "NumCards$ 2"),
        DRAW.replace("OptionalDecider$ True", "OptionalDecider$ You"),
        DRAW.replace("SpellCast", "SpellCastOrCopy"),
        DRAW.replace("DB$ Draw", "DB$ Draw | ValidTgts$ Player"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1791. A spell filter changes what the triggering caster counts.
const FIRE: &str = "Name:Test Lantern Watch\nManaCost:3\nTypes:Creature Elemental\nPT:1/3\n\
 T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ Player | Execute$ Burn | TriggerDescription$ Text.\n\
 SVar:Burn:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ Heat\n\
 SVar:Heat:Count$ThisTurnCast_Card.nonCreature+ControlledBy TriggeredActivator\nOracle:Text.";

#[test]
fn noncreature_count_is_per_caster_at_resolution_and_tracks_countered_spells() {
    let mut s = Script::new(setup(FIRE).build());
    assert!(
        text(&s).contains("noncreature spells that player cast this turn"),
        "{}",
        text(&s)
    );
    s.cast("Test Lantern Foal").pass_all();
    assert_eq!(s.st.player(A).life, 20);
    s.cast("Test Lantern Gift")
        .cast("Test Lantern Mist")
        .target("Test Lantern Gift");
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 18);
    assert_eq!(s.st.stack.len(), 1);
    s.pass().cast("Test Lantern Gift").pass_all();
    assert_eq!(s.st.player(B).life, 19);
    s.pass_all();
    let mut resume = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut resume] {
        g.pass_all();
        assert_eq!([A, B, C].map(|p| g.st.player(p).life), [16, 21, 20]);
    }
    assert_eq!(s.st.state_hash(), resume.st.state_hash());
}

#[test]
fn a_matching_copy_does_not_increment_the_creature_filtered_count() {
    let mut s = Script::new(setup(FIRE).build());
    s.cast("Test Lantern Gift")
        .cast("Test Lantern Glass")
        .target("Test Lantern Gift");
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.stack.len(), 2);
    assert_eq!(s.st.player(A).life, 20);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 18);
}

#[test]
fn caster_filter_needs_a_matching_recipient_and_unambiguous_count() {
    for bad in [
        FIRE.replace("Defined$ TriggeredActivator", "Defined$ You"),
        FIRE.replace(
            "Card.nonCreature+ControlledBy",
            "Instant,Sorcery.ControlledBy",
        ),
        FIRE.replace("Card.nonCreature+ControlledBy", "Card.OppCtrl+ControlledBy"),
        FIRE.replace(
            "ControlledBy TriggeredActivator",
            "ControlledBy TriggeredPlayer",
        ),
        FIRE.replace(
            "Card.nonCreature+ControlledBy",
            "Card.attacking+ControlledBy",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
