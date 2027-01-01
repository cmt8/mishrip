//! D-175. CR 500.2, 505.1, 601.2a,i, 707.10 (2026-11-06). Invented scripts.
//! See docs/rules-notes/d175-cast-zones.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const GIFT: &str = "Name:Test Cairn Gift\nManaCost:0\nTypes:Instant\nK:Flashback:0\n\
    A:SP$ GainLife | LifeAmount$ 2 | SubAbility$ DBMore | SpellDescription$ Text.\n\
    SVar:DBMore:DB$ GainLife | LifeAmount$ 3 | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard | ConditionCompare$ EQ1\nOracle:Text.";
const COPY: &str = "Name:Test Cairn Mirror\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Cairn Stop\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Cairn Price\nManaCost:0\nTypes:Instant\n\
    A:SP$ GainLife | LifeAmount$ 1 | SubAbility$ DBMore | SpellDescription$ Text.\n\
    SVar:DBMore:DB$ GainLife | LifeAmount$ 4 | ConditionPlayerTurn$ True | ConditionPhases$ Main1,Main2 | ConditionDefined$ Self | ConditionPresent$ Card.wasCast\nOracle:Text.";
const LOOP: &str = "Name:Test Cairn Loop\nManaCost:0\nTypes:Instant\nK:Rebound\n\
    A:SP$ GainLife | LifeAmount$ 1 | SubAbility$ DBMore | SpellDescription$ Text.\n\
    SVar:DBMore:DB$ GainLife | LifeAmount$ 4 | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromYourHand | ConditionCompare$ EQ1\nOracle:Text.";

fn watcher(valid: &str, other: &str) -> String {
    format!(
        "Name:Test Cairn Watcher\nManaCost:0\nTypes:Creature Human\nPT:2/3\n\
    T:Mode$ SpellCast | ValidCard$ {valid} | {other}Execute$ TrigGain | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:TrigGain:DB$ GainLife | LifeAmount$ 7\nOracle:Text."
    )
}
fn scenario(extra: &[&str]) -> Scenario {
    let mut cards = vec![GIFT, COPY, STOP, PRICE, LOOP];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        175,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 15);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}
fn hits(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Triggered{source,..} if *source==id))
}

#[test]
fn hand_or_graveyard_and_spell_copy_are_three_different_histories() {
    let watch = watcher(
        "Card.wasCastFromYourGraveyard",
        "ValidActivatingPlayer$ You | ",
    );
    let mut sc = scenario(&[&watch]);
    let src = sc.card(P0, Zone::Battlefield, "Test Cairn Watcher");
    sc.cards(P0, Zone::Hand, &["Test Cairn Gift", "Test Cairn Mirror"]);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(src)).join(" ");
    assert!(words.contains("a spell from your graveyard"), "{words}");
    s.cast("Test Cairn Gift").pay().pass_all();
    assert_eq!(hits(&s, src), 0);
    assert_eq!(s.st.player(P0).life, 42);
    s.cast_with("Test Cairn Gift").pay();
    assert_eq!(hits(&s, src), 1);
    let original = s.st.stack[0].id;
    s.cast("Test Cairn Mirror")
        .target_object(original)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(hits(&s, src), 1);
    assert_eq!(s.st.player(P0).life, 44);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 56);
}

#[test]
fn a_graveyard_can_belong_to_an_opponent() {
    for (property, expected) in [
        ("Card.wasCastFromGraveyard", 1),
        ("Card.wasCastFromYourGraveyard", 0),
    ] {
        let watch = watcher(property, "");
        let mut sc = scenario(&[&watch]);
        sc.turn(P1, Step::PrecombatMain);
        let src = sc.card(P0, Zone::Battlefield, "Test Cairn Watcher");
        sc.card(P1, Zone::Graveyard, "Test Cairn Gift");
        let mut s = Script::new(sc.build());
        s.cast_with("Test Cairn Gift").pay();
        assert_eq!(hits(&s, src), expected);
        if expected == 1 {
            assert_eq!(s.st.stack[1].facts.player, Some(P1));
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 40 + 7 * expected as i32);
        assert_eq!(s.st.player(P1).life, 45);
    }
}

#[test]
fn the_second_qualifying_cast_counts_a_countered_spell_but_not_other_casts() {
    let watch = watcher(
        "Instant.wasCastFromYourGraveyard,Sorcery.wasCastFromYourGraveyard",
        "ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ2 | ",
    );
    let mut sc = scenario(&[&watch]);
    let src = sc.card(P0, Zone::Battlefield, "Test Cairn Watcher");
    sc.cards(P0, Zone::Graveyard, &["Test Cairn Gift"; 2]);
    sc.card(P0, Zone::Hand, "Test Cairn Stop");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Cairn Gift").pay();
    let original = s.st.stack[0].id;
    s.cast("Test Cairn Stop")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, src), 0);
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast_with("Test Cairn Gift").pay();
        assert_eq!(hits(g, src), 1);
        assert_eq!(g.st.stack[1].facts.amount, 1);
        g.pass_all().pass_all();
        assert_eq!(g.st.player(P0).life, 52);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn addendum_needs_a_real_cast_in_either_of_that_players_main_phases() {
    for (active, step, bonus) in [
        (P0, Step::PrecombatMain, 4),
        (P0, Step::PostcombatMain, 4),
        (P0, Step::BeginningOfCombat, 0),
        (P0, Step::End, 0),
        (P1, Step::PrecombatMain, 0),
    ] {
        let mut sc = scenario(&[]);
        sc.turn(active, step);
        let id = sc.card(P0, Zone::Hand, "Test Cairn Price");
        sc.card(P0, Zone::Hand, "Test Cairn Mirror");
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(id)).join(" ");
        assert!(
            words.contains("cast this spell during your main phase"),
            "{words}"
        );
        if active == P1 {
            s.pass();
        }
        s.cast("Test Cairn Price").pay();
        let original = s.st.stack[0].id;
        s.cast("Test Cairn Mirror")
            .target_object(original)
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(P0).life, 41);
        s.pass_all();
        assert_eq!(s.st.player(P0).life, 42 + bonus);
    }
}

fn take_rebound(s: &mut Script) {
    let card = s.st.delayed[0].objects[0];
    for _ in 0..120 {
        match s.kind() {
            ChoiceKind::PlayNow { .. } => break,
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    assert_eq!(s.options(), [OptionDesc::Card { card }]);
    s.respond(Response::Pick(vec![0]));
}

#[test]
fn rebound_is_cast_from_exile_and_only_the_first_cast_is_from_hand() {
    for valid in ["Card.!wasCastFromYourHand", "Card.wasCastFromExile"] {
        let watch = watcher(valid, "ValidActivatingPlayer$ You | ");
        let mut sc = scenario(&[&watch]);
        let src = sc.card(P0, Zone::Battlefield, "Test Cairn Watcher");
        sc.card(P0, Zone::Hand, "Test Cairn Loop");
        let mut s = Script::new(sc.build());
        s.cast("Test Cairn Loop").pay().pass_all();
        assert_eq!(s.st.player(P0).life, 45);
        assert_eq!(hits(&s, src), 0);
        take_rebound(&mut s);
        assert_eq!(hits(&s, src), 1);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(P0).life, 53);
    }
}

#[test]
fn heroic_checks_the_zone_and_the_target_on_the_same_cast() {
    let watch = watcher(
        "Instant.wasCastFromYourGraveyardByYou",
        "ValidActivatingPlayer$ You | TargetsValid$ Card.Self | ",
    );
    let card = "Name:Test Cairn Dust\nManaCost:0\nTypes:Instant\nK:Flashback:0\n\
        A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scenario(&[&watch, card]);
    let src = sc.card(P0, Zone::Battlefield, "Test Cairn Watcher");
    let other = sc.card(P1, Zone::Battlefield, "Test Cairn Watcher");
    sc.cards(P0, Zone::Hand, &["Test Cairn Dust"; 2]);
    let mut s = Script::new(sc.build());
    s.cast("Test Cairn Dust")
        .target_object(src)
        .pay()
        .pass_all();
    s.cast_with("Test Cairn Dust")
        .target_object(other)
        .pay()
        .pass_all();
    assert_eq!(hits(&s, src), 0);
    assert_eq!(hits(&s, other), 0);
    s.cast("Test Cairn Dust")
        .target_object(other)
        .pay()
        .pass_all();
    s.cast_with("Test Cairn Dust").target_object(src).pay();
    assert_eq!(hits(&s, src), 1);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 47);
}

#[test]
fn unsupported_test_combinations_remain_blocked() {
    let good = watcher("Card.wasCastFromYourGraveyard", "");
    assert!(forge_test_blockers(&good).is_empty());
    // D-386: the caster's own graveyard is now supported.
    let theirs = watcher("Card.wasCastFromTheirGraveyard", "");
    assert!(forge_test_blockers(&theirs).is_empty());
    for bad in [
        good.replace("SpellCast","SpellCastOrCopy"),
        good.replace("YourGraveyard","TheirExile"),
        good.replace("YourGraveyard","Battlefield"),
        good.replace("YourGraveyard","Graveyard+Blue"),
        good.replace("YourGraveyard","YourGraveyard,Instant"),
        good.replace("YourGraveyard","YourGraveyard,Instant.wasCastFromYourHand"),
        STOP_CAST.replace("wasCastFromGraveyard","wasCastFromBattlefield"),
        STOP_CAST.replace("wasCastFromGraveyard","wasCastFromGraveyard+Blue"),
        PRISM.replace("YouCtrl+!wasCast", "YouCtrl+!wasCastByYou"),
        PRICE.replace("Main1,Main2","Main1"),
        PRICE.replace("ConditionPlayerTurn$ True","ConditionPlayerTurn$ False"),
        PRICE.replace("Card.wasCast","Card.wasCastFromYourHand"),
        GIFT.replace("EQ1","GE2"),
        GIFT.replace("ConditionDefined$ Self","ConditionDefined$ Targeted"),
        "Name:Test Cairn Stone\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromGraveyard | SpellDescription$ Text.\nOracle:Text.".into()
    ]{
        assert!(!forge_test_blockers(&bad).is_empty(),"accepted {bad}");
    }
}

const STOP_CAST: &str = "Name:Test Cairn Counter\nManaCost:0\nTypes:Instant\n\
    A:SP$ Counter | ValidTgts$ Card.wasCastFromGraveyard | TargetType$ Spell | SubAbility$ DBGain | SpellDescription$ Text.\n\
    SVar:DBGain:DB$ GainLife | LifeAmount$ 8\nOracle:Text.";
const PRISM: &str = "Name:Test Cairn Prism\nManaCost:0\nTypes:Artifact\n\
    A:AB$ CopySpellAbility | Cost$ T | ValidTgts$ Card.YouCtrl+!wasCast | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target spell you control. You may choose new targets.";

#[test]
fn casting_zone_is_checked_on_the_spell_target_and_the_target_must_remain_legal() {
    for remove in [false, true] {
        let mut sc = scenario(&[STOP_CAST]);
        let counter = sc.card(P0, Zone::Hand, "Test Cairn Counter");
        sc.cards(P0, Zone::Hand, &["Test Cairn Gift", "Test Cairn Stop"]);
        let mut s = Script::new(sc.build());
        let words = card_model::describe::rules_text(s.st.card_def(counter)).join(" ");
        assert!(
            words.contains("target spell that was cast from a graveyard"),
            "{words}"
        );
        s.cast("Test Cairn Gift").pay();
        assert!(!s.can_cast("Test Cairn Counter"));
        s.pass_all();
        s.cast_with("Test Cairn Gift").pay();
        let id = s.st.stack[0].id;
        s.cast("Test Cairn Counter").target_object(id).pay();
        if remove {
            s.cast("Test Cairn Stop").target_object(id).pay().pass_all();
        }
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.player(P0).life, if remove { 42 } else { 50 });
    }
}

#[test]
fn a_spell_copy_you_control_was_never_cast() {
    let mut sc = scenario(&[PRISM]);
    let own = sc.card(P0, Zone::Battlefield, "Test Cairn Prism");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Cairn Prism");
    sc.cards(P0, Zone::Hand, &["Test Cairn Gift", "Test Cairn Mirror"]);
    let mut s = Script::new(sc.build());
    let words = card_model::describe::rules_text(s.st.card_def(own)).join(" ");
    assert!(
        words.contains("target spell you control that wasn't cast"),
        "{words}"
    );
    let can_copy = |s: &Script, id| {
        s.has(|_, o| matches!(o, OptionDesc::ActivateAbility {source,..}if *source==id))
    };
    s.cast("Test Cairn Gift").pay();
    assert!(!can_copy(&s, own));
    let id = s.st.stack[0].id;
    s.cast("Test Cairn Mirror")
        .target_object(id)
        .pay()
        .pass_all();
    let copy = s.st.stack[1].id;
    assert!(can_copy(&s, own));
    s.activate("Test Cairn Prism").target_object(copy).pay();
    s.pass();
    assert!(!can_copy(&s, theirs));
    s.pass();
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all().pass_all().pass_all();
    assert_eq!(s.st.player(P0).life, 46);
}

#[test]
fn a_token_made_only_on_a_hand_cast_can_trigger_on_the_rebound_cast() {
    let spell = "Name:Test Cairn Plume\nManaCost:0\nTypes:Instant\nK:Rebound\n\
        A:SP$ GainLife | LifeAmount$ 2 | SubAbility$ DBBird | SpellDescription$ Text.\n\
        SVar:DBBird:DB$ Token | TokenScript$ r_1_1_test_bird | ConditionDefined$ Self | ConditionPresent$ Card.wasCastFromYourHand\n\
        Oracle:Create a token with \"Whenever you cast an instant spell, this token deals 2 damage to each opponent.\"";
    let bird = "Name:Test Bird Token\nManaCost:no cost\nColors:red\nTypes:Creature Bird\nPT:1/1\n\
        T:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigHit | TriggerDescription$ Text.\n\
        SVar:TrigHit:DB$ DealDamage | Defined$ Player.Opponent | NumDmg$ 2\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[spell], &[("r_1_1_test_bird", bird)]),
        175,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.card(P0, Zone::Hand, "Test Cairn Plume");
    let mut s = Script::new(sc.build());
    s.cast("Test Cairn Plume").pay().pass_all();
    assert_eq!(s.st.zones.battlefield.len(), 1);
    assert_eq!(s.st.player(P1).life, 40);
    take_rebound(&mut s);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(P1).life, 38);
    assert_eq!(s.st.zones.battlefield.len(), 1);
    assert_eq!(s.st.player(P0).life, 44);
}
