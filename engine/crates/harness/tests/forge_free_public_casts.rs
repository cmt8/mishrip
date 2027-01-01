//! D-877. One free cast during resolution, no continuing permission.
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OPEN: &str = "Name:Test Open Stacks\nManaCost:0\nTypes:Instant\n\
 A:SP$ Play | TgtZone$ Graveyard | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | ValidSA$ Spell | WithoutManaCost$ True | Optional$ True\nOracle:Text.";
const ARCHIVE: &str = "Name:Test Midnight Desk\nManaCost:3\nTypes:Artifact\n\
 T:Mode$ SpellCast | ValidActivatingPlayer$ Player.Opponent | ActivatorThisTurnCast$ EQ1 | TriggerZones$ Battlefield | Execute$ Top\n\
 SVar:Top:DB$ Dig | Defined$ TriggeredActivator | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Offer\n\
 SVar:Offer:DB$ Play | Defined$ Remembered | ValidSA$ Spell | Controller$ You | WithoutManaCost$ True | Optional$ True | ShowCardToActivator$ True | ConditionDefined$ Remembered | ConditionPresent$ Card.nonLand | ConditionCompare$ EQ1 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const SEEK: &str = "Name:Test Yellow Map\nManaCost:6 R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const NOTE: &str =
    "Name:Test New Entry\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const PAID: &str = "Name:Test Red Map\nManaCost:3 R\nTypes:Instant\nA:SP$ GainLife | Cost$ 3 R Discard<1/Card> | LifeAmount$ 3\nOracle:As an additional cost to cast this spell, discard a card.\\nGain 3 life.";
const PURGE: &str = "Name:Test Blank Page\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card\nOracle:Text.";
const STOP: &str = "Name:Test Crossout\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Text.";
const SPLIT: &str = "Name:Test Amber Ink\nManaCost:2 R\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3\nAlternateMode:Split\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Blue Ink\nManaCost:4 U\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const PAIR: &str = "Test Amber Ink // Test Blue Ink";
const LAND: &str = "Name:Test Western Dell\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\n\
 Name:Test Eastern Light\nManaCost:3 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[OPEN, ARCHIVE, SEEK, NOTE, PAID, PURGE, STOP, SPLIT, LAND],
            &[],
        ),
        877,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn choose(s: &mut Script, id: ObjectId) {
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(
        (s.who(), s.decision().prim.clone()),
        (A, Primitive::PickN { min: 0, max: 1 })
    );
    s.pick("free cast", |_, o| *o == OptionDesc::Card { card: id });
}

#[test]
fn cr_608_2b_target_an_opponents_card_mandatorily_and_recheck_the_same_object() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Open Stacks");
    sc.card(A, Graveyard, "Test Yellow Map");
    sc.card(B, Graveyard, "Test Midnight Desk");
    sc.card(B, Hand, "Test Blank Page");
    assert!(!Script::new(sc.build()).can_cast("Test Open Stacks"));
    let mut sc = scene();
    sc.card(A, Hand, "Test Open Stacks");
    sc.card(A, Graveyard, "Test Yellow Map");
    sc.card(B, Graveyard, "Test Midnight Desk");
    sc.card(B, Hand, "Test Blank Page");
    let first = sc.card(B, Graveyard, "Test New Entry");
    let second = sc.card(C, Graveyard, "Test Yellow Map");
    let mut s = Script::new(sc.build());
    s.cast("Test Open Stacks");
    assert_eq!(s.options().len(), 2);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    for id in [first, second] {
        assert!(s.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Object(id)
            }));
    }
    s.target_object(second)
        .pass()
        .cast("Test Blank Page")
        .target_object(second)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(C, Exile, "Test Yellow Map").is_some());
    assert!(s.find(B, Graveyard, "Test New Entry").is_some());
}

#[test]
fn cr_608_2g_an_optional_sorcery_at_instant_speed_has_the_normal_destination() {
    for action in ["decline", "cast", "counter"] {
        let mut sc = scene();
        sc.turn(B, Step::Upkeep);
        sc.card(A, Hand, "Test Open Stacks");
        let id = sc.card(B, Graveyard, "Test Yellow Map");
        sc.card(B, Hand, "Test Crossout");
        let mut s = Script::new(sc.build());
        s.pass()
            .pass()
            .cast("Test Open Stacks")
            .target_object(id)
            .pass_all();
        if action == "decline" {
            s.respond(Response::Pick(vec![]));
            assert_eq!(s.find(B, Graveyard, "Test Yellow Map"), Some(id));
            assert!(!s.can_cast("Test Yellow Map"));
            continue;
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            choose(g, id);
            assert_eq!(g.st.stack.len(), 1);
            assert_eq!(g.st.stack[0].controller, A);
            assert!(g.find(A, Graveyard, "Test Open Stacks").is_some());
            if action == "counter" {
                g.cast("Test Crossout").target("Test Yellow Map");
            }
            g.pass_all();
            assert_eq!(g.st.player(A).life, if action == "cast" { 44 } else { 40 });
            assert_ne!(g.find(B, Graveyard, "Test Yellow Map"), Some(id));
            assert!(g.find(B, Graveyard, "Test Yellow Map").is_some());
            assert!(g.st.zones.exile.is_empty());
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}

#[test]
fn cr_118_9_mandatory_discard_still_applies() {
    for pay in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, "Test Open Stacks");
        let id = sc.card(B, Graveyard, "Test Red Map");
        if pay {
            sc.card(A, Hand, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Open Stacks").target_object(id).pass_all();
        if pay {
            choose(&mut s, id);
            s.pay().respond(Response::Pick(vec![0])).pass_all();
            assert_eq!(s.st.player(A).life, 43);
            assert!(s.find(A, Graveyard, "Forest").is_some());
        } else {
            assert_eq!(s.kind(), ChoiceKind::Priority);
            assert_eq!(s.find(B, Graveyard, "Test Red Map"), Some(id));
        }
    }
}

#[test]
fn cr_709_3_a_graveyard_target_or_public_exile_can_offer_both_halves() {
    for target in [true, false] {
        let mut sc = scene();
        let id = if target {
            sc.card(A, Hand, "Test Open Stacks");
            sc.card(B, Graveyard, PAIR)
        } else {
            sc.card(A, Battlefield, "Test Midnight Desk");
            sc.card(B, Hand, "Test New Entry");
            sc.card(B, Library, PAIR)
        };
        let mut s = Script::new(sc.build());
        if target {
            s.cast("Test Open Stacks").target_object(id).pass_all();
        } else {
            s.pass().cast("Test New Entry").pass_all();
        }
        assert_eq!(s.who(), A);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.options().len(), 2);
        s.cast_face("Test Blue Ink").pass_all();
        assert_eq!(s.st.player(A).life, 45);
    }
}

#[test]
fn cr_603_2_the_first_spell_of_each_opponent_uses_their_library_and_checks_the_front() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Midnight Desk");
    sc.cards(B, Hand, &["Test New Entry"; 2]);
    sc.card(C, Hand, "Test New Entry");
    sc.card(B, Library, "Test Western Dell");
    sc.card(C, Library, "Test Yellow Map");
    let mut s = Script::new(sc.build());
    s.pass().cast("Test New Entry").pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(B, Exile, "Test Western Dell").is_some());
    s.pass_all().pass().cast("Test New Entry");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all().pass().pass().cast("Test New Entry").pass_all();
    let id = s.find(C, Exile, "Test Yellow Map").unwrap();
    choose(&mut s, id);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 44);
    assert_eq!(s.count(|e| matches!(e, Event::LookedAtLibrary { .. })), 0);
}

#[test]
fn no_other_visibility_grant_or_unhandled_replacement() {
    let grant = OPEN.replace("Optional$ True", "Optional$ True | ReplaceGraveyard$ Exile");
    assert!(forge_test_blockers(&grant).is_empty());
    for bad in [
        OPEN.replace("Optional$ True", "Optional$ False"),
        grant.replace("ReplaceGraveyard$ Exile", "ReplaceGraveyard$ Library"),
        grant.replace("Optional$ True", "Optional$ True | TargetMin$ 0"),
        OPEN.replace("Optional$ True", "Optional$ True | TargetMin$ 0"),
        OPEN.replace("TgtZone$ Graveyard", "TgtZone$ Library"),
        OPEN.replace("ValidSA$ Spell", "ValidSA$ Spell.cmcLE3"),
        ARCHIVE.replace("ShowCardToActivator$ True", "ShowCardToActivator$ False"),
        ARCHIVE.replace("DestinationZone$ Exile", "DestinationZone$ Hand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1540. Direct graveyard instructions can omit ValidSA. The
// difference between "cast" and "play" still matters for land faces.
const CHOIR: &str = "Name:Test Singing Chorus\nManaCost:5\nTypes:Creature Elemental\nPT:5/5\n\
A:AB$ Play | Cost$ W U B R G | TgtZone$ Graveyard | WithoutManaCost$ True | ValidTgts$ Elemental.YouCtrl | Optional$ True | SpellDescription$ Text.\nOracle:You may play target Elemental card from your graveyard without paying its mana cost.";
const ELEMENT: &str = "Name:Test Rain Spirit\nManaCost:7 U\nTypes:Creature Elemental\nPT:5/6\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Rain Coast\nManaCost:no cost\nTypes:Land\nOracle:";
const ENTRY: &str = "Name:Test Star Visitor\nManaCost:0\nTypes:Creature Sphinx\nPT:4/5\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Play | TgtZone$ Graveyard | WithoutManaCost$ True | ValidTgts$ Instant.OppOwn,Sorcery.OppOwn | Optional$ True\nOracle:When Test Star Visitor enters, you may cast target instant or sorcery card from an opponent's graveyard without paying its mana cost.";

fn choir() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[CHOIR, ELEMENT, ENTRY, SEEK, PURGE], &[]),
        1540,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(
        A,
        Battlefield,
        &[
            "Test Singing Chorus",
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
        ],
    );
    sc
}
#[test]
fn an_owned_elemental_allows_a_spell_or_an_available_land_play() {
    for action in ["land", "decline", "cast", "used", "away"] {
        let mut sc = choir();
        let id = sc.card(A, Graveyard, "Test Rain Spirit");
        sc.card(B, Graveyard, "Test Rain Spirit");
        sc.card(A, Graveyard, "Test Star Visitor");
        if action == "away" {
            sc.turn(B, Step::Upkeep);
        }
        if action == "used" {
            sc.st.players[0].lands_played_this_turn = 1;
        }
        let mut s = Script::new(sc.build());
        if action == "away" {
            s.pass();
        }
        s.activate("Test Singing Chorus");
        assert_eq!(s.options().len(), 1);
        s.target_object(id).pay().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        let land = OptionDesc::PlayLandFace { card: id, face: 1 };
        assert_eq!(
            s.options().contains(&land),
            !matches!(action, "used" | "away")
        );
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            match action {
                "land" => {
                    g.pick("play land", |_, o| *o == land);
                    assert_eq!(g.st.player(A).lands_played_this_turn, 1);
                    assert!(g.st.stack.is_empty());
                    assert!(
                        g.st.zones
                            .battlefield
                            .iter()
                            .any(|&id| g.name(id) == "Test Rain Coast")
                    );
                }
                "decline" => {
                    g.respond(Response::Pick(vec![]));
                    assert_eq!(g.find(A, Graveyard, "Test Rain Spirit"), Some(id));
                }
                _ => {
                    choose(g, id);
                    g.pass_all();
                    assert!(g.find(A, Battlefield, "Test Rain Spirit").is_some());
                }
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn a_free_opposing_spell_on_entry_rechecks_the_target_and_returns_to_its_owner() {
    for remove in [false, true] {
        let mut sc = choir();
        sc.card(A, Hand, "Test Star Visitor");
        sc.card(A, Hand, "Test Blank Page");
        sc.card(A, Graveyard, "Test Yellow Map");
        let target = sc.card(B, Graveyard, "Test Yellow Map");
        let mut s = Script::new(sc.build());
        s.cast("Test Star Visitor").pass_all();
        assert_eq!(s.options().len(), 1);
        s.target_object(target);
        if remove {
            s.cast("Test Blank Page")
                .target_object(target)
                .pass_all()
                .pass_all();
            assert!(s.st.stack.is_empty());
            assert!(s.find(B, Exile, "Test Yellow Map").is_some());
            assert_eq!(s.st.player(A).life, 20);
        } else {
            s.pass_all();
            choose(&mut s, target);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 24);
            assert!(s.find(B, Graveyard, "Test Yellow Map").is_some());
            assert!(s.st.zones.exile.is_empty());
        }
    }
}
#[test]
fn missing_spell_restrictions_require_matching_rules_text_and_exact_target_scope() {
    for bad in [
        CHOIR.replace("may play", "may cast"),
        CHOIR.replace("Elemental.YouCtrl", "Elemental.OppOwn"),
        ENTRY.replace("may cast", "may play"),
        ENTRY.replace("Optional$ True", "Optional$ False"),
        ENTRY.replace(
            "Instant.OppOwn,Sorcery.OppOwn",
            "Instant.YouCtrl,Sorcery.YouCtrl",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
