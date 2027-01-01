//! D-1279. CR 113.7a, 611.2b–c, 613.1f, 701.6.
use card_model::Keyword;
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Silencer";
const SILENCE: &str = "Name:Test Silencer\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\nK:Flash\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Hush | TriggerDescription$ Text.\n\
SVar:Hush:DB$ Counter | TargetType$ Activated,Triggered | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Card,Emblem | RememberCountered$ True | SubAbility$ Mute\n\
SVar:Mute:DB$ Effect | StaticAbilities$ Quiet | RememberObjects$ Remembered | ForgetOnMoved$ Battlefield | ConditionDefined$ Remembered | ConditionPresent$ Artifact.inZoneBattlefield,Creature.inZoneBattlefield,Planeswalker.inZoneBattlefield | Duration$ AsLongAsInPlay | SubAbility$ End\n\
SVar:Quiet:Mode$ Continuous | Affected$ Card.IsRemembered | RemoveAllAbilities$ True | AffectedZone$ Battlefield\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SOURCE: &str = "Name:Test Crier\nManaCost:0\nTypes:Creature Bird\nPT:1/3\nK:Hexproof\nK:Flying\n\
A:AB$ GainLife | Cost$ 0 | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const BELL: &str = "Name:Test Signal\nManaCost:0\nTypes:Artifact\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Ring | TriggerDescription$ Text.\n\
SVar:Ring:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const LOCK: &str = "Name:Test Resonance\nManaCost:1\nTypes:Enchantment\n\
R:Event$ Counter | ValidSA$ Spell,Activated,Triggered | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Spells and abilities can't be countered.\nOracle:Spells and abilities can't be countered.";
const REMOVE: &str = "Name:Test End Song\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const GRANT: &str = "Name:Test Brief Hope\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Vigilance | SpellDescription$ Text.\nOracle:Text.";

fn setup(other: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SILENCE, SOURCE, other, LOCK, REMOVE, GRANT], &[]),
        1279,
    );
    for p in [A, B] {
        sc.library(p, "Island", 9);
        sc.card(p, Hand, "Test End Song");
    }
    sc.card(B, Hand, NAME);
    sc.card(A, Hand, "Test Brief Hope");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn answer(s: &mut Script) -> ObjectId {
    let id = s.st.stack.last().unwrap().id;
    s.pass().cast(NAME).pay().pass_all();
    id
}
fn countered(s: &Script, id: ObjectId) -> usize {
    s.count(|e| matches!(e,Event::Countered{object} if *object==id))
}
#[test]
fn target_the_ability_despite_hexproof_and_restore_on_departure() {
    let mut sc = setup(BELL);
    let bird = sc.card(A, Battlefield, "Test Crier");
    let mut s = Script::new(sc.build());
    s.activate("Test Crier").pay();
    let id = answer(&mut s);
    s.target_object(id);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert_eq!(countered(&s, id), 1);
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.st.stack.is_empty());
    let c = chars(&s.st, bird);
    assert!(c.abilities.is_empty() && c.keywords.is_empty());
    s.cast("Test Brief Hope")
        .target_object(bird)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, bird).keywords, vec![Keyword::Vigilance]);
    s.cast("Test End Song").target(NAME).pay().pass_all();
    let c = chars(&s.st, bird);
    assert!(c.keywords.contains(&Keyword::Flying) && c.keywords.contains(&Keyword::Vigilance));
    s.activate("Test Crier").pay().pass_all();
    assert_eq!(s.st.player(A).life, 23);
}

#[test]
fn a_trigger_is_countered_even_if_its_source_is_an_enchantment_or_absent() {
    for (kind, removed, muted) in [
        ("Artifact", false, true),
        ("Enchantment", false, false),
        ("Artifact", true, false),
    ] {
        let mut sc = setup(&BELL.replace("Types:Artifact", &format!("Types:{kind}")));
        sc.card(A, Hand, "Test Signal");
        let mut s = Script::new(sc.build());
        s.cast("Test Signal").pay().pass_all();
        let signal = s.find(A, Battlefield, "Test Signal").unwrap();
        let id = answer(&mut s);
        s.target_object(id);
        if removed {
            s.cast("Test End Song")
                .target_object(signal)
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(countered(&s, id), 1);
        assert_eq!(s.st.player(A).life, 20);
        if !removed {
            assert_eq!(chars(&s.st, signal).abilities.is_empty(), muted);
        }
    }
}
#[test]
fn no_duration_if_silencer_left_and_no_suppression_without_a_counter() {
    for (decline, protected) in [(false, false), (false, true), (true, false)] {
        let mut sc = setup(BELL);
        let bird = sc.card(A, Battlefield, "Test Crier");
        if protected {
            sc.card(B, Battlefield, "Test Resonance");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Crier").pay();
        let id = answer(&mut s);
        if decline {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(id);
        }
        let success = !decline && !protected;
        if success {
            s.cast("Test End Song").target(NAME).pay().pass_all();
        }
        s.pass_all();
        assert_eq!(countered(&s, id), usize::from(success));
        if !success {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if success { 20 } else { 23 });
        assert!(!chars(&s.st, bird).abilities.is_empty());
    }
}
#[test]
fn reject_mismatched_target_duration_and_effect() {
    for (old, new) in [
        ("Activated,Triggered", "Spell,Triggered"),
        ("AsLongAsInPlay", "Permanent"),
        ("Card.IsRemembered", "Creature"),
        ("RemoveAllAbilities$ True", "RemoveAllAbilities$ False"),
        ("ClearRemembered$ True", "ClearRemembered$ False"),
        ("TargetMax$ 1", "TargetMax$ 2"),
    ] {
        assert!(
            !forge_test_blockers(&SILENCE.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}

const SHUT: &str = "Name:Test Night Crab\nManaCost:0\nTypes:Creature Crab\nPT:1/2\nK:Flying\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Halt | TriggerDescription$ Text.\n\
SVar:Halt:DB$ Tap | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Creature | SubAbility$ Quiet\n\
SVar:Quiet:DB$ Effect | StaticAbilities$ Mute | RememberObjects$ Targeted | ForgetOnMoved$ Battlefield | ConditionDefined$ Targeted | ConditionPresent$ Card | Duration$ AsLongAsInPlay\n\
SVar:Mute:Mode$ Continuous | Affected$ Card.IsRemembered | RemoveAllAbilities$ True | AffectedZone$ Battlefield\n\
Oracle:When this creature enters, tap up to one target creature. It loses all abilities for as long as this creature remains on the battlefield.";
const NIGHT: &str = "Test Night Crab";
fn tap_choice(tapped: bool) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SHUT, SOURCE, GRANT, REMOVE], &[]),
        1497,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 5);
    }
    sc.cards(A, Hand, &[NIGHT, "Test End Song", "Test Brief Hope"]);
    let bird = sc.card(A, Battlefield, "Test Crier");
    sc.card(B, Battlefield, "Test Crier");
    if tapped {
        sc.tapped(bird);
    }
    let mut s = Script::new(sc.build());
    s.cast(NIGHT).pay().pass_all();
    let text =
        card_model::describe::rules_text(s.st.card_def(s.find(A, Battlefield, NIGHT).unwrap()))
            .join(" ")
            .to_lowercase();
    assert!(
        text.contains("tap up to one target creature")
            && text.contains("loses all abilities")
            && text.contains("remains on the battlefield"),
        "{text}"
    );
    assert_eq!(s.options().len(), 2);
    (s, bird)
}

#[test]
fn already_tapped_targets_still_lose_abilities_and_later_grants_work() {
    for tapped in [true, false] {
        let (mut s, bird) = tap_choice(tapped);
        s.target_object(bird);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert!(g.st.object(bird).tapped);
            assert!(chars(&g.st, bird).keywords.is_empty());
            assert!(!g.has(|_,o|matches!(o,engine_core::OptionDesc::ActivateAbility{source,..}if *source==bird)));
            g.cast("Test Brief Hope")
                .target_object(bird)
                .pay()
                .pass_all();
            assert!(
                chars(&g.st, bird)
                    .keywords
                    .contains(&card_model::Keyword::Vigilance)
            );
            g.cast("Test End Song").target(NIGHT).pay().pass_all();
            assert!(
                chars(&g.st, bird)
                    .keywords
                    .contains(&card_model::Keyword::Flying)
            );
            assert!(g.st.object(bird).tapped);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn declined_targets_and_source_departure_before_resolution() {
    let (mut s, bird) = tap_choice(false);
    s.respond(Response::Pick(vec![])).pass_all();
    assert!(!s.st.object(bird).tapped);
    assert!(
        chars(&s.st, bird)
            .keywords
            .contains(&card_model::Keyword::Flying)
    );
    let (mut s, bird) = tap_choice(false);
    s.target_object(bird)
        .cast("Test End Song")
        .target(NIGHT)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.st.object(bird).tapped);
    assert!(
        chars(&s.st, bird)
            .keywords
            .contains(&card_model::Keyword::Flying)
    );
}
#[test]
fn can_choose_the_source_and_reject_mismatched_chains() {
    let (mut s, _) = tap_choice(false);
    let id = s.find(A, Battlefield, NIGHT).unwrap();
    s.target_object(id).pass_all();
    assert!(s.st.object(id).tapped && chars(&s.st, id).keywords.is_empty());
    for bad in [
        SHUT.replace("Card.IsRemembered", "Card.Self"),
        SHUT.replace("RemoveAllAbilities$ True", "RemoveAllAbilities$ False"),
        SHUT.replace("TargetMax$ 1", "TargetMax$ 2"),
        SHUT.replace("ForgetOnMoved$ Battlefield", "ForgetOnMoved$ Hand"),
        SHUT.replace("AsLongAsInPlay", "EndOfTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
