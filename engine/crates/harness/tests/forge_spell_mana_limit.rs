//! D-749. See docs/rules-notes/d749-spell-mana-limit.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, player_view, stack::Target, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FLASH: &str = "Name:Test Rain Warden\nManaCost:0\nTypes:Creature Faerie\nPT:1/1\nK:Flash\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Stop | TriggerDescription$ Text.\n\
 SVar:Stop:DB$ Counter | TargetType$ Spell | ValidTgts$ Card.cmcLEX\n\
 SVar:X:Count$Valid Faerie.YouCtrl\nOracle:Flash\\nWhen this creature enters, counter target spell with mana value X or less, where X is the number of Faeries you control.";
const TIDE: &str = "Name:Test Rain Bird\nManaCost:4\nTypes:Creature Bird\nPT:3/3\n\
 T:Mode$ SpellCast | ValidCard$ Card | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ Back | TriggerDescription$ Text.\n\
 SVar:Back:DB$ ChangeZone | ValidTgts$ Permanent.nonLand+OppCtrl+cmcLEX | TargetMin$ 0 | TargetMax$ 1 | Origin$ Battlefield | Destination$ Hand\n\
 SVar:X:TriggeredSpellAbility$CardManaCostLKI\nOracle:Whenever you cast a spell, return up to one target nonland permanent an opponent controls with mana value less than or equal to that spell's mana value to its owner's hand.";
const CROW: &str = "Name:Test Rain Scout\nManaCost:2\nTypes:Creature Faerie\nPT:1/1\nOracle:";
const OWL: &str = "Name:Test Rain Hunter\nManaCost:4\nTypes:Creature Bird\nPT:3/3\nOracle:";
const GROW: &str = "Name:Test Rain River\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:You gain X life.";
const KILL: &str = "Name:Test Rain Burst\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Rain Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target spell.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FLASH, TIDE, CROW, OWL, GROW, KILL, STOP], &[]),
        749,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(A, Battlefield, &["Forest", "Forest", "Forest", "Forest"]);
    sc.cards(A, Hand, &["Test Rain River", "Test Rain Burst"]);
    sc.card(A, Battlefield, "Test Rain Scout");
    sc
}
#[test]
fn count_the_entrant_but_recheck_your_subtype_count_and_the_announced_x() {
    for (x, kill) in [(2, false), (2, true), (3, false)] {
        let mut sc = scene();
        let scout = sc.card(B, Battlefield, "Test Rain Scout");
        let warden = sc.card(B, Hand, "Test Rain Warden");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(warden)).join(" ");
        assert!(text.contains("number of Faeries you control"), "{text}");
        s.cast("Test Rain River")
            .x(x)
            .pay()
            .pass()
            .cast("Test Rain Warden")
            .pay()
            .pass_all();
        let spell = s.st.stack[0].id;
        if x == 3 {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.stack.len(), 1);
            continue;
        }
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(spell)
            }]
        );
        s.target_object(spell);
        if kill {
            s.cast("Test Rain Burst")
                .target_object(scout)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.stack.len(), usize::from(kill));
    }
}
#[test]
fn limit_by_the_triggering_spells_last_mana_value_even_if_countered() {
    let mut sc = scene();
    let bird = sc.card(A, Battlefield, "Test Rain Bird");
    let scout = sc.card(B, Battlefield, "Test Rain Scout");
    sc.card(B, Battlefield, "Test Rain Hunter");
    sc.card(B, Battlefield, "Forest");
    sc.card(B, Hand, "Test Rain Hush");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(bird)).join(" ");
    assert!(text.contains("that spell's mana value"), "{text}");
    s.cast("Test Rain River").x(2).pay();
    assert_eq!(
        s.options(),
        [OptionDesc::Target {
            target: Target::Object(scout)
        }]
    );
    s.target_object(scout);
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Rain Hush")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert!(g.find(B, Hand, "Test Rain Scout").is_some());
        assert!(g.st.still_there(bird));
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(player_view(&s.st, A), player_view(&saved.st, A));
}
#[test]
fn an_unbound_spell_or_unrecognized_count_stays_blocked() {
    for text in [
        FLASH.replace("Faerie.YouCtrl", "Faerie.OppCtrl"),
        FLASH.replace("Faerie.YouCtrl", "Faerie.YouCtrl+tapped"),
        TIDE.replace("CardManaCostLKI", "CardPower"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty());
    }
}
