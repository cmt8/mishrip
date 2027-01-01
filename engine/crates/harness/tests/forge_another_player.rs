//! D-769. See docs/rules-notes/d769-another-player.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, player_view, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SOURCE: &str = "Name:Test Quiet Dagger\nManaCost:0\nTypes:Artifact\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ Player | ActivatorThisTurnCast$ EQ1 | Execute$ Hurt | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Hurt:DB$ DealDamage | ValidTgts$ Player.!TriggeredActivator | NumDmg$ X\n\
SVar:X:TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";
const GIFT: &str = "Name:Test Quiet Sky\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const STOP: &str = "Name:Test Quiet Night\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(p: PlayerId) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SOURCE, GIFT, STOP], &[]),
        769,
    );
    for owner in [A, B, C] {
        sc.library(owner, "Forest", 8);
    }
    sc.turn(p, Step::PrecombatMain);
    sc.cards(p, Battlefield, &["Forest"; 4]);
    let dagger = sc.card(A, Battlefield, "Test Quiet Dagger");
    sc.cards(p, Hand, &["Test Quiet Sky", "Test Quiet Night"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(dagger)).join(" ");
    assert!(text.contains("other than that spell's caster"), "{text}");
    s.cast("Test Quiet Sky").x(3).pay();
    s
}
#[test]
fn choose_the_ability_controller_if_they_did_not_cast_the_spell() {
    for p in [A, B] {
        let mut s = scene(p);
        assert_eq!(s.who(), A);
        assert!(player_view(&s.st, B).decision.is_none());
        for q in [A, B, C] {
            assert_eq!(
                s.has(|_, o| *o
                    == OptionDesc::Target {
                        target: Target::Player(q)
                    }),
                q != p
            );
        }
        let who = if p == A { B } else { A };
        let mark = s.events.len();
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_player(who).pass_all().pass_all();
            assert_eq!(g.st.player(who).life, 36);
            assert_eq!(g.st.player(p).life, 43);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn the_second_spell_does_not_trigger_and_the_countered_spell_keeps_its_mana_value() {
    let mut s = scene(A);
    s.target_player(C);
    let first = s.st.stack[0].id;
    s.cast("Test Quiet Night").target_object(first);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Quiet Sky").is_some());
    s.pass_all();
    assert_eq!(s.st.player(C).life, 36);
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn reject_an_unrelated_player_or_unbound_event() {
    for text in [
        SOURCE.replace("!TriggeredActivator", "!TriggeredPlayer"),
        SOURCE
            .replace("SpellCast", "Phase")
            .replace(
                "ValidActivatingPlayer$ Player | ActivatorThisTurnCast$ EQ1",
                "Phase$ Upkeep",
            )
            .replace("NumDmg$ X", "NumDmg$ 2"),
        SOURCE.replace("NumDmg$ X", "NumDmg$ X | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
