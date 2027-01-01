//! D-768. See docs/rules-notes/d768-combat-history.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Response,
    actions::{GameAction, execute},
    events::DamageTarget,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OWL: &str = "Name:Test Ember Owl\nManaCost:3\nTypes:Creature Bird\nPT:2/2\n\
A:AB$ DestroyAll | Cost$ X | ValidCards$ Permanent.nonLand+cmcEQX+ControlledBy Player.wasDealtCombatDamageThisTurnBySource | ActivationLimit$ 1 | Hidden$ True | SpellDescription$ Text.\n\
SVar:X:Count$xPaid\nOracle:Text.";
const DUST: &str = "Name:Test Ember Dust\nManaCost:1\nTypes:Artifact\nOracle:";
const RING: &str =
    "Name:Test Ember Ring\nManaCost:1\nTypes:Artifact\nK:Indestructible\nOracle:Indestructible";
const STONE: &str = "Name:Test Ember Stone\nManaCost:0\nTypes:Artifact\nOracle:";
const BACK: &str = "Name:Test Ember Mist\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Return target creature to its owner's hand.";
fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[OWL, DUST, RING, STONE, BACK], &[]),
        768,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    let owl = sc.card(A, Battlefield, "Test Ember Owl");
    (sc, owl)
}
fn until(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..150 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            other => panic!("unexpected {other:?}"),
        };
    }
    panic!("unreached {step:?}");
}
#[test]
fn hit_only_one_player_then_remove_the_source_before_resolution() {
    let (mut sc, owl) = scene();
    let yours = sc.card(A, Battlefield, "Test Ember Dust");
    let his = sc.card(B, Battlefield, "Test Ember Dust");
    let hers = sc.card(C, Battlefield, "Test Ember Dust");
    let stone = sc.card(B, Battlefield, "Test Ember Stone");
    let ring = sc.card(B, Battlefield, "Test Ember Ring");
    sc.card(A, Hand, "Test Ember Mist");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(owl)).join(" ");
    assert!(
        text.contains("whose controller was dealt combat damage") && text.contains("mana value"),
        "{text}"
    );
    while s.kind() == ChoiceKind::Priority {
        s.pass();
    }
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==owl),
    );
    until(&mut s, A, Step::PostcombatMain);
    assert_eq!(s.st.player(B).life, 38);
    s.activate("Test Ember Owl").x(1).pay();
    s.cast("Test Ember Mist").target_object(owl).pass_all();
    assert!(!s.st.still_there(owl));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(!g.st.still_there(his));
        for card in [yours, hers, stone, ring] {
            assert!(g.st.still_there(card));
        }
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[mark..], saved.events);
}
fn hit(st: &mut GameState, source: ObjectId, player: PlayerId, combat: bool, amount: u32) {
    execute(
        st,
        GameAction::Damage {
            source,
            target: DamageTarget::Player(player),
            amount,
            combat,
            deathtouch: false,
            infect: false,
            wither: false,
        },
    );
}
#[test]
fn combat_history_is_per_source_and_per_turn() {
    for count in 0..=2 {
        let (mut sc, owl) = scene();
        let land = sc.card(B, Battlefield, "Forest");
        let first = sc.card(B, Battlefield, "Test Ember Stone");
        let second = sc.card(C, Battlefield, "Test Ember Stone");
        let mut st = sc.build();
        hit(&mut st, owl, B, false, 1);
        hit(&mut st, owl, C, true, 0);
        hit(&mut st, land, C, true, 1);
        for &p in [B, C].iter().take(count) {
            hit(&mut st, owl, p, true, 1);
            hit(&mut st, owl, p, true, 1);
        }
        assert_eq!(
            st.object(owl)
                .damage_history
                .as_ref()
                .unwrap()
                .combat_players_this_turn
                .len(),
            count
        );
        let mut s = Script::new(st);
        s.activate("Test Ember Owl").x(0).pass_all();
        assert_eq!(s.st.still_there(first), count == 0);
        assert_eq!(s.st.still_there(second), count < 2);
        assert!(s.st.still_there(land));
        assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility {source,..} if *source==owl)));
        until(&mut s, B, Step::Upkeep);
        assert!(
            s.st.object(owl)
                .damage_history
                .as_ref()
                .unwrap()
                .combat_players_this_turn
                .is_empty()
        );
    }
}
#[test]
fn reject_other_damage_sources_and_mixed_branches() {
    for t in [
        OWL.replace("BySource", "ByTarget"),
        OWL.replace("CombatDamage", "Damage"),
        OWL.replace("Permanent.nonLand", "Artifact,Creature.nonLand"),
    ] {
        assert!(!forge_test_blockers(&t).is_empty(), "{t}");
    }
}
#[test]
fn public_combat_history_survives_a_loss_until_the_turn_changes() {
    let (mut sc, owl) = scene();
    sc.life(B, 1);
    let mut s = Script::new(sc.build());
    while s.kind() == ChoiceKind::Priority {
        s.pass();
    }
    s.pick(
        "attack",
        |_, o| matches!(o,OptionDesc::Attack{attacker,defender:B} if *attacker==owl),
    );
    until(&mut s, A, Step::PostcombatMain);
    assert!(s.st.player(B).has_lost && s.st.player(B).took_combat_damage_this_turn);
    assert!(engine_core::player_view(&s.st, C).players[B.index()].took_combat_damage_this_turn);
    assert!(!s.st.player(C).took_combat_damage_this_turn);
    until(&mut s, C, Step::Upkeep);
    assert!(!s.st.player(B).took_combat_damage_this_turn);
}

// D-1354. Combat damage by a creature type, whoever controlled it.
const MASK: &str = "Name:Test Ember Mask\nManaCost:0\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ Main | PhaseCount$ 2 | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Seen | Execute$ Pay | TriggerDescription$ Text.\n\
SVar:Seen:PlayerCountDefinedRegistered$HasPropertywasDealtCombatDamageThisTurnBy Bird GE1\n\
SVar:Pay:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const HAWK: &str = "Name:Test Ember Hawk\nManaCost:0\nTypes:Creature Bird Soldier\nPT:2/2\nOracle:";
const MIMIC: &str = "Name:Test Ember Mimic\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const WOLF: &str = "Name:Test Ember Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/3\nOracle:";
fn typed() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[MASK, HAWK, MIMIC, WOLF, BACK], &[]),
        1354,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Ember Mask");
    sc
}
#[test]
fn cr_608_2i_use_the_types_at_the_hit_even_when_both_the_source_and_player_are_gone() {
    for name in ["Test Ember Hawk", "Test Ember Mimic"] {
        let mut sc = typed();
        let source = sc.card(A, Battlefield, name);
        sc.card(A, Hand, "Test Ember Mist");
        sc.life(B, 1);
        let mut s = Script::new(sc.build());
        let text =
            rules_text(s.st.card_def(s.find(A, Battlefield, "Test Ember Mask").unwrap())).join(" ");
        assert!(
            text.contains("if a player was dealt combat damage by a Bird this turn"),
            "{text}"
        );
        s.pass_all().pass_all().pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker: source,
                defender: B,
            }
        });
        until(&mut s, A, Step::EndOfCombat);
        assert!(s.st.player(B).has_lost);
        s.cast("Test Ember Mist").target_object(source).pass_all();
        assert!(!s.st.still_there(source));
        let types = engine_core::player_view(&s.st, C).combat_damage_types_this_turn;
        for kind in ["Bird", "Soldier", "Dragon"] {
            assert_eq!(
                types.contains(card_model::CreatureType::named(kind).unwrap()),
                kind != "Dragon" || name == "Test Ember Mimic"
            );
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            until(g, A, Step::PostcombatMain);
            assert_eq!(g.st.stack.len(), 1);
            g.pass_all();
            assert_eq!(g.st.player(A).life, 42);
            until(g, C, Step::Upkeep);
            assert!(g.st.combat_damage_types_this_turn.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn only_matching_positive_combat_damage_to_any_player_counts() {
    for register in [false, true] {
        let mut sc = typed();
        let hawk = sc.card(B, Battlefield, "Test Ember Hawk");
        let wolf = sc.card(B, Battlefield, "Test Ember Wolf");
        let mut st = sc.build();
        hit(&mut st, hawk, A, false, 2);
        hit(&mut st, hawk, C, true, 0);
        hit(&mut st, wolf, C, true, 2);
        execute(
            &mut st,
            GameAction::Damage {
                source: hawk,
                target: DamageTarget::Object(wolf),
                amount: 1,
                combat: true,
                deathtouch: false,
                infect: false,
                wither: false,
            },
        );
        if register {
            hit(&mut st, hawk, A, true, 1);
        }
        let mut s = Script::new(st);
        until(&mut s, A, Step::PostcombatMain);
        assert_eq!(s.st.stack.len(), usize::from(register));
    }
}
#[test]
fn other_player_sets_thresholds_and_unknown_creature_types_stay_blocked() {
    for (old, new) in [
        ("Bird GE1", "Bird GE2"),
        ("Bird GE1", "NotAType GE1"),
        ("DefinedRegistered", "RegisteredOpponents"),
        ("CheckSVar$ Seen", "CheckSVar$ Seen | SVarCompare$ GE2"),
    ] {
        let bad = MASK.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1309. Registered opponents include players lost after the hit.
const CUP: &str = "Name:Test Ember Cup\nManaCost:3\nTypes:Artifact\n\
A:AB$ Mana | Cost$ T | Produced$ Any | SpellDescription$ Text.\n\
A:AB$ Draw | Cost$ T Sac<1/CARDNAME> | NumCards$ 2 | CheckSVar$ Hit | SpellDescription$ Text.\n\
SVar:Hit:PlayerCountRegisteredOpponents$HasPropertywasDealtCombatDamageThisTurnBy Creature.Legendary GE1\nOracle:Text.";
const LION: &str = "Name:Test Ember Lion\nManaCost:1\nTypes:Legendary Creature\nPT:2/2\nOracle:";
fn cup_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CUP, LION, MIMIC, BACK], &[]),
        1309,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, "Test Ember Cup");
    sc
}
fn enabled(s: &Script) -> bool {
    s.has(|st,o| matches!(o,OptionDesc::ActivateAbility{source,..} if st.name(*source)=="Test Ember Cup"))
}
#[test]
fn legendary_hit_tracks_the_recipient_regardless_of_who_controlled_the_attacker() {
    for register in [true, false] {
        let mut sc = cup_scene();
        let lion = sc.card(B, Battlefield, "Test Ember Lion");
        let mimic = sc.card(C, Battlefield, "Test Ember Mimic");
        let mut st = sc.build();
        hit(&mut st, lion, C, true, 0);
        hit(&mut st, lion, A, true, 1);
        hit(&mut st, lion, C, false, 1);
        if register {
            hit(&mut st, lion, C, true, 1);
        }
        hit(&mut st, mimic, B, true, 1);
        let mut s = Script::new(st);
        assert_eq!(enabled(&s), register);
        let history = engine_core::player_view(&s.st, B).combat_damage_types_this_turn;
        assert!(history.legendary_hit_opponent(B));
        assert_eq!(history.legendary_hit_opponent(A), register);
        if register {
            s.activate("Test Ember Cup").pass_all();
            assert!(s.find(A, Graveyard, "Test Ember Cup").is_some());
            assert_eq!(s.st.zones.hands[A.index()].len(), 2);
        }
    }
}
#[test]
fn losing_opponent_and_departed_attacker_still_unlock_the_activation_until_cleanup() {
    let mut sc = cup_scene();
    let lion = sc.card(A, Battlefield, "Test Ember Lion");
    sc.card(A, Hand, "Test Ember Mist");
    sc.life(B, 1);
    let mut s = Script::new(sc.build());
    assert!(!enabled(&s));
    s.pass_all().pass_all().pick("attack", |_, o| {
        *o == OptionDesc::Attack {
            attacker: lion,
            defender: B,
        }
    });
    until(&mut s, A, Step::EndOfCombat);
    assert!(s.st.player(B).has_lost);
    s.cast("Test Ember Mist").target_object(lion).pass_all();
    assert!(!s.st.still_there(lion));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        assert!(enabled(g));
        until(g, C, Step::Upkeep);
        assert!(!g.st.combat_damage_types_this_turn.legendary_hit_opponent(A));
    }
    assert_eq!(save_json(&s.st), save_json(&copy.st));
}
#[test]
fn reject_different_filters_player_sets_and_thresholds() {
    for (a, b) in [
        ("Creature.Legendary", "Creature"),
        ("RegisteredOpponents", "Registered"),
        ("GE1", "GE2"),
        ("CheckSVar$ Hit", "CheckSVar$ Hit | SVarCompare$ EQ0"),
        ("CheckSVar$ Hit", "CheckSVar$ Hit | IsPresent$ Elf.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&CUP.replace(a, b)).is_empty(), "{b}");
    }
}
