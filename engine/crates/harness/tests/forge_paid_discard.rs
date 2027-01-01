//! D-779. See docs/rules-notes/d779-paid-discard.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Red Study";
const STUDY: &str = "Name:Test Red Study\nManaCost:0\nTypes:Instant\n\
A:SP$ Draw | Cost$ 0 Discard<1/Card> | NumCards$ 1 | SubAbility$ Burn | SpellDescription$ Text.\n\
SVar:Burn:DB$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ X\n\
SVar:X:Discarded$Valid Card.nonLand/Times.2\nOracle:Text.";
const LAMP: &str = "Name:Test Red Lamp\nManaCost:1\nTypes:Artifact\n\
A:AB$ DealDamage | Cost$ Discard<1/Card> | ValidTgts$ Player | NumDmg$ X | SpellDescription$ Text.\nSVar:X:Discarded$Valid Land/Times.2\nOracle:Text.";
const COPY: &str = "Name:Test Red Mirror\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target instant or sorcery spell. You may choose new targets for the copy.";
const GLASS: &str = "Name:Test Red Glass\nManaCost:1\nTypes:Artifact\nOracle:Text.";
const BAT: &str = "Name:Test Red Bat\nManaCost:1\nTypes:Creature Bat\nPT:1/1\nOracle:Text.";
fn setup(glass: &str, ability: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STUDY, ability, COPY, glass, BAT], &[]),
        779,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn discard_as_a_cost_discloses_types_only_when_appropriate() {
    for (dest, damage) in [
        ("Exile", 2),
        ("Library | Shuffle$ True", 0),
        ("Library | Shuffle$ True | Reveal$ True", 2),
    ] {
        let oracle = if dest.contains("Reveal") {
            "Reveal this card before shuffling it."
        } else {
            "Text."
        };
        let glass=GLASS.replace("Oracle:Text.",&format!("R:Event$ Moved | ValidCard$ Card.Self | Destination$ Graveyard | ReplaceWith$ Move | Description$ Text.\nSVar:Move:DB$ ChangeZone | Defined$ ReplacedCard | Origin$ All | Destination$ {dest}\nOracle:{oracle}"));
        let mut sc = setup(&glass, LAMP);
        let id = sc.card(A, Hand, NAME);
        let card = sc.card(A, Hand, "Test Red Glass");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("nonland cards discarded"), "{text}");
        s.cast(NAME);
        assert_eq!(s.kind(), ChoiceKind::Discard);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("glass", |_, o| *o == OptionDesc::Card { card })
                .pass_all();
            assert_eq!(g.st.player(B).life, 40 - damage);
            assert_eq!(g.st.player(C).life, 40 - damage);
            assert_eq!(g.count(|e| matches!(e, Event::Discarded { .. })), 1);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn copies_share_the_visible_discard_without_paying_again() {
    for (name, amount) in [("Test Red Glass", 4), ("Forest", 0)] {
        let mut sc = setup(GLASS, LAMP);
        sc.cards(A, Hand, &[NAME, "Test Red Mirror"]);
        let card = sc.card(A, Hand, name);
        let mut s = Script::new(sc.build());
        s.cast(NAME)
            .pick("card", |_, o| *o == OptionDesc::Card { card });
        let spell = s.st.stack[0].id;
        s.cast("Test Red Mirror").target_object(spell).pass_all();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(B).life, 40 - amount);
        assert_eq!(s.st.player(C).life, 40 - amount);
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 2);
        assert_eq!(s.count(|e| matches!(e, Event::Discarded { .. })), 1);
    }
}
#[test]
fn activated_abilities_check_the_paid_card_independently_of_the_target() {
    for (test, card, amount) in [
        ("Land", "Forest", 2),
        ("Land", "Test Red Bat", 0),
        ("Card.Bat", "Test Red Bat", 2),
        ("Card.Bat", "Test Red Glass", 0),
    ] {
        let mut sc = setup(GLASS, &LAMP.replace("Valid Land", &format!("Valid {test}")));
        sc.card(A, Battlefield, "Test Red Lamp");
        let card = sc.card(A, Hand, card);
        let mut s = Script::new(sc.build());
        s.activate("Test Red Lamp")
            .target_player(C)
            .pick("card", |_, o| *o == OptionDesc::Card { card })
            .pass_all();
        assert_eq!(s.st.player(C).life, 40 - amount);
    }
}
#[test]
fn a_single_paid_discard_is_required() {
    for text in [
        STUDY.replace("0 Discard<1/Card>", "0"),
        STUDY.replace("1/Card", "2/Card"),
        STUDY.replace("Card.nonLand", "Card.nonLand+Red"),
        STUDY.replace("Card.nonLand", "Card.MissingType"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}
