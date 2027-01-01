//! Spells that target something (D-123). Rules in docs/rules-notes/d123-cast-targets.md.
//! Invented cards in Forge's format, compiled and played.

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, PlayerId, Response, player_view};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn watcher(mode: &str) -> String {
    format!(
        "Name:Test Beacon\nManaCost:G\nTypes:Creature Elf\nPT:1/9\n\
        T:Mode$ {mode} | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
        SVar:TrigGain:DB$ GainLife | LifeAmount$ 3\nOracle:Text."
    )
}

const HEROIC: &str = "SpellCast | ValidActivatingPlayer$ You | TargetsValid$ Card.Self";
const SPARK: &str = "Name:Test Cinder\nManaCost:R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Cinder Pair\nManaCost:R\nTypes:Instant\n\
    A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 1 | SubAbility$ More | SpellDescription$ Text.\n\
    SVar:More:DB$ DealDamage | ValidTgts$ Any | NumDmg$ 1\nOracle:Text.";
const AURA: &str = "Name:Test Beacon Light\nManaCost:W\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
    S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.\nOracle:Text.";

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(cards, &[]),
        123,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn beacon_text(s: &Script) -> String {
    let cat = &s.st.catalog;
    card_model::describe::rules_text(cat.get(cat.find("Test Beacon").unwrap())).join(" ")
}

// CR 115.3, 601.2i, 603.2c (2026-11-06): two instances of "target" naming the same
// permanent are one cast. Check the second instance even if the first doesn't name it.
#[test]
fn heroic_triggers_once_for_the_source_not_its_namesakes() {
    let mut sc = scenario(&[&watcher(HEROIC), PAIR]);
    let first = sc.card(P0, Zone::Battlefield, "Test Beacon");
    let second = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Cinder Pair"; 2]);
    let mut s = Script::new(sc.build());
    assert_eq!(
        beacon_text(&s),
        "Whenever you cast a spell that targets this creature, you gain 3 life."
    );
    s.cast("Test Cinder Pair")
        .target_object(first)
        .target_object(first)
        .pay();
    let stack = player_view(&s.st, P1).stack;
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[1].ability_of, Some(first));
    assert_eq!(stack[1].about, Some(stack[0].id), "that spell");
    s.pass_all();
    assert_eq!(s.st.player(P0).life, 43, "before the spell resolves");
    assert_eq!(s.st.object(first).damage_marked, 0);
    s.pass_all();
    assert_eq!(s.st.object(first).damage_marked, 2);
    s.cast("Test Cinder Pair")
        .target_player(P1)
        .target_object(second)
        .pay();
    let stack = player_view(&s.st, P1).stack;
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[1].ability_of, Some(second));
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 46);
}

// CR 115.1b, 601.2c (2026-11-06). Auras target as spells. Both the spell kind and
// the target must match. This is a cast trigger, not a trigger on attachment.
#[test]
fn aura_spell_targeting_this_creature() {
    let aura = watcher(
        "SpellCast | ValidCard$ Aura | ValidActivatingPlayer$ You | TargetsValid$ Card.Self",
    );
    let mut sc = scenario(&[&aura, AURA, SPARK]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Plains", "Plains"]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    let other = sc.card(P1, Zone::Battlefield, "Test Elf");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Cinder", "Test Beacon Light", "Test Beacon Light"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder").target_object(hero).pay().pass_all();
    s.cast("Test Beacon Light")
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 40);
    s.cast("Test Beacon Light")
        .target_object(hero)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
    assert_eq!(s.st.stack.len(), 1, "the Aura is still a spell");
    s.pass_all();
    assert!(s.st.stack.is_empty());
}

// CR 601.2i, 602.2, 707.10 (2026-11-06). Neither activating an ability, copying a spell,
// nor changing targets casts a spell targeting the creature.
#[test]
fn heroic_does_not_see_abilities_copies_or_retargeting() {
    let ping = "Name:Test Ember Bell\nManaCost:1\nTypes:Artifact\n\
        A:AB$ DealDamage | Cost$ T | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let copy = "Name:Test Cinder Echo\nManaCost:U\nTypes:Instant\n\
        A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
    let move_target = "Name:Test Cinder Shift\nManaCost:U\nTypes:Instant\n\
        A:SP$ ChangeTargets | TargetType$ Spell | Optional$ True | ValidTgts$ Card | SpellDescription$ Text.\n\
        Oracle:You may choose new targets for target spell.";
    let mut sc = scenario(&[&watcher(HEROIC), SPARK, ping, copy, move_target]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Mountain", "Island", "Island", "Test Ember Bell"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Cinder", "Test Cinder Echo", "Test Cinder Shift"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Ember Bell").target_object(hero).pass_all();
    s.cast("Test Cinder").target_player(P1).pay();
    s.cast("Test Cinder Shift")
        .target("Test Cinder")
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_object(hero);
    s.cast("Test Cinder Echo")
        .target("Test Cinder")
        .pay()
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.object(hero).damage_marked, 3);
    assert_eq!(s.st.player(P0).life, 40);
    assert!(s.st.stack.is_empty());
}

// CR 603.2c, 603.3a (2026-11-06). "You" in TargetsValid is the trigger controller,
// even when an opponent casts the spell. Two matching targets still mean one trigger.
#[test]
fn a_spell_targeting_you_or_a_creature_you_control() {
    let ward = watcher(
        "SpellCast | ValidActivatingPlayer$ Opponent | TargetsValid$ You,Creature.YouCtrl+inZoneBattlefield",
    );
    let mut sc = scenario(&[&ward, PAIR, SPARK]);
    let hero = sc.card(P1, Zone::Battlefield, "Test Beacon");
    let elf = sc.card(P0, Zone::Battlefield, "Test Elf");
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 4]);
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Cinder",
            "Test Cinder",
            "Test Cinder",
            "Test Cinder Pair",
        ],
    );
    sc.card(P1, Zone::Battlefield, "Mountain");
    sc.card(P1, Zone::Hand, "Test Cinder");
    let mut s = Script::new(sc.build());
    assert!(
        beacon_text(&s)
            .contains("an opponent casts a spell that targets you or a creature you control")
    );
    s.cast("Test Cinder").target_object(elf).pay().pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Cinder")
        .target_object(hero)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P1).life, 43);
    s.cast("Test Cinder")
        .target_player(P1)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P1).life, 45);
    s.cast("Test Cinder Pair")
        .target_player(P1)
        .target_object(hero)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P1).life, 47);
    s.pass()
        .cast("Test Cinder")
        .target_object(hero)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty(), "the wrong player cast that spell");
}

// CR 109.2, 603.10 (2026-11-06). A targeted creature card isn't a creature. What a
// permanent is when the cast completes includes continuous effects.
#[test]
fn an_instant_or_sorcery_targeting_a_creature() {
    let repartee = watcher(
        "SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | TargetsValid$ Creature.inZoneBattlefield",
    );
    let scour = "Name:Test Cinders\nManaCost:B\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Creature.YouCtrl | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\n\
        Oracle:Exile target creature card from your graveyard.";
    let mut sc = scenario(&[&repartee, scour, SPARK, AURA]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Mountain", "Plains"]);
    sc.card(P0, Zone::Graveyard, "Test Elf");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Cinders", "Test Cinder", "Test Beacon Light"],
    );
    let mut s = Script::new(sc.build());
    assert!(beacon_text(&s).contains("an instant or sorcery spell that targets a creature"));
    s.cast("Test Cinders").target("Test Elf").pay().pass_all();
    s.cast("Test Beacon Light")
        .target_object(hero)
        .pay()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 40);
    s.cast("Test Cinder")
        .target_object(hero)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

// CR 601.2h–i, 603.10 (2026-11-06). A target sacrificed to pay for the spell has
// left before the cast trigger is checked.
#[test]
fn targets_are_judged_after_costs() {
    let witness = watcher(
        "SpellCast | ValidActivatingPlayer$ You | TargetsValid$ Creature.inZoneBattlefield+YouCtrl",
    );
    let offering = "Name:Test Ash Offering\nManaCost:B\nTypes:Instant\n\
        A:SP$ DealDamage | Cost$ B Sac<1/Creature> | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&witness, offering]);
    sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.card(P0, Zone::Battlefield, "Swamp");
    let elf = sc.card(P0, Zone::Battlefield, "Test Elf");
    sc.card(P0, Zone::Hand, "Test Ash Offering");
    let mut s = Script::new(sc.build());
    s.cast("Test Ash Offering").target_object(elf).pay();
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    let i = s
        .options()
        .iter()
        .position(|o| matches!(o, engine_core::OptionDesc::Card { card } if *card == elf))
        .unwrap();
    s.respond(Response::Pick(vec![i])).pass_all();
    assert!(s.find(P0, Zone::Graveyard, "Test Elf").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(P0).life, 40);
}

// CR 601.2a, 601.2i (2026-11-06). "Second" counts that caster's own previous cast,
// including spells put on the stack before the source was on the battlefield.
#[test]
fn a_players_second_spell_and_your_second_spell() {
    for (who, valid, life) in [("Player", "Card", 46), ("You", "Card.YouCtrl", 43)] {
        let second = watcher(&format!(
            "SpellCast | ValidCard$ {valid} | ValidActivatingPlayer$ {who} | ActivatorThisTurnCast$ EQ2"
        ));
        let mut sc = scenario(&[&second, SPARK]);
        for p in [P0, P1] {
            sc.cards(p, Zone::Battlefield, &["Mountain"; 2]);
            sc.cards(p, Zone::Hand, &["Test Cinder"; 2]);
        }
        sc.card(P0, Zone::Battlefield, "Forest");
        sc.card(P0, Zone::Hand, "Test Beacon");
        let mut s = Script::new(sc.build());
        s.cast("Test Beacon").pay().pass_all();
        let hero = s.find(P0, Zone::Battlefield, "Test Beacon").unwrap();
        s.pass()
            .cast("Test Cinder")
            .target_object(hero)
            .pay()
            .pass_all();
        assert_eq!(s.st.player(P0).life, 40);
        s.cast("Test Cinder")
            .target_object(hero)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(P0).life, 43);
        s.pass()
            .cast("Test Cinder")
            .target_object(hero)
            .pay()
            .pass_all();
        if !s.st.stack.is_empty() {
            s.pass_all();
        }
        assert_eq!(s.st.player(P0).life, life);
    }
}

#[test]
fn unsupported_filters_keep_a_named_blocker() {
    for (mode, reason) in [
        (
            "SpellCast | TargetsValid$ Creature.inZoneGraveyard",
            "TargetsValid",
        ),
        (
            "SpellCast | TargetsValid$ Creature.inZoneBattlefield+Bogus",
            "filter:.Bogus",
        ),
        (
            "SpellCast | TargetsValid$ Card.Self | IsSingleTarget$ False",
            "IsSingleTarget",
        ),
        (
            "SpellCast | TargetsValid$ Card.Self | ValidCard$ Card.YouCtrl | ValidActivatingPlayer$ Opponent",
            "trig:SpellCast card",
        ),
        (
            "SpellCast | TargetsValid$ Card.Self | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ2",
            "TargetsValid",
        ),
        ("SpellCastOrCopy | TargetsValid$ Card.Self", "TargetsValid"),
        (
            "SpellCast | TargetsValid$ Creature.YouDontCtrl",
            "TargetsValid",
        ),
    ] {
        let blockers = forge_test_blockers(&watcher(mode));
        assert!(
            blockers.iter().any(|b| b.contains(reason)),
            "{mode}: {blockers:?}"
        );
    }
    let intervening = watcher(HEROIC).replace(
        "Oracle:Text.",
        "Oracle:Whenever you cast a spell, if it targets Test Beacon, you gain 3 life.",
    );
    assert!(
        forge_test_blockers(&intervening)
            .iter()
            .any(|b| b.contains("if it targets"))
    );
}

// CR 115.9c (2026-11-06): “targets only” tests how many different objects or
// players were named, across the whole spell.
#[test]
fn only_counts_distinct_targets() {
    let mirror = watcher(&format!("{HEROIC} | IsSingleTarget$ True"));
    let mut sc = scenario(&[&mirror, PAIR]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 2]);
    sc.cards(P0, Zone::Hand, &["Test Cinder Pair"; 2]);
    let mut s = Script::new(sc.build());
    assert!(beacon_text(&s).contains("that targets only this creature"));
    s.cast("Test Cinder Pair")
        .target_object(hero)
        .target_player(P1)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty(), "it targeted a player too");
    s.cast("Test Cinder Pair")
        .target_object(hero)
        .target_object(hero)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(P0).life, 43);
}

// CR 603.10 (2026-11-06). A static effect makes a creature an artifact. Both
// alternatives apply to one spell, still just one cast.
#[test]
fn tests_all_target_types_as_they_are_now() {
    let beacon = watcher(
        "SpellCast | ValidActivatingPlayer$ You | ValidCard$ Instant.YouCtrl,Sorcery.YouCtrl | TargetsValid$ Artifact.inZoneBattlefield,Land.inZoneBattlefield",
    );
    let field = "Name:Test Silver Field\nManaCost:U\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddType$ Artifact | Description$ Text.\nOracle:Text.";
    let tap = "Name:Test Silver Bell\nManaCost:U\nTypes:Instant\n\
        A:SP$ Tap | ValidTgts$ Permanent | SubAbility$ More | SpellDescription$ Text.\n\
        SVar:More:DB$ Tap | ValidTgts$ Permanent\nOracle:Text.";
    let mut sc = scenario(&[&beacon, field, tap]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    let elf = sc.card(P1, Zone::Battlefield, "Test Elf");
    let land = sc.card(P1, Zone::Battlefield, "Forest");
    sc.card(P0, Zone::Battlefield, "Test Silver Field");
    sc.cards(P0, Zone::Battlefield, &["Island"; 3]);
    sc.cards(P0, Zone::Hand, &["Test Silver Bell"; 3]);
    let mut s = Script::new(sc.build());
    for (a, b, life) in [(hero, elf, 43), (elf, land, 46), (hero, land, 49)] {
        s.cast("Test Silver Bell")
            .target_object(a)
            .target_object(b)
            .pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(P0).life, life);
    }
}

const ASH: &str = "Name:Test Ash Rite\nManaCost:B\nTypes:Instant\n\
    S:Mode$ AlternativeCost | ValidSA$ Spell.Self | EffectZone$ All | Cost$ 0 | Description$ Text.\n\
    A:SP$ DealDamage | Cost$ B Sac<1/Creature> | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";

// CR 601.2c, 601.2h–i (2026-11-06). Targeting the source triggers the first
// ability. Sacrificing it removes the second before the spell becomes cast.
#[test]
fn becomes_target_triggers_before_costs_and_heroic_after() {
    let beacon = watcher(HEROIC).replace("Oracle:Text.", "T:Mode$ BecomesTarget | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ 7\nOracle:Text.");
    let mut sc = scenario(&[&beacon, ASH]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.card(P0, Zone::Hand, "Test Ash Rite");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ash Rite").target_object(hero);
    assert_eq!(s.kind(), ChoiceKind::Sacrifice);
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::SpellCast { .. })), 0);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.count(|e| matches!(e, Event::Triggered { .. })), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 47);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}

// CR 118.9d, 601.2h–i, 616.1 (2026-11-06). An alternative cost, a sacrifice,
// and a choice of replacements. The cast survives a save in the middle of payment.
#[test]
fn a_cast_waits_for_cost_replacement_and_resumes_once() {
    let mut sc = scenario(&[&watcher(HEROIC), ASH]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    let phoenix = sc.card(P0, Zone::Battlefield, "Test Phoenix");
    sc.card(P0, Zone::Battlefield, "Test Exiler");
    sc.card(P0, Zone::Hand, "Test Ash Rite");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Ash Rite").target_object(hero);
    s.pick(
        "the phoenix",
        |_, o| matches!(o, engine_core::OptionDesc::Card { card } if *card == phoenix),
    );
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert!(s.st.player(P0).cast_this_turn.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::SpellCast { .. } | Event::Triggered { .. })),
        0
    );
    let mut loaded = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    for game in [&mut s, &mut loaded] {
        game.pick("exile instead", |_, o| matches!(o, engine_core::OptionDesc::Replacement {source, ..} if *source != phoenix));
        assert!(game.find(P0, Zone::Exile, "Test Phoenix").is_some());
        assert_eq!(game.st.player(P0).cast_this_turn.len(), 1);
        assert_eq!(
            game.count(|e| matches!(e, Event::SpellCast { alt: Some(_), .. })),
            1
        );
        assert_eq!(game.count(|e| matches!(e, Event::Triggered { .. })), 1);
        game.pass_all().pass_all();
        assert_eq!(game.st.player(P0).life, 43);
        assert_eq!(game.st.object(hero).damage_marked, 1);
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

// CR 601.2i, 704.5a, 800.4a (2026-11-06). A spell paid for with the last X life
// becomes cast. Its caster loses at the next priority check, before the trigger
// goes on the stack. The opponent's trigger still resolves without the spell.
#[test]
fn cast_after_life_payment_before_the_caster_leaves() {
    let beacon = watcher(
        "SpellCast | ValidActivatingPlayer$ Opponent | ValidCard$ Instant.OppCtrl | TargetsValid$ Card.Self",
    );
    let blood = "Name:Test Blood Rite\nManaCost:B\nTypes:Instant\n\
        A:SP$ DealDamage | Cost$ B PayLife<X> | ValidTgts$ Creature | NumDmg$ X | SpellDescription$ Text.\n\
        SVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[&beacon, blood], &[]),
        123,
    );
    for p in [P0, P1, PlayerId(2)] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.life(P0, 4);
    let hero = sc.card(P1, Zone::Battlefield, "Test Beacon");
    sc.card(P0, Zone::Battlefield, "Swamp");
    sc.card(P0, Zone::Hand, "Test Blood Rite");
    let mut s = Script::new(sc.build());
    s.cast("Test Blood Rite").x(4).target_object(hero).pay();
    let order: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::LifeChanged {
                player: P0,
                life: 0,
                ..
            } => Some("paid"),
            Event::SpellCast { .. } => Some("cast"),
            Event::Triggered { .. } => Some("triggered"),
            Event::PlayerLeftGame { player: P0 } => Some("left"),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["paid", "cast", "triggered", "left"]);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P1).life, 43);
    assert_eq!(s.st.object(hero).damage_marked, 0);
}

// CR 115.9b, 603.3a. Player filters are relative to the trigger's controller.
#[test]
fn any_player_or_only_an_opponent() {
    for (filter, expected) in [("Opponent", 42), ("Player", 45)] {
        let beacon = watcher(&format!("SpellCast | TargetsValid$ {filter}"));
        let mut sc = scenario(&[&beacon, SPARK]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &["Test Beacon", "Mountain", "Mountain"],
        );
        sc.cards(P0, Zone::Hand, &["Test Cinder"; 2]);
        let mut s = Script::new(sc.build());
        for player in [P0, P1] {
            s.cast("Test Cinder").target_player(player).pay().pass_all();
            if !s.st.stack.is_empty() {
                s.pass_all();
            }
        }
        assert_eq!(s.st.player(P0).life, expected);
    }
}

// CR 115.9c, 707.10. Copy the precise spell that caused the trigger, choose
// a new target for the copy, and resolve the original against the creature.
#[test]
fn may_pay_to_copy_the_spell_that_targets_only_this() {
    let mirror = watcher(&format!(
        "{HEROIC} | ValidCard$ Instant,Sorcery | IsSingleTarget$ True"
    ))
    .replace(
        "DB$ GainLife | LifeAmount$ 3",
        "AB$ CopySpellAbility | Cost$ 2 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:You may choose new targets for the copy.",
    );
    let mut sc = scenario(&[&mirror, SPARK]);
    let hero = sc.card(P0, Zone::Battlefield, "Test Beacon");
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 3]);
    sc.card(P0, Zone::Hand, "Test Cinder");
    let mut s = Script::new(sc.build());
    s.cast("Test Cinder").target_object(hero).pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == engine_core::OptionDesc::Accept)
        .pay();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    s.target_player(P1).pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    assert_eq!(s.st.player(P1).life, 39);
    assert_eq!(s.st.object(hero).damage_marked, 1);
}
