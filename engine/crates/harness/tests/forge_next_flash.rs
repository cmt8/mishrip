//! D-1696. See docs/rules-notes/d1696-next-flash.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const HORN: &str = "Name:Test Night Horn\nManaCost:0\nTypes:Artifact\n\
    K:ETBReplacement:Other:Pick\nSVar:Pick:DB$ ChooseType | Type$ Creature | SpellDescription$ Text.\n\
    A:AB$ Effect | Cost$ T | StaticAbilities$ Call | ForgetOnCast$ Card.ChosenType+YouCtrl | SpellDescription$ Text.\n\
    SVar:Call:Mode$ CastWithFlash | ValidCard$ Card.ChosenType | ValidSA$ Spell | Caster$ You\n\
    Oracle:Choose a creature type. Call a spell of the chosen type.";
const INSIGHT: &str = "Name:Test Glimpse\nManaCost:0\nTypes:Instant\n\
    A:SP$ Effect | StaticAbilities$ Open | ForgetOnCast$ Sorcery.YouCtrl | SubAbility$ Study | SpellDescription$ Text.\n\
    SVar:Open:Mode$ CastWithFlash | ValidCard$ Sorcery | ValidSA$ Spell | Caster$ You\n\
    SVar:Study:DB$ Draw | NumCards$ 1\nOracle:Text.";
const BREAK: &str = "Name:Test Hush\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Quiet Wave\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test River Wave\nManaCost:0\nTypes:Kindred Sorcery Otter\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SEA: &str = "Name:Test Deep Sea\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const OTTER: &str = "Name:Test Deep Diver\nManaCost:0\nTypes:Creature Otter\nPT:3/1\nOracle:";
const FOX: &str = "Name:Test Lurker\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";

fn game(step: Step) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[HORN, INSIGHT, BREAK, STOP, WAVE, SEA, OTTER, FOX], &[]),
        1696,
    );
    sc.turn(A, step);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test Night Horn",
            "Test Hush",
            "Test Glimpse",
            "Test River Wave",
            "Test Deep Sea",
            "Test Deep Diver",
            "Test Lurker",
        ],
    );
    if step != Step::End {
        sc.card(A, Hand, "Test Deep Sea");
    }
    sc.cards(
        B,
        Hand,
        &["Test Quiet Wave", "Test Deep Sea", "Test Deep Diver"],
    );
    Script::new(sc.build())
}

fn activate(s: &mut Script) {
    s.cast("Test Night Horn").pay().pass_all();
    s.pick(
        "Otter",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()=="Otter"),
    );
    let id = s.find(A, Battlefield, "Test Night Horn").unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("spell of the chosen type") && text.contains("as though it had flash"),
        "{text}"
    );
    s.activate("Test Night Horn").pay();
}

#[test]
fn cr_607_2d_a_linked_choice_survives_source_removal_and_covers_kindred() {
    let mut s = game(Step::PrecombatMain);
    activate(&mut s);
    s.cast("Test Hush")
        .target("Test Night Horn")
        .pay()
        .pass_all();
    assert!(!s.can_cast("Test Deep Diver"));
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut copy] {
        game.pass_all().pass_all();
        assert_eq!(game.st.turn.step, Step::BeginningOfCombat);
        let view = player_view(&game.st, B);
        assert_eq!(view.players[0].next_flash[0].name(), "Otter");
        assert!(game.can_cast("Test Deep Diver"));
        assert!(game.can_cast("Test River Wave"));
        assert!(!game.can_cast("Test Lurker"));
        assert!(!game.can_cast("Test Deep Sea"));
        game.cast("Test River Wave").pay();
        assert!(!game.can_cast("Test Deep Diver"));
        assert!(game.st.player(A).next_flash.is_empty());
        let spell = game.st.stack.last().unwrap().id;
        assert!(!chars(&game.st, spell).has(Keyword::Flash));
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}

#[test]
fn cr_601_2i_the_cast_counts_even_if_countered_and_an_unrelated_cast_does_not() {
    let mut s = game(Step::PrecombatMain);
    activate(&mut s);
    s.pass_all()
        .pass_all()
        .cast("Test Glimpse")
        .pay()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.player(A).next_flash.len(), 2);
    s.cast("Test Deep Sea").pay().pass();
    assert!(!s.can_cast("Test Deep Diver"));
    s.cast("Test Quiet Wave")
        .target("Test Deep Sea")
        .pay()
        .pass_all();
    assert!(!s.can_cast("Test Deep Sea"));
    assert_eq!(s.st.player(A).next_flash.len(), 1);
    assert!(s.can_cast("Test River Wave"));
    s.cast("Test Deep Diver").pay();
    assert!(!s.can_cast("Test River Wave"));
}

#[test]
fn cr_609_4_a_normal_timing_cast_uses_every_matching_permission() {
    let mut s = game(Step::PrecombatMain);
    activate(&mut s);
    s.pass_all().cast("Test Glimpse").pay().pass_all();
    assert_eq!(s.st.player(A).next_flash.len(), 2);
    s.cast("Test River Wave").pay();
    assert!(s.st.player(A).next_flash.is_empty());
    assert!(!s.can_cast("Test Deep Diver") && !s.can_cast("Test Deep Sea"));
}

#[test]
fn cr_611_2a_unspent_permission_ends_at_cleanup() {
    let mut s = game(Step::End);
    assert!(!s.can_cast("Test River Wave"));
    s.cast("Test Glimpse").pay().pass_all();
    assert!(s.can_cast("Test Deep Sea"));
    for _ in 0..20 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, B);
    assert!(s.st.player(A).next_flash.is_empty());
    assert!(!s.can_cast("Test Deep Sea"));
}

#[test]
fn reject_wrong_consumer_grant_duration_or_unlinked_type() {
    for bad in [
        INSIGHT.replace("Sorcery.YouCtrl", "Creature.YouCtrl"),
        INSIGHT.replace("ValidSA$ Spell", "ValidSA$ Ability"),
        INSIGHT.replace("Caster$ You", "Caster$ Opponent"),
        INSIGHT.replace("Caster$ You", "Caster$ You | CheckSVar$ Wrong"),
        INSIGHT.replace(
            "StaticAbilities$ Open",
            "Duration$ Permanent | StaticAbilities$ Open",
        ),
        HORN.replace("Card.ChosenType+YouCtrl", "Card.ChosenType+OppCtrl"),
        HORN.replace("K:ETBReplacement:Other:Pick\n", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
