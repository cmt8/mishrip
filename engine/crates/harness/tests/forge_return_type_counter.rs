//! D-1040. A replacement attached to one delayed return.
use card_model::{CardType, CounterKind as K, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::{chars, controller_of},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Moon Ferry\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.YouCtrl | RememberChanged$ True | SubAbility$ Delay | SpellDescription$ Text.\n\
 SVar:Delay:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | Execute$ Add | RememberObjects$ RememberedLKI | SubAbility$ Clear\n\
 SVar:Add:DB$ Effect | RememberObjects$ DelayTriggerRememberedLKI & Self | ExileOnMoved$ Exile,Stack | ReplacementEffects$ Change | SubAbility$ Back\n\
 SVar:Change:Event$ Moved | ValidCard$ Creature.IsRemembered | Destination$ Battlefield | ReplacementResult$ Updated | ReplaceWith$ More | Secondary$ True | Description$ Text.\n\
 SVar:More:DB$ PutCounter | CounterType$ P1P1 | Defined$ ReplacedCard | ETB$ True\n\
 SVar:Back:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ DelayTriggerRememberedLKI\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target permanent you control. Return it under its owner's control at the next end step with an extra counter if it enters as a creature.";
const FOX: &str = "Name:Test Moon Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/1\nOracle:";
const CUB: &str = "Name:Test Moon Cub\nManaCost:2\nTypes:Creature Bear\nPT:2/2\nK:etbCounter:P1P1:1\nOracle:Text.";
const COIN: &str = "Name:Test Moon Coin\nManaCost:0\nTypes:Artifact\nOracle:";
const BEETLE: &str =
    "Name:Test Moon Beetle\nManaCost:1\nTypes:Artifact Creature Insect\nPT:2/2\nOracle:";
const MOLD: &str = "Name:Test Moon Mold\nManaCost:1\nTypes:Artifact\nK:ETBReplacement:Copy:Cast:Optional\nSVar:Cast:DB$ Clone | Choices$ Artifact.Other | SpellDescription$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test Moon Rise\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Artifact.YouCtrl | AddType$ Creature | SetPower$ 2 | SetToughness$ 2 | Description$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Moon Growth\nManaCost:2\nTypes:Enchantment\nR:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YouCtrl+inZoneBattlefield | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N\nSVar:N:ReplaceCount$CounterNum/Twice\nOracle:Text.";
const STOP: &str = "Name:Test Moon Chill\nManaCost:1\nTypes:Creature Wall\nPT:0/3\nS:Mode$ CantPutCounter | ValidCard$ Creature.OppCtrl | CounterType$ P1P1 | Description$ Text.\nOracle:Text.";
const LOAN: &str = "Name:Test Moon Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: &str = "Name:Test Moon Mist\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_moon | SpellDescription$ Text.\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_moon",
    "Name:Test Moon Spirit\nManaCost:no cost\nTypes:Creature Spirit\nPT:1/1\nOracle:",
)];
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                SPELL, FOX, CUB, COIN, BEETLE, MOLD, RISE, DOUBLE, STOP, LOAN, TOKEN,
            ],
            &TOKENS,
        ),
        1040,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Hand, "Test Moon Ferry");
    sc
}
fn depart(s: &mut Script, id: ObjectId) {
    let card = s.find(A, Hand, "Test Moon Ferry").unwrap();
    let text = rules_text(s.st.card_def(card)).join(" ");
    assert!(
        text.contains("next end step")
            && text.contains("as a creature")
            && text.contains("additional +1/+1 counter"),
        "{text}"
    );
    s.cast("Test Moon Ferry").target_object(id).pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.st.stack.is_empty());
}
fn back(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
}
#[test]
fn check_the_would_be_type_and_normal_entry_replacements() {
    for (name, extra, n) in [
        ("Test Moon Coin", None, 0),
        ("Test Moon Coin", Some("Test Moon Rise"), 1),
        ("Test Moon Fox", Some("Test Moon Growth"), 2),
        ("Test Moon Fox", Some("Test Moon Chill"), 0),
    ] {
        let mut sc = scene();
        if let Some(other) = extra {
            sc.card(if n == 0 { B } else { A }, Battlefield, other);
        }
        let id = sc.card(A, Battlefield, name);
        sc.counters(id, K::PlusOne, 4);
        let mut s = Script::new(sc.build());
        depart(&mut s, id);
        let gone = s.find(A, Exile, name).unwrap();
        assert_eq!(s.st.delayed[0].objects, [gone]);
        back(&mut s);
        let returned = s.find(A, Battlefield, name).unwrap();
        assert_ne!(returned, id);
        assert_eq!(s.st.object(returned).counters_of(K::PlusOne), n);
    }
}
#[test]
fn the_entry_copy_choice_can_turn_a_noncreature_into_a_creature() {
    for creature in [false, true] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Moon Mold");
        let model = sc.card(
            B,
            Battlefield,
            if creature {
                "Test Moon Beetle"
            } else {
                "Test Moon Coin"
            },
        );
        let mut s = Script::new(sc.build());
        depart(&mut s, id);
        back(&mut s);
        s.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
        let returned = s.find(A, Battlefield, "Test Moon Mold").unwrap();
        assert_eq!(chars(&s.st, returned).is(CardType::Creature), creature);
        assert_eq!(
            s.st.object(returned).counters_of(K::PlusOne),
            u32::from(creature)
        );
    }
}
#[test]
fn the_owner_chooses_entry_counter_order_before_or_after_a_doubler() {
    for first in [true, false] {
        let mut sc = scene();
        let id = sc.card(B, Battlefield, "Test Moon Cub");
        let growth = sc.card(B, Battlefield, "Test Moon Growth");
        sc.card(A, Hand, "Test Moon Loan");
        let mut s = Script::new(sc.build());
        s.cast("Test Moon Loan").target_object(id).pass_all();
        assert_eq!(controller_of(&s.st, id), A);
        depart(&mut s, id);
        back(&mut s);
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), B);
        s.pick("printed counter", |_, o| {
            matches!(o, OptionDesc::Replacement { .. })
        });
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pick("entry or doubling", |_, o| {
            if first {
                matches!(
                    o,
                    OptionDesc::EntryCounter {
                        kind: K::PlusOne,
                        ..
                    }
                )
            } else {
                matches!(o,OptionDesc::Replacement{source,..} if *source==growth)
            }
        });
        let returned = s.find(B, Battlefield, "Test Moon Cub").unwrap();
        assert_eq!(controller_of(&s.st, returned), B);
        assert_eq!(
            s.st.object(returned).counters_of(K::PlusOne),
            if first { 4 } else { 3 }
        );
    }
}
#[test]
fn exiled_tokens_stay_gone() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Moon Mist");
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Mist").pass_all();
    let id = s.find(A, Battlefield, "Test Moon Spirit").unwrap();
    depart(&mut s, id);
    back(&mut s);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Exile,
                to: Battlefield,
                ..
            }
        )),
        0
    );
}
#[test]
fn reject_mismatched_objects_and_extra_entry_actions() {
    for (old, new) in [
        ("Creature.IsRemembered", "Creature.YouCtrl"),
        ("DelayTriggerRememberedLKI & Self", "Self"),
        ("ETB$ True", "ETB$ False"),
        ("ReplaceWith$ More", "ReplaceWith$ More | Optional$ True"),
        ("Defined$ ReplacedCard", "Defined$ Self"),
        ("Origin$ Exile", "Origin$ Graveyard"),
        ("ReplacementResult$ Updated", "ReplacementResult$ Replaced"),
    ] {
        let bad = SPELL.replace(old, new);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2812. CR 202.3, 608.2b, 614.12 and 616.1c–f.
// The same entry replacement also works for a targeted graveyard return.
const RECOVER: &str = "Test Moon Trail";
const PATH: &str = "Name:Test Moon Trail\nManaCost:0\nTypes:Sorcery\n\
A:SP$ Effect | RememberObjects$ Targeted & Self | ReplacementEffects$ Filter | ExileOnMoved$ Graveyard,Stack | SubAbility$ Back | SpellDescription$ Text.\n\
SVar:Back:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Artifact.YouCtrl+cmcLE3,Creature.YouCtrl+cmcLE3\n\
SVar:Filter:Event$ Moved | ValidCard$ Creature.IsRemembered | Destination$ Battlefield | ReplaceWith$ Growth | ReplacementResult$ Updated\n\
SVar:Growth:DB$ PutCounter | Defined$ ReplacedCard | CounterType$ P1P1 | ETB$ True | CounterNum$ 1\nOracle:Text.";
const LARGE: &str = "Name:Test Moon Barque\nManaCost:4\nTypes:Artifact\nOracle:";
const EXACT: &str = "Name:Test Moon Sled\nManaCost:3\nTypes:Artifact\nOracle:";
const OUT: &str = "Name:Test Moon Ash\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn recovery() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[
                PATH, FOX, COIN, BEETLE, MOLD, RISE, DOUBLE, STOP, LARGE, EXACT, OUT,
            ],
            &[],
        ),
        2812,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, RECOVER);
    sc
}
#[test]
fn target_checks_graveyard_types_mana_value_and_owner() {
    use engine_core::stack::Target;
    let mut sc = recovery();
    let legal = sc.cards(
        A,
        Graveyard,
        &["Test Moon Fox", "Test Moon Sled", "Test Moon Beetle"],
    );
    sc.cards(
        A,
        Graveyard,
        &["Test Moon Barque", "Test Moon Rise", "Forest"],
    );
    sc.card(B, Graveyard, "Test Moon Fox");
    let mut s = Script::new(sc.build());
    let spell = s.find(A, Hand, RECOVER).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("mana value 3 or less")
            && text.contains("from your graveyard")
            && text.contains("additional +1/+1 counter"),
        "{text}"
    );
    s.cast(RECOVER);
    assert_eq!(s.options().len(), 3);
    for id in &legal {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(*id)
        }));
    }
    s.target_object(legal[2]).pass_all();
    let returned = s.find(A, Battlefield, "Test Moon Beetle").unwrap();
    assert_eq!(s.st.object(returned).counters_of(K::PlusOne), 1);
}
#[test]
fn targeted_return_uses_the_entry_type_and_counter_replacements() {
    for (name, extra, n) in [
        ("Test Moon Coin", None, 0),
        ("Test Moon Coin", Some("Test Moon Rise"), 1),
        ("Test Moon Fox", Some("Test Moon Growth"), 2),
        ("Test Moon Fox", Some("Test Moon Chill"), 0),
    ] {
        let mut sc = recovery();
        let id = sc.card(A, Graveyard, name);
        if let Some(card) = extra {
            sc.card(if n == 0 { B } else { A }, Battlefield, card);
        }
        let mut s = Script::new(sc.build());
        s.cast(RECOVER).target_object(id).pass_all();
        let returned = s.find(A, Battlefield, name).unwrap();
        assert_eq!(s.st.object(returned).counters_of(K::PlusOne), n);
    }
}
#[test]
fn targeted_copy_entry_precedes_the_conditional_counter() {
    let mut sc = recovery();
    let id = sc.card(A, Graveyard, "Test Moon Mold");
    let model = sc.card(B, Battlefield, "Test Moon Beetle");
    let mut s = Script::new(sc.build());
    s.cast(RECOVER).target_object(id).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("copy", |_, o| *o == OptionDesc::Card { card: model });
        let returned = g.find(A, Battlefield, "Test Moon Mold").unwrap();
        assert!(chars(&g.st, returned).is(CardType::Creature));
        assert_eq!(g.st.object(returned).counters_of(K::PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_departed_graveyard_target_invalidates_the_return() {
    let mut sc = recovery();
    let id = sc.card(A, Graveyard, "Test Moon Fox");
    sc.card(B, Hand, "Test Moon Ash");
    let mut s = Script::new(sc.build());
    s.cast(RECOVER)
        .target_object(id)
        .pass()
        .cast("Test Moon Ash")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Exile, "Test Moon Fox").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}
#[test]
fn reject_mismatched_graveyard_entry_and_counter_instructions() {
    assert!(forge_test_blockers(PATH).is_empty());
    for bad in [
        PATH.replace("Targeted & Self", "Targeted"),
        PATH.replace("Origin$ Graveyard", "Origin$ Exile"),
        PATH.replace("YouCtrl", "OppCtrl"),
        PATH.replace("Artifact.YouCtrl", "Instant.YouCtrl"),
        PATH.replace("CounterNum$ 1", "CounterNum$ 2"),
        PATH.replace("ETB$ True", "ETB$ False"),
        PATH.replace("Creature.IsRemembered", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
