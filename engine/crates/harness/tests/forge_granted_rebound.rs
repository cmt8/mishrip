//! D-1373. See docs/rules-notes/d1373-granted-rebound.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAGE:&str="Name:Test Returning Wizard
ManaCost:1
Types:Creature Wizard
PT:1/2
T:Mode$ SpellCast | ValidCard$ Instant.wasCastFromYourHand | TriggerZones$ Battlefield | ValidActivatingPlayer$ You | Execute$ Empower | TriggerDescription$ Text.
SVar:Empower:DB$ Pump | Defined$ TriggeredCard | KW$ Rebound | PumpZone$ Stack
Oracle:Text.";
const ROCK:&str="Name:Test Returning Stone
ManaCost:2
Types:Artifact
S:Mode$ Continuous | AddKeyword$ Rebound | Affected$ Instant.YouCtrl,Sorcery.YouCtrl | AffectedZone$ Stack | Description$ Text.
Oracle:Text.";
const GIFT: &str = "Name:Test Merit\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Demolition\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Stop\nManaCost:0\nTypes:Instant\nA:SP$ Counter | ValidTgts$ Card | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAGE, ROCK, GIFT, KILL, STOP], &[]),
        1373,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.card(A, Hand, "Test Merit");
    sc.cards(B, Hand, &["Test Demolition", "Test Stop"]);
    sc
}
#[test]
fn cr_603_7f_grant_survives_source_and_uses_the_spell_for_its_only_upkeep_cast() {
    for early in [false, true] {
        let mut sc = scene();
        let mage = sc.card(A, Battlefield, "Test Returning Wizard");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(mage)).join(" ");
        assert!(text.contains("that spell gains rebound"), "{text}");
        s.cast("Test Merit");
        let spell = s.st.stack[0].id;
        assert_eq!(s.st.stack.len(), 2);
        if !early {
            s.pass_all();
        }
        s.pass()
            .cast("Test Demolition")
            .target_object(mage)
            .pass_all();
        if early {
            s.pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.player(A).life, 44);
        let card = s.find(A, Exile, "Test Merit").unwrap();
        assert_eq!(s.st.delayed.len(), 1);
        assert_eq!(s.st.delayed[0].source, spell);
        assert_eq!(s.st.delayed[0].objects, [card]);
        for _ in 0..100 {
            if s.st.turn.active == A && s.st.turn.step == Step::Upkeep {
                break;
            }
            if s.kind() == ChoiceKind::Priority {
                s.pass();
            } else {
                s.respond(Response::Pick(vec![]));
            }
        }
        s.pass_all();
        assert_eq!(s.options(), &[OptionDesc::Card { card }]);
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Pick(vec![0])).pass_all();
            assert_eq!(g.st.player(A).life, 48);
            assert!(g.st.delayed.is_empty());
            assert!(g.find(A, Graveyard, "Test Merit").is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn cr_611_3_static_grant_must_still_apply_when_the_spell_resolves() {
    for removed in [false, true] {
        let mut sc = scene();
        let stone = sc.card(A, Battlefield, "Test Returning Stone");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(stone)).join(" ");
        assert!(text.contains("you control have rebound"), "{text}");
        s.cast("Test Merit");
        assert_eq!(s.st.stack.len(), 1);
        if removed {
            s.pass()
                .cast("Test Demolition")
                .target_object(stone)
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.delayed.len(), usize::from(!removed));
        assert_eq!(s.find(A, Exile, "Test Merit").is_some(), !removed);
    }
}
#[test]
fn cr_702_88c_two_grants_are_redundant_and_a_countered_spell_is_ineligible() {
    for counter in [true, false] {
        let mut sc = scene();
        sc.cards(
            A,
            Battlefield,
            &["Test Returning Wizard", "Test Returning Stone"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Merit");
        let spell = s.st.stack[0].id;
        if counter {
            s.pass().cast("Test Stop").target_object(spell).pass_all();
        }
        s.pass_all();
        if !counter {
            s.pass_all();
        }
        assert_eq!(s.st.delayed.len(), usize::from(!counter));
        assert_eq!(s.find(A, Graveyard, "Test Merit").is_some(), counter);
    }
}
#[test]
fn unsupported_zones_and_spell_types_stay_blocked() {
    for bad in [
        MAGE.replace("PumpZone$ Stack", "PumpZone$ Hand"),
        MAGE.replace(
            "Instant.wasCastFromYourHand",
            "Creature.wasCastFromYourHand",
        ),
        ROCK.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        ROCK.replace("Instant.YouCtrl,Sorcery.YouCtrl", "Creature.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2637. CR 603.7a,b, 701.20e, 702.88.
use card_model::CounterKind;
use engine_core::{Event, client::Seat, seat_view};
const WATCH_NAME: &str = "Test Autumn Mentor";
const WATCH: &str = "Name:Test Autumn Mentor\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
A:AB$ DelayedTrigger | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Stackable$ False | Mode$ SpellCast | ThisTurn$ True | ValidCard$ Instant.wasCastFromYourHand,Sorcery.wasCastFromYourHand | ValidActivatingPlayer$ You | Execute$ Again | SpellDescription$ Text.\n\
SVar:Again:DB$ Pump | Defined$ TriggeredCard | KW$ Rebound | PumpZone$ Stack\nOracle:Your next instant or sorcery spell from your hand this turn gains rebound.";
const LOOK_NAME: &str = "Test Autumn Scholar";
const LOOK: &str = "Name:Test Autumn Scholar\nManaCost:1\nTypes:Legendary Planeswalker Jace\nLoyalty:3\n\
A:AB$ PeekAndReveal | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | PeekAmount$ 1 | RevealValid$ Card.nonCreature+nonLand | RevealOptional$ True | RememberRevealed$ True | SubAbility$ Take | SpellDescription$ Text.\n\
SVar:Take:DB$ ChangeZone | Defined$ TopOfLibrary | Origin$ Library | Destination$ Hand | ConditionDefined$ Remembered | ConditionPresent$ Card.nonCreature+nonLand | ConditionCompare$ EQ1 | SubAbility$ Done\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:You may reveal a card.";
const FLASH: &str = "Name:Test Gift\nManaCost:0\nTypes:Instant\nK:Flashback:0\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Flashback {0}";
const PRIZE: &str = "Name:Test Reward\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
fn mentor(name: &str, loyalty: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WATCH, LOOK, FLASH, PRIZE, MAGE, GIFT, KILL, STOP], &[]),
        2637,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(A, Battlefield, name);
    sc.counters(id, CounterKind::LOYALTY, loyalty);
    sc
}
#[test]
fn the_hand_listener_survives_its_source_and_ignores_flashback_and_other_players() {
    let mut sc = mentor(WATCH_NAME, 2);
    sc.cards(A, Hand, &["Test Reward", "Test Merit"]);
    sc.card(A, Graveyard, "Test Gift");
    sc.card(B, Hand, "Test Merit");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, WATCH_NAME).unwrap())).join(" ");
    assert!(
        text.contains("from your hand this turn") && text.contains("gains rebound"),
        "{text}"
    );
    s.activate(WATCH_NAME).pay();
    assert!(s.find(A, Graveyard, WATCH_NAME).is_some());
    s.pass_all()
        .pass()
        .cast("Test Merit")
        .pay()
        .pass_all()
        .cast_with("Test Gift")
        .pay()
        .pass_all();
    assert_eq!(s.st.delayed.len(), 1);
    assert!(s.find(A, Exile, "Test Gift").is_some());
    s.cast("Test Reward").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(s.st.delayed.is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.cast("Test Merit").pay().pass_all().pass_all().pass_all();
        assert!(g.find(A, Graveyard, "Test Merit").is_some());
        let reward = g.find(A, Exile, "Test Reward").unwrap();
        assert_eq!(g.st.delayed.len(), 1);
        assert_eq!(g.st.delayed[0].objects, [reward]);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn the_watch_expires_and_a_countered_hand_spell_consumes_it() {
    for countered in [false, true] {
        let mut sc = mentor(WATCH_NAME, 3);
        sc.cards(A, Hand, &["Test Merit", "Test Reward"]);
        sc.card(B, Hand, "Test Stop");
        let mut s = Script::new(sc.build());
        s.activate(WATCH_NAME).pay().pass_all();
        if countered {
            s.cast("Test Reward")
                .pay()
                .pass()
                .cast("Test Stop")
                .target("Test Reward")
                .pay()
                .pass_all()
                .pass_all();
            assert!(s.find(A, Graveyard, "Test Reward").is_some());
        } else {
            s.pass_all().pass_all().pass();
            assert_eq!(s.st.turn.active, B);
        }
        assert!(s.st.delayed.is_empty());
        s.cast("Test Merit").pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Graveyard, "Test Merit").is_some());
    }
}
#[test]
fn look_privately_and_reveal_only_a_taken_match() {
    for (name, take) in [
        ("Test Merit", true),
        ("Test Merit", false),
        ("Forest", false),
        ("Test Returning Wizard", false),
    ] {
        let mut sc = mentor(LOOK_NAME, 3);
        let top = sc.card(A, Library, name);
        let mut s = Script::new(sc.build());
        s.activate(LOOK_NAME).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(name == "Test Merit"));
        for seat in [Seat::Player(B), Seat::Spectator] {
            let view = seat_view(&s.st, seat);
            assert!(view.decision.is_none() && view.revealed.is_empty());
        }
        s.respond(Response::Pick(if take { vec![0] } else { vec![] }));
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[top])),
            usize::from(take)
        );
        assert_eq!(s.st.zones.list(Library, A).last() == Some(&top), !take);
        assert_eq!(s.find(A, Hand, name).is_some(), take);
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    }
}
#[test]
fn reject_a_mismatched_look_or_nonhand_rebound_listener() {
    for bad in [
        LOOK.replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        LOOK.replace(
            "ConditionPresent$ Card.nonCreature+nonLand",
            "ConditionPresent$ Card",
        ),
        WATCH.replace("ThisTurn$ True | ", ""),
        WATCH.replace("Instant.wasCastFromYourHand", "Instant"),
        WATCH.replace(
            "ValidActivatingPlayer$ You",
            "ValidActivatingPlayer$ Opponent",
        ),
        WATCH.replace("PumpZone$ Stack", "PumpZone$ Battlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_emblem_only_forbids_opponents_noncreature_spells() {
    let owner = "Test Autumn Keeper";
    let ultimate = "Name:Test Autumn Keeper\nManaCost:2\nTypes:Legendary Planeswalker Jace\nLoyalty:3\n\
 A:AB$ Effect | Cost$ SubCounter<3/LOYALTY> | Name$ Emblem — Test Autumn Keeper | StaticAbilities$ Silence | Planeswalker$ True | Ultimate$ True | Stackable$ False | Duration$ Permanent | SpellDescription$ Text.\n\
 SVar:Silence:Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Opponent\nOracle:Text.";
    let fox = "Name:Test Grey Fox\nManaCost:0\nTypes:Creature Fox\nPT:1/1\nK:Flash\nOracle:Flash";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[ultimate, fox, GIFT], &[]),
        2637,
    );
    sc.turn(A, Step::PostcombatMain);
    let id = sc.card(A, Battlefield, owner);
    sc.counters(id, CounterKind::LOYALTY, 3);
    for p in [A, B, PlayerId(2)] {
        sc.library(p, "Forest", 4);
        sc.cards(p, Hand, &["Test Merit", "Test Grey Fox"]);
    }
    let mut s = Script::new(sc.build());
    s.activate(owner).pay().pass();
    assert!(s.can_cast("Test Merit"));
    s.pass().pass();
    assert!(!s.st.still_there(id));
    for p in [A, B, PlayerId(2)] {
        assert_eq!(s.who(), p);
        assert_eq!(s.can_cast("Test Merit"), p == A);
        assert!(s.can_cast("Test Grey Fox"));
        s.pass();
    }
}

#[test]
fn the_same_private_look_can_take_a_creature_instead() {
    let look = LOOK.replace("Card.nonCreature+nonLand", "Creature");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&look, MAGE], &[]),
        2637,
    );
    sc.turn(A, Step::PrecombatMain);
    let walker = sc.card(A, Battlefield, LOOK_NAME);
    sc.counters(walker, CounterKind::LOYALTY, 3);
    let top = sc.card(A, Library, "Test Returning Wizard");
    let mut s = Script::new(sc.build());
    s.activate(LOOK_NAME).pay().pass_all();
    assert_eq!(s.options(), &[OptionDesc::Card { card: top }]);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Hand, "Test Returning Wizard").is_some());
}
