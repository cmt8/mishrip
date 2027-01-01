//! D-975. See docs/rules-notes/d975-exile-spell-replacement.md.
use card_model::describe::rules_text;
use engine_core::{
    Event, GameConfig, ObjectId, OptionDesc, PlayerId, mana::ManaType::Green, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);

const SOURCE: &str = "Test Bronze Echo";
const STUDY: &str = "Test Grotto Research";
const RITE: &str = "Test Festival Rite";

const HOST: &str = "Name:Test Bronze Echo\nManaCost:0\nTypes:Creature Wizard\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Take | TriggerDescription$ Text.\n\
 SVar:Take:DB$ ChangeZone | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | Origin$ Graveyard | RememberChanged$ True | Destination$ Exile | SubAbility$ Give\n\
 SVar:Give:DB$ Effect | StaticAbilities$ Offer | ExileOnMoved$ Exile | RememberObjects$ Remembered | SubAbility$ Follow\n\
 SVar:Offer:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.nonLand+IsRemembered | MayPlayIgnoreType$ True | MayPlay$ True | Description$ Text.\n\
 SVar:Follow:DB$ Effect | ReplacementEffects$ Divert | ExileOnMoved$ Stack | RememberObjects$ Remembered | SubAbility$ End\n\
 SVar:Divert:Event$ Moved | Origin$ Stack | Destination$ Graveyard | ValidCard$ Card.IsRemembered | ReplaceWith$ Away | Description$ Text.\n\
 SVar:Away:DB$ ChangeZone | Defined$ ReplacedCard | Destination$ Exile | Origin$ Stack\n\
 SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SPELL: &str = "Name:Test Grotto Research\nManaCost:C U\nTypes:Instant\nA:SP$ Draw | SpellDescription$ Text.\nOracle:Text.";
const SLOW: &str = "Name:Test Festival Rite\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const KILL: &str = "Name:Test Pale Mist\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const STOP: &str = "Name:Test Pale Mirror\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell\nOracle:Text.";
const RETURN: &str = "Name:Test Pale Wind\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | TargetType$ Spell | TgtZone$ Stack | Origin$ Stack | Destination$ Hand\nOracle:Text.";
const PURGE: &str = "Name:Test Pale Veil\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile\nOracle:Text.";
const ROCK: &str = "Name:Test Restricted Green\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[HOST, SPELL, SLOW, KILL, STOP, RETURN, PURGE, ROCK], &[]),
        975,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, SOURCE);
    sc
}
fn offers(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| {
            if let OptionDesc::ZoneCast { card, .. } = o {
                Some(*card)
            } else {
                None
            }
        })
        .collect()
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "cast from exile",
        |_, o| matches!(o,OptionDesc::ZoneCast{card,..}if *card==id),
    );
}

#[test]
fn cr_400_7h_j_only_the_targeted_object_and_the_spell_cast_this_way() {
    for counter in [false, true] {
        let mut sc = scene();
        sc.card(A, Graveyard, RITE);
        sc.cards(A, Battlefield, &["Forest"; 2]);
        sc.card(B, Exile, STUDY);
        sc.card(B, Graveyard, SOURCE);
        sc.cards(B, Hand, &["Test Pale Mist", "Test Pale Mirror"]);
        let study = sc.card(C, Graveyard, STUDY);
        let rite = sc.card(B, Graveyard, RITE);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, SOURCE).unwrap())).join(" ");
        assert!(
            text.contains("cast that card this turn")
                && text.contains("mana of any type")
                && text.contains("Exile that spell")
                && text.contains("graveyard this turn"),
            "{text}"
        );
        s.cast(SOURCE).pass_all();
        assert_eq!(s.options().len(), 2);
        for id in [study, rite] {
            assert!(s.has(|_, o| *o
                == OptionDesc::Target {
                    target: Target::Object(id)
                }));
        }
        s.target_object(study)
            .pass()
            .cast("Test Pale Mist")
            .target(SOURCE)
            .pass_all()
            .pass_all();
        assert!(s.find(A, Graveyard, SOURCE).is_some());
        let card = s.find(C, Exile, STUDY).unwrap();
        assert_eq!(offers(&s), [card]);
        assert!(!s.has(|_, o| matches!(o,OptionDesc::CastSpell{card:c}if *c==card)));
        s.st = load_json(&save_json(&s.st)).unwrap();
        cast(&mut s, card);
        s.tap("Forest", Green).tap("Forest", Green).pay();
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..}if mana==&[Green,Green]))
        );
        assert!(
            s.st.lasting
                .iter()
                .any(|e| e.until_end_of_turn && e.about.is_some())
        );
        if counter {
            s.pass().cast("Test Pale Mirror").target(STUDY);
        }
        s.pass_all();
        assert_eq!(s.find(A, Hand, "Forest").is_some(), !counter);
        assert_ne!(s.find(C, Exile, STUDY).unwrap(), card);
        assert!(offers(&s).is_empty());
    }
}
#[test]
fn cr_601_3_and_609_4b_check_timing_restrictions_and_duration() {
    let mut sc = scene();
    let study = sc.card(B, Graveyard, STUDY);
    sc.cards(A, Battlefield, &["Forest", "Test Restricted Green"]);
    let mut s = Script::new(sc.build());
    s.cast(SOURCE).pass_all().target_object(study).pass_all();
    assert!(offers(&s).is_empty());

    let mut sc = scene();
    let rite = sc.card(C, Graveyard, RITE);
    let mut s = Script::new(sc.build());
    s.cast(SOURCE).pass_all().target_object(rite).pass_all();
    let card = s.find(C, Exile, RITE).unwrap();
    assert_eq!(offers(&s), [card]);
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert!(offers(&s).is_empty());
    for _ in 0..40 {
        if s.st.turn.active == A && s.st.turn.step == Step::PrecombatMain {
            break;
        }
        s.pass_all();
    }
    assert_eq!((s.st.turn.active, s.st.turn.step), (A, Step::PrecombatMain));
    assert_eq!(s.find(C, Exile, RITE), Some(card));
    assert!(offers(&s).is_empty());
}
#[test]
fn cr_608_2b_lost_target_and_other_stack_destinations() {
    for in_response in [true, false] {
        let mut sc = scene();
        sc.cards(B, Hand, &["Test Pale Veil", "Test Pale Wind"]);
        let rite = sc.card(C, Graveyard, RITE);
        let mut s = Script::new(sc.build());
        s.cast(SOURCE).pass_all().target_object(rite);
        if in_response {
            s.pass()
                .cast("Test Pale Veil")
                .target_object(rite)
                .pass_all()
                .pass_all();
            assert!(s.find(C, Exile, RITE).is_some());
        } else {
            s.pass_all();
            let id = s.find(C, Exile, RITE).unwrap();
            cast(&mut s, id);
            s.pass().cast("Test Pale Wind").target(RITE).pass_all();
            assert!(s.find(C, Hand, RITE).is_some());
        }
        assert!(offers(&s).is_empty());
    }
}
#[test]
fn both_roles_and_the_redirect_must_match() {
    for (old, new) in [
        ("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        ("ExileOnMoved$ Stack", "ExileOnMoved$ Battlefield"),
        ("Defined$ ReplacedCard", "Defined$ Self"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("Card.IsRemembered", "Card"),
        (
            "ReplacementEffects$ Divert",
            "ReplacementEffects$ Divert | Duration$ Permanent",
        ),
    ] {
        let bad = HOST.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
