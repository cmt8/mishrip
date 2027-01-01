//! D-2291. See docs/rules-notes/d2291-play-outside-hand.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Ridge Drake";
const WATCH: &str = "Name:Test Ridge Drake\nManaCost:0\nTypes:Creature Drake\nPT:3/2\n\
S:Mode$ CantBeCast | ValidCard$ Card.Self | EffectZone$ All | Caster$ Player.Active | CheckSVar$ Turns | SVarCompare$ LE3 | Description$ Text.\n\
SVar:Turns:Count$YourTurns\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | CheckSVar$ Played | Execute$ Hit | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Any | NumDmg$ Strike\n\
SVar:Strike:Count$CardPower\n\
SVar:Played:Count$ThisTurnCast_Card.YouCtrl+!wasCastFromYourHand/Plus.Lands\n\
SVar:Lands:PlayerCountPropertyYou$LandsPlayed Card.!inRealZoneHand,Card.YouDontOwn\nOracle:Text.";
const MAP: &str = "Name:Test Ridge Map\nManaCost:1\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Land.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Instant.YouOwn | AffectedZone$ Graveyard | MayPlay$ True | Description$ Text.\nOracle:Text.";
const AIR: &str = "Name:Test Ridge Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Ridge Storm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COUNTER: &str = "Name:Test Ridge Denial\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const RETURN: &str = "Name:Test Ridge Call\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const LAND: &str = "Name:Test Ridge Ford\nManaCost:0\nTypes:Sorcery\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Land.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const CLONE: &str = "Name:Test Ridge Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | TargetType$ Spell | ValidTgts$ Instant,Sorcery | SpellDescription$ Text.\nOracle:Text.";
const SPEAKER: &str = "Name:Test Ridge Speaker\nManaCost:1\nTypes:Creature Elf\nPT:1/1\n\
A:AB$ Play | Cost$ T | TgtZone$ Graveyard | WithoutManaCost$ True | ValidTgts$ Elemental.YouCtrl | Optional$ True | SpellDescription$ Text.\nOracle:You may play target Elemental card from your graveyard without paying its mana cost.";
const PAIR: &str = "Name:Test Ridge Elemental\nManaCost:4\nTypes:Creature Elemental\nPT:4/3\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Ridge Coast\nManaCost:no cost\nTypes:Land\nOracle:";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                WATCH, MAP, AIR, KILL, COUNTER, RETURN, LAND, CLONE, SPEAKER, PAIR,
            ],
            &[],
        ),
        2291,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Battlefield, "Test Ridge Map");
    sc
}
fn go(s: &mut Script, step: Step, turn: u32) {
    for _ in 0..180 {
        if s.st.turn.turn_number == turn && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            other => panic!("unexpected {other:?}"),
        }
    }
    panic!("missed {step:?}");
}

#[test]
fn a_land_played_before_the_source_arrived_counts_from_the_graveyard() {
    for from in [Hand, Graveyard] {
        let mut sc = scene();
        let land = sc.card(A, from, "Island");
        let drake = sc.card(A, Graveyard, NAME);
        sc.card(A, Hand, "Test Ridge Call");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(drake)).join(" ");
        assert!(
            text.contains("first, second, or third turn")
                && text.contains("from anywhere other than your hand"),
            "{text}"
        );
        s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
        let json = save_json(&s.st);
        assert_eq!(json.contains("played_land_outside_hand"), from == Graveyard);
        let mut saved = Script::new(load_json(&json).unwrap());
        for game in [&mut s, &mut saved] {
            game.cast("Test Ridge Call").target_object(drake).pass_all();
            go(game, Step::End, 1);
            if from == Graveyard {
                game.target_player(B).pass_all();
            }
            assert_eq!(
                game.st.player(B).life,
                if from == Graveyard { 37 } else { 40 }
            );
            go(game, Step::End, 3);
            assert_eq!(game.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn catalog_only_watchers_do_not_change_legacy_saves() {
    let mut sc = scene();
    let land = sc.card(A, Graveyard, "Island");
    let mut s = Script::new(sc.build());
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land });
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    assert!(!save_json(&s.st).contains("played_land_outside_hand"));
}

#[test]
fn land_face_played_during_resolution_counts() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(A, Battlefield, "Test Ridge Speaker");
    let card = sc.card(A, Graveyard, "Test Ridge Elemental");
    let mut s = Script::new(sc.build());
    s.activate("Test Ridge Speaker")
        .target_object(card)
        .pay()
        .pass_all();
    s.pick("play land face", |_, o| {
        *o == OptionDesc::PlayLandFace { card, face: 1 }
    });
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
    go(&mut s, Step::End, 1);
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 37);
}

#[test]
fn putting_a_land_onto_the_battlefield_and_copying_a_spell_are_neither_qualifying_play() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    let land = sc.card(A, Graveyard, "Island");
    sc.card(A, Hand, "Test Ridge Ford");
    sc.card(A, Hand, "Test Ridge Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Ford").target_object(land);
    let spell = s.st.stack[0].id;
    s.cast("Test Ridge Echo")
        .target_object(spell)
        .pass_all()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert_eq!(s.st.player(A).lands_played_this_turn, 0);
    go(&mut s, Step::End, 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn countered_spell_counts_and_the_departed_source_uses_its_last_power() {
    let mut sc = scene();
    let creature = sc.card(A, Battlefield, NAME);
    sc.card(A, Graveyard, "Test Ridge Rain");
    sc.card(B, Hand, "Test Ridge Denial");
    sc.card(B, Hand, "Test Ridge Storm");
    let mut s = Script::new(sc.build());
    s.cast("Test Ridge Rain");
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Ridge Denial")
        .target_object(spell)
        .pass_all();
    assert_eq!(s.st.player(A).life, 40);
    go(&mut s, Step::End, 1);
    s.target_player(B)
        .pass()
        .cast("Test Ridge Storm")
        .target_object(creature)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.st.player(B).life, 37);
}

#[test]
fn reject_mismatched_hand_history_or_comparison() {
    assert!(forge_test_blockers(WATCH).is_empty());
    for (was, now) in [
        ("!wasCastFromYourHand", "!wasCastFromYourGraveyard"),
        ("LandsPlayed", "LandsEntered"),
        (",Card.YouDontOwn", ""),
        ("CheckSVar$ Played", "CheckSVar$ Played | SVarCompare$ GE2"),
        ("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers(&WATCH.replace(was, now)).is_empty(),
            "{now}"
        );
    }
}
