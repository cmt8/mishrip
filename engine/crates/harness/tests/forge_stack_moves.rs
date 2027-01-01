//! D-296. Invented scripts. See docs/rules-notes/d296-stack-moves.md.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, stack::Target,
    testing::Scenario, turn::Step, zones::Zone,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SPELL: &str = "Name:Test Glimmer Pond\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CARD: &str = "Name:Test Highbank Fox\nManaCost:0\nTypes:Creature Fox\nPT:2/2\nOracle:";
const RETURN: &str = "Name:Test Set Aside\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Card.inZoneStack | TgtZone$ Stack | Origin$ Stack | Destination$ Hand | SubAbility$ Next | SpellDescription$ Text.\n\
    SVar:Next:DB$ Draw | NumCards$ 1\nOracle:Return target spell to its owner's hand. Draw a card.";
const EITHER: &str = "Name:Test Set Aside\nManaCost:0\nTypes:Instant\n\
    A:SP$ ChangeZone | ValidTgts$ Permanent.nonLand+OppCtrl,Card.inZoneStack+OppCtrl | TgtZone$ Stack,Battlefield | Origin$ Battlefield,Stack | Destination$ Hand | SpellDescription$ Text.\n\
    Oracle:Return target spell or nonland permanent an opponent controls to its owner's hand.";
const COPY: &str = "Name:Test Set Aside\nManaCost:0\nTypes:Instant\n\
    A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | MayChooseTarget$ True | SubAbility$ Back | SpellDescription$ Text.\n\
    SVar:Back:DB$ ChangeZone | Defined$ Targeted | Origin$ Stack | Destination$ Hand\n\
    Oracle:Copy target instant or sorcery spell, then return it to its owner's hand. You may choose new targets for the copy.";
const MIRROR: &str = "Name:Test Echo Arch\nManaCost:0\nTypes:Enchantment\n\
    T:Mode$ SpellCast | ValidCard$ Instant,Sorcery | ValidActivatingPlayer$ You | Execute$ Back | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Back:DB$ ChangeZone | Defined$ TriggeredSpellAbility | Origin$ Stack | Destination$ Hand\nOracle:Whenever you cast an instant or sorcery spell, return it to its owner's hand.";

fn scene(card: &str, response: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[card, CARD, response, MIRROR], &[]),
        296,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(B, Zone::Hand, "Test Set Aside");
    sc
}
#[test]
fn a_spell_that_cannot_be_countered_still_moves_and_the_caster_draws() {
    let protected=SPELL.replace("Oracle:","R:Event$ Counter | ValidCard$ Card.Self | ValidSA$ Spell | Layer$ CantHappen | Description$ Text.\nOracle:");
    let mut sc = scene(&protected, RETURN);
    sc.card(A, Zone::Hand, "Test Glimmer Pond");
    let mut s = Script::new(sc.build());
    s.cast("Test Glimmer Pond")
        .pass()
        .cast("Test Set Aside")
        .target("Test Glimmer Pond");
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).life, 20);
    assert!(s.find(A, Zone::Hand, "Test Glimmer Pond").is_some());
    assert!(s.find(B, Zone::Hand, "Forest").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
}

#[test]
fn flashback_replaces_the_move_even_without_a_counter_event() {
    let flash = SPELL.replace("Oracle:", "K:Flashback:G\nOracle:");
    let mut sc = scene(&flash, RETURN);
    sc.card(A, Zone::Graveyard, "Test Glimmer Pond");
    sc.card(A, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.cast_with("Test Glimmer Pond")
        .pay()
        .pass()
        .cast("Test Set Aside")
        .target("Test Glimmer Pond")
        .pass_all();
    assert!(s.find(A, Zone::Exile, "Test Glimmer Pond").is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Countered { .. })), 0);
}

#[test]
fn one_slot_offers_only_the_opposing_spell_and_nonland_permanent() {
    for choose_spell in [true, false] {
        let mut sc = scene(SPELL, EITHER);
        sc.card(A, Zone::Hand, "Test Glimmer Pond");
        sc.card(A, Zone::Battlefield, "Forest");
        let fox = sc.card(A, Zone::Battlefield, "Test Highbank Fox");
        sc.card(B, Zone::Battlefield, "Test Highbank Fox");
        sc.card(B, Zone::Hand, "Test Glimmer Pond");
        let mut s = Script::new(sc.build());
        s.cast("Test Glimmer Pond");
        let other = s.st.stack[0].id;
        s.pass().cast("Test Glimmer Pond").cast("Test Set Aside");
        let offered: Vec<_> = s
            .options()
            .iter()
            .map(|o| match o {
                OptionDesc::Target {
                    target: Target::Object(id),
                } => *id,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(offered, [other, fox]);
        s.target_object(if choose_spell { other } else { fox })
            .pass_all();
        assert!(
            s.find(
                A,
                Zone::Hand,
                if choose_spell {
                    "Test Glimmer Pond"
                } else {
                    "Test Highbank Fox"
                }
            )
            .is_some()
        );
        assert_eq!(s.st.stack.len(), if choose_spell { 1 } else { 2 });
    }
}

#[test]
fn the_copy_stays_on_the_stack_after_returning_the_original() {
    let mut sc = scene(SPELL, COPY);
    sc.card(A, Zone::Hand, "Test Glimmer Pond");
    let mut s = Script::new(sc.build());
    s.cast("Test Glimmer Pond")
        .pass()
        .cast("Test Set Aside")
        .target("Test Glimmer Pond")
        .pass_all();
    assert!(s.find(A, Zone::Hand, "Test Glimmer Pond").is_some());
    assert_eq!(s.st.stack.len(), 1);
    assert!(s.st.object(s.st.stack[0].id).spell_copy);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 23);
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn a_cast_trigger_follows_the_original_only_while_still_on_the_stack() {
    for responds in [false, true] {
        let mut sc = scene(SPELL, RETURN);
        sc.card(A, Zone::Battlefield, "Test Echo Arch");
        sc.card(A, Zone::Hand, "Test Glimmer Pond");
        let mut s = Script::new(sc.build());
        s.cast("Test Glimmer Pond");
        assert_eq!(s.st.stack.len(), 2);
        if responds {
            s.pass().cast("Test Set Aside");
            assert_eq!(s.options().len(), 1);
            s.target("Test Glimmer Pond").pass_all();
        }
        s.pass_all();
        assert!(s.find(A, Zone::Hand, "Test Glimmer Pond").is_some());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::ZoneChange {
                    from: Zone::Stack,
                    to: Zone::Hand,
                    ..
                }
            )),
            1
        );
        assert_eq!(s.st.player(A).life, 20);
    }
}

#[test]
fn only_the_owner_chooses_the_library_position_of_a_chosen_creature_spell() {
    let spell = "Name:Test Set Aside\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Card.inZoneStack+Creature,Card.inZoneStack+Planeswalker | TargetMin$ 0 | TargetMax$ 1 | TgtZone$ Stack | Origin$ Stack | Destination$ Library | AlternativeDecider$ TargetedOwner | DestinationAlternative$ Library | LibraryPositionAlternative$ -1 | SpellDescription$ Text.\nOracle:Text.";
    for position in [None, Some(0), Some(1)] {
        let mut sc = scene(SPELL, spell);
        sc.card(A, Zone::Hand, "Test Highbank Fox");
        sc.card(A, Zone::Hand, "Test Glimmer Pond");
        let mut s = Script::new(sc.build());
        s.cast("Test Highbank Fox")
            .cast("Test Glimmer Pond")
            .pass()
            .cast("Test Set Aside");
        assert_eq!(s.options().len(), 1);
        if let Some(pick) = position {
            s.target("Test Highbank Fox").pass_all();
            assert_eq!(s.who(), A);
            assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
            s.respond(Response::Pick(vec![pick]));
            let lib = &s.st.zones.libraries[0];
            assert_eq!(
                s.name(if pick == 0 {
                    *lib.last().unwrap()
                } else {
                    lib[0]
                }),
                "Test Highbank Fox"
            );
        } else {
            s.respond(Response::Pick(vec![])).pass_all();
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.st.stack.len(), 2);
        }
    }
}

#[test]
fn other_zones_or_unmatched_target_kinds_are_not_consumed() {
    for bad in [
        EITHER.replace("Battlefield,Stack", "Battlefield,Graveyard"),
        EITHER.replace("Stack,Battlefield", "Stack"),
        EITHER.replace("Card.inZoneStack+OppCtrl", "Player"),
        RETURN.replace("Card.inZoneStack", "Card.inZoneStack+Unknown"),
        RETURN.replace("TgtZone$ Stack", "TgtZone$ Stack | TargetType$ Activated"),
        RETURN.replace("TgtZone$ Stack", "TgtZone$ Stack | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_owner_can_send_a_returned_commander_to_the_command_zone() {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[CARD, RETURN], &[]),
        296,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.commander(A, Zone::Command, "Test Highbank Fox");
    sc.card(B, Zone::Hand, "Test Set Aside");
    let mut s = Script::new(sc.build());
    s.cast("Test Highbank Fox")
        .pass()
        .cast("Test Set Aside")
        .target("Test Highbank Fox")
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), A);
    s.pick("command zone", |_, o| *o == OptionDesc::Accept);
    assert!(s.find(A, Zone::Command, "Test Highbank Fox").is_some());
    assert!(s.find(A, Zone::Hand, "Test Highbank Fox").is_none());
    assert!(s.find(B, Zone::Hand, "Forest").is_some());
}

#[test]
fn a_returned_spell_copy_ceases_to_exist_without_becoming_a_card_in_hand() {
    let echo = COPY.replace("Test Set Aside", "Test Wellspring");
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[SPELL, &echo, RETURN], &[]),
        296,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Zone::Hand, "Test Glimmer Pond");
    sc.card(A, Zone::Hand, "Test Wellspring");
    sc.card(B, Zone::Hand, "Test Set Aside");
    let mut s = Script::new(sc.build());
    s.cast("Test Glimmer Pond")
        .cast("Test Wellspring")
        .target("Test Glimmer Pond")
        .pass_all();
    assert_eq!(s.st.stack.len(), 1);
    let copy = s.st.stack[0].id;
    assert!(s.st.object(copy).spell_copy);
    s.pass()
        .cast("Test Set Aside")
        .target_object(copy)
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.st.objects
            .values()
            .filter(|o| o.zone == Zone::Hand && s.name(o.id) == "Test Glimmer Pond")
            .count(),
        1
    );
    assert!(s.find(B, Zone::Hand, "Forest").is_some());
    assert_eq!(s.st.player(A).life, 20);
}

#[test]
fn color_restrictions_apply_independently_to_both_zones() {
    let wind = "Name:Test Set Aside\nManaCost:0\nTypes:Instant\n\
        A:SP$ ChangeZone | ValidTgts$ Card.inZoneStack+Red,Card.inZoneStack+Green,Permanent.Red,Permanent.Green | TgtZone$ Battlefield,Stack | Origin$ Battlefield,Stack | Destination$ Library | DestinationAlternative$ Library | LibraryPositionAlternative$ -1 | AlternativeDecider$ TargetedOwner | SpellDescription$ Text.\nOracle:Text.";
    let red = SPELL.replace("ManaCost:0", "ManaCost:R");
    let green = "Name:Test Vale Elk\nManaCost:G\nTypes:Creature Elk\nPT:1/2\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[&red, CARD, green, wind], &[]),
        296,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 5);
    sc.library(B, "Forest", 5);
    sc.card(A, Zone::Battlefield, "Mountain");
    let elk = sc.card(A, Zone::Battlefield, "Test Vale Elk");
    sc.card(A, Zone::Battlefield, "Test Highbank Fox");
    sc.card(A, Zone::Hand, "Test Highbank Fox");
    sc.card(A, Zone::Hand, "Test Glimmer Pond");
    sc.card(B, Zone::Hand, "Test Set Aside");
    let mut s = Script::new(sc.build());
    s.cast("Test Highbank Fox").cast("Test Glimmer Pond").pay();
    let red_spell = s.st.stack.last().unwrap().id;
    s.pass().cast("Test Set Aside");
    assert_eq!(s.options().len(), 2);
    for id in [red_spell, elk] {
        assert!(s.options().contains(&OptionDesc::Target {
            target: Target::Object(id)
        }));
    }
    s.target_object(elk).pass_all();
    assert_eq!(s.who(), A);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(
        s.name(*s.st.zones.libraries[0].last().unwrap()),
        "Test Vale Elk"
    );
    assert_eq!(s.st.stack.len(), 2);
}
