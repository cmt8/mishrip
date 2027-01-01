//! D-395. See docs/rules-notes/d395-controlled.md.
use card_model::{CardType, Color, CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Softening Mist";
const SPELL: &str = "Name:Test Softening Mist\nManaCost:0\nTypes:Instant\nA:SP$ AnimateAll | ValidTgts$ Player | ValidCards$ Creature | Power$ 0 | Toughness$ 2 | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const HOST: &str = "Name:Test Cliff Bird\nManaCost:0\nTypes:Creature Bird\nPT:3/4\nK:Flying\nK:Hexproof\nOracle:Text.";
const LATE: &str =
    "Name:Test Cliff Beetle\nManaCost:0\nTypes:Creature Insect\nPT:2/3\nK:Flash\nOracle:Flash";
const TAKE: &str = "Name:Test Appropriation\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(spell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[spell, HOST, LATE, TAKE], &[]),
        395,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    sc
}
#[test]
fn cr_115_10_target_only_the_player_even_with_no_matching_permanents() {
    let mut sc = scene(SPELL);
    sc.card(C, Battlefield, "Test Cliff Bird");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 3);
    for p in [A, B, C] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Player(p)
        }));
    }
    s.target_player(B).pay().pass_all();
    assert!(s.st.stack.is_empty());
}
#[test]
fn cr_613_4c_only_the_selected_players_creatures_lose_abilities_and_keep_counter_bonuses() {
    let mut sc = scene(&SPELL.replace("Types:Instant", "Types:Instant\nK:Split second"));
    let mine = sc.card(A, Battlefield, "Test Cliff Bird");
    let theirs = sc.card(B, Battlefield, "Test Cliff Bird");
    let other = sc.card(C, Battlefield, "Test Cliff Bird");
    sc.counters(theirs, CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pay();
    let words = rules_text(s.st.card_def(s.st.stack[0].id)).join(" ");
    assert!(words.contains("target player controls"), "{words}");
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut restored] {
        game.pass_all();
        let hit = chars(&game.st, theirs);
        assert_eq!((hit.power, hit.toughness), (Some(1), Some(3)));
        assert!(!hit.has(Keyword::Hexproof));
        assert!(!hit.has(Keyword::Flying));
        for id in [mine, other] {
            assert_eq!(chars(&game.st, id).power, Some(3));
            assert!(chars(&game.st, id).has(Keyword::Hexproof));
        }
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_611_2c_use_control_at_resolution_then_keep_that_set() {
    for before in [true, false] {
        let mut sc = scene(SPELL);
        let id = sc.card(B, Battlefield, "Test Cliff Beetle");
        sc.card(A, Hand, "Test Appropriation");
        let mut s = Script::new(sc.build());
        s.cast(NAME).target_player(B).pay();
        if !before {
            s.pass_all();
        }
        s.cast("Test Appropriation")
            .target_object(id)
            .pay()
            .pass_all();
        if before {
            s.pass_all();
        }
        let c = chars(&s.st, id);
        assert_eq!(c.controller, A);
        assert_eq!(c.power, Some(if before { 2 } else { 0 }));
    }
}
#[test]
fn cr_205_1a_type_color_and_ability_changes_expire_at_cleanup() {
    let frog=SPELL.replace("Power$ 0","Power$ 1").replace("Toughness$ 2","Toughness$ 1 | Colors$ Blue | OverwriteColors$ True | Types$ Frog | RemoveCreatureTypes$ True");
    let mut sc = scene(&frog);
    let id = sc.card(B, Battlefield, "Test Cliff Bird");
    sc.card(B, Hand, "Test Cliff Beetle");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pay();
    assert!(
        rules_text(s.st.card_def(s.st.stack[0].id))
            .join(" ")
            .contains("Frogs")
    );
    s.pass_all();
    let c = chars(&s.st, id);
    assert_eq!(c.colors, [Color::Blue]);
    assert_eq!(c.subtypes, ["Frog"]);
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    s.pass().cast("Test Cliff Beetle").pay().pass_all();
    let late = s.find(B, Battlefield, "Test Cliff Beetle").unwrap();
    assert!(chars(&s.st, late).has(Keyword::Flash));
    for _ in 0..100 {
        if s.st.turn.active == B {
            break;
        }
        if s.kind() == ChoiceKind::DeclareAttackers {
            s.respond(engine_core::Response::Pick(vec![]));
        } else {
            s.pass();
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(chars(&s.st, id).has(Keyword::Hexproof));
    assert_eq!(chars(&s.st, id).subtypes, ["Bird"]);
}
#[test]
fn colorless_land_may_become_a_creature_for_one_player() {
    let spell = SPELL
        .replace("ValidCards$ Creature", "ValidCards$ Land")
        .replace("Power$ 0", "Types$ Creature | Power$ 3")
        .replace(" | RemoveAllAbilities$ True", "");
    let mut sc = scene(&spell);
    let mine = sc.card(A, Battlefield, "Forest");
    let theirs = sc.card(B, Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast(NAME).target_player(B).pay().pass_all();
    assert!(!chars(&s.st, mine).is(CardType::Creature));
    let c = chars(&s.st, theirs);
    assert!(c.is(CardType::Land) && c.is(CardType::Creature));
    assert_eq!(c.power, Some(3));
}
#[test]
fn a_player_target_can_be_limited_to_opponents_for_a_modifier() {
    let spell = SPELL
        .replace("AnimateAll", "PumpAll")
        .replace("ValidTgts$ Player", "ValidTgts$ Opponent")
        .replace(
            "Power$ 0 | Toughness$ 2 | RemoveAllAbilities$ True",
            "NumAtt$ -1 | NumDef$ -1",
        );
    let mut sc = scene(&spell);
    let hit = sc.card(B, Battlefield, "Test Cliff Bird");
    let other = sc.card(C, Battlefield, "Test Cliff Bird");
    let mut s = Script::new(sc.build());
    s.cast(NAME);
    assert_eq!(s.options().len(), 2);
    s.target_player(B).pay().pass_all();
    assert_eq!(chars(&s.st, hit).power, Some(2));
    assert_eq!(chars(&s.st, other).power, Some(3));
}
#[test]
fn block_mixed_and_multiple_targets() {
    for bad in [
        "Creature",
        "Any",
        "Player | TargetMax$ 2",
        "Player | TargetMin$ 0",
        "Player | Defined$ You",
    ] {
        let text = SPELL.replace("ValidTgts$ Player", &format!("ValidTgts$ {bad}"));
        assert!(!forge_test_blockers(&text).is_empty(), "{bad}");
    }
}
