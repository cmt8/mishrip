//! Keep library choices private when an effect puts a creature onto the battlefield attacking.

use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response,
    client::{EventView, Seat},
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const SCOUT: &str = "Name:Test West Scout\nManaCost:2\nTypes:Creature Scout\nPT:2/2\n\
 T:Mode$ Attacks | ValidCard$ Creature.nonElf+YouCtrl | TriggerZones$ Battlefield | Execute$ Show | TriggerDescription$ Text.\n\
 SVar:Show:DB$ Dig | DigNum$ 3 | ChangeValid$ Creature.Elf | Optional$ True | ChangeNum$ 1 | DestinationZone$ Battlefield | Attacking$ True | Tapped$ True | Reveal$ False | RestRandomOrder$ True | RememberChanged$ True | SubAbility$ Aid\n\
 SVar:Aid:DB$ Pump | KW$ Indestructible | Defined$ Remembered | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:Look at the top three cards. You may put an Elf onto the battlefield tapped and attacking. It gains indestructible until end of turn. Put the others on the bottom in a random order.";
const RIDER: &str = "Name:Test West Rider\nManaCost:3\nTypes:Creature Knight\nPT:2/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Pick | TriggerDescription$ Text.\n\
 SVar:Pick:DB$ Dig | DigNum$ 3 | ChangeValid$ Creature.cmcLE2 | Optional$ True | DestinationZone$ Battlefield | Tapped$ True | Attacking$ True | RestRandomOrder$ True\n\
 Oracle:Look at the top three cards. You may put a small creature onto the battlefield tapped and attacking. Put the others on the bottom in a random order.";
const ALLY: &str = "Name:Test Brass Ally\nManaCost:2\nTypes:Creature Elf\nPT:3/3\n\
 T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Tip | TriggerDescription$ Text.\n\
 SVar:Tip:DB$ GainLife | LifeAmount$ 4\nOracle:Text.";
const RUNNER: &str = "Name:Test West Runner\nManaCost:1\nTypes:Creature Scout\nPT:1/1\nOracle:";
const BAN: &str = "Name:Test Frost Fence\nManaCost:1\nTypes:Artifact\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Origin$ Graveyard,Library | Destination$ Battlefield | ValidLKI$ Creature.Other | Prevent$ True | Layer$ CantHappen\nOracle:Text.";

const CALLER: &str = "Name:Test East Horn\nManaCost:4\nTypes:Creature Ox\nPT:2/4\n\
T:Mode$ Attacks | ValidCard$ Card.Self | TriggerZones$ Battlefield | Execute$ Open | TriggerDescription$ Text.\n\
SVar:Open:DB$ DigUntil | Valid$ Creature | FoundDestination$ Battlefield | Tapped$ True | Attacking$ True | RevealedDestination$ Library | RevealedLibraryPosition$ -1 | RevealRandomOrder$ True\n\
Oracle:Whenever this creature attacks, reveal cards until you reveal a creature card. Put that card onto the battlefield tapped and attacking and the rest on the bottom in a random order.";
fn scene() -> Scenario {
    for script in [SCOUT, RIDER, ALLY, BAN, CALLER] {
        assert_eq!(
            forge_test_blockers(script),
            Vec::<String>::new(),
            "{script}"
        );
    }
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SCOUT, RIDER, ALLY, BAN, RUNNER, CALLER], &[]),
        1250,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn cr_508_4_choose_a_new_defender_without_attacking_triggers_and_grant_only_the_entrant() {
    for with_bonus in [false, true] {
        let mut sc = scene();
        let source = sc.card(
            A,
            Battlefield,
            if with_bonus {
                "Test West Scout"
            } else {
                "Test West Rider"
            },
        );
        let attacker = if with_bonus {
            sc.tapped(source);
            sc.card(A, Battlefield, "Test West Runner")
        } else {
            source
        };
        let card = sc.card(A, Library, "Test Brass Ally");
        sc.card(A, Library, "Test West Rider");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("top three cards")
                && text.contains("tapped and attacking")
                && text.contains("random order"),
            "{text}"
        );
        assert_eq!(
            text.contains("gains indestructible until end of turn"),
            with_bonus,
            "{text}"
        );
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker,
                    defender: B,
                }
            })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::Card { card }]);
        assert!(player_view(&s.st, B).decision.is_none());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        s.respond(Response::Pick(vec![0]));
        let ally = s.find(A, Battlefield, "Test Brass Ally").unwrap();
        assert_ne!(ally, card);
        assert!(s.st.object(ally).tapped);
        assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: ally });
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pick("attack elsewhere", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: ally,
                    defender: C,
                }
            });
            assert!(g.st.stack.is_empty());
            assert_eq!(
                g.count(|e| matches!(
                    e,
                    Event::LibraryArranged {
                        player: A,
                        bottom: 2,
                        ..
                    }
                )),
                1
            );
            assert_eq!(chars(&g.st, ally).has(Keyword::Indestructible), with_bonus);
            assert!(!chars(&g.st, source).has(Keyword::Indestructible));
            for _ in 0..24 {
                if g.st.turn.active != A {
                    break;
                }
                g.pass_all();
            }
            assert_eq!(g.st.player(C).life, 37);
            assert!(!chars(&g.st, ally).has(Keyword::Indestructible));
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
        assert_eq!(saved.events, &s.events[mark..]);
    }
}

#[test]
fn cr_701_20e_a_private_miss_and_decline_are_indistinguishable_and_a_prohibition_removes_the_choice()
 {
    let mut histories = Vec::new();
    for (name, banned) in [
        ("Forest", false),
        ("Test Brass Ally", false),
        ("Test Brass Ally", true),
    ] {
        let mut sc = scene();
        let lead = sc.card(A, Battlefield, "Test West Scout");
        if banned {
            sc.card(B, Battlefield, "Test Frost Fence");
        }
        sc.card(A, Library, name);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.pass_all()
            .pick("attack", |_, o| {
                *o == OptionDesc::Attack {
                    attacker: lead,
                    defender: B,
                }
            })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), usize::from(name != "Forest" && !banned));
        if !banned {
            histories.push(EventView::new(&start, Seat::Spectator).redact(&s.events));
        }
        s.respond(Response::Pick(vec![]));
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::LibraryArranged {
                    player: A,
                    bottom: 3,
                    ..
                }
            )),
            1
        );
        assert!(s.find(A, Battlefield, "Test Brass Ally").is_none());
        assert!(!chars(&s.st, lead).has(Keyword::Indestructible));
    }
    assert_eq!(histories[0], histories[1]);
}

#[test]
fn reject_changed_destinations_reveal_and_broken_bindings() {
    for bad in [
        SCOUT.replace("Attacking$ True", "Attacking$ TriggeredDefender"),
        SCOUT.replace("and attacking.", "and attacking that player."),
        SCOUT.replace("Reveal$ False", "Reveal$ True"),
        SCOUT.replace("Reveal$ False", "Reveal$ X"),
        SCOUT.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SCOUT.replace("Tapped$ True", "Tapped$ False"),
        SCOUT.replace("RememberChanged$ True | ", ""),
        RIDER.replace("Mode$ Attacks", "Mode$ Blocks"),
        RIDER.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
        RIDER.replace("Creature.cmcLE2", "Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// Public reveal, mandatory match, independent defender.
#[test]
fn first_revealed_creature_joins_and_the_nonmatches_stay_public_through_entry() {
    let mut sc = scene();
    let src = sc.card(A, Battlefield, "Test East Horn");
    let prior = sc.card(A, Library, "Test West Runner");
    let ally = sc.card(A, Library, "Test Brass Ally");
    let nonmatches = sc.cards(A, Library, &["Island", "Mountain"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(src)).join(" ");
    assert!(
        text.contains("until you reveal a creature card") && text.contains("tapped and attacking"),
        "{text}"
    );
    s.pass_all()
        .pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { defender: B, .. })
        })
        .pass_all();
    assert_eq!(
        s.count(
            |e| matches!(e,Event::Revealed{cards,..} if cards==&[nonmatches[1],nonmatches[0],ally])
        ),
        1
    );
    let entered = s.find(A, Battlefield, "Test Brass Ally").unwrap();
    assert!(s.st.object(entered).tapped);
    assert_eq!(s.kind(), ChoiceKind::ChooseDefender { attacker: entered });
    assert_eq!(player_view(&s.st, C).revealed.len(), 2);
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.pick("attack a different player", |_, o| {
        matches!(o, OptionDesc::Attack { defender: C, .. })
    });
    assert!(s.st.stack.is_empty());
    assert!(player_view(&s.st, C).revealed.is_empty());
    let lib = s.st.zones.list(Library, A);
    assert_eq!(lib.last(), Some(&prior));
    assert!(nonmatches.iter().all(|c| lib[..2].contains(c)));
    for _ in 0..24 {
        if s.st.turn.active != A {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.player(C).life, 37);
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn a_prohibited_mandatory_match_and_no_match_have_different_remainders() {
    for found in [true, false] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test East Horn");
        sc.card(B, Battlefield, "Test Frost Fence");
        let card = found.then(|| sc.card(A, Library, "Test Brass Ally"));
        sc.cards(A, Library, &["Island", "Mountain"]);
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            })
            .pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(A, Battlefield, "Test Brass Ally").is_none());
        assert_eq!(
            s.count(
                |e| matches!(e,Event::LibraryArranged{bottom,..} if *bottom==if found{2}else{10})
            ),
            1
        );
        if let Some(id) = card {
            assert_eq!(s.st.zones.list(Library, A).last(), Some(&id));
            assert_eq!(
                s.count(|e| matches!(e,Event::NoLongerRevealed{cards} if cards.contains(&id))),
                1
            );
        }
    }
}

#[test]
fn reject_unrelated_attack_instructions() {
    for bad in [
        CALLER.replace("Tapped$ True", "Tapped$ False"),
        CALLER.replace("Attacking$ True", "Attacking$ False"),
        CALLER.replace(
            "Mode$ Attacks | ValidCard$ Card.Self",
            "Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You",
        ),
        CALLER.replace("attacking and", "attacking that opponent and"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// A direct attack fixes both the threshold and the destination.
const CUB:&str="Name:Test Forest Kit
ManaCost:1
Types:Creature Cat
PT:1/2
T:Mode$ Attacks | ValidCard$ Card.Self | Attacked$ Player.controlsLand_GE8 | Execute$ Seek | TriggerDescription$ Text.
SVar:Seek:DB$ Dig | DigNum$ 8 | ChangeNum$ 1 | Optional$ True | Reveal$ False | ChangeValid$ Creature | DestinationZone$ Battlefield | Tapped$ True | Attacking$ DefendingPlayer | RestRandomOrder$ True
Oracle:Whenever this creature attacks a player who controls eight or more lands, look at the top eight cards of your library. You may put a creature card from among them onto the battlefield tapped and attacking that player. Put the rest on the bottom of your library in a random order.";
const WALKER: &str = "Name:Test Forest Warden\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Forest Clearing\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land,Creature | SpellDescription$ Text.\nOracle:Text.";
fn kit(lands: usize, walker: bool) -> Script {
    assert!(
        forge_test_blockers(CUB).is_empty(),
        "{:?}",
        forge_test_blockers(CUB)
    );
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[CUB, ALLY, WALKER, REMOVE], &[]),
        1544,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.card(A, Library, "Test Brass Ally");
    sc.cards(A, Hand, &["Test Forest Clearing"; 2]);
    let attacker = sc.card(A, Battlefield, "Test Forest Kit");
    let planeswalker = sc.card(B, Battlefield, "Test Forest Warden");
    sc.counters(planeswalker, card_model::CounterKind::LOYALTY, 5);
    sc.cards(B, Battlefield, &vec!["Plains"; lands]);
    sc.cards(C, Battlefield, &["Island"; 10]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(attacker)).join(" ");
    assert!(
        text.contains("a player who controls eight or more lands")
            && text.contains("attacking that player"),
        "{text}"
    );
    let option = if walker {
        OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        }
    } else {
        OptionDesc::Attack {
            attacker,
            defender: B,
        }
    };
    s.pass_all().pick("attack", |_, o| *o == option);
    s
}
#[test]
fn only_a_direct_attack_on_a_player_with_enough_lands_qualifies() {
    assert!(kit(7, false).st.stack.is_empty());
    assert!(kit(9, true).st.stack.is_empty());
    let mut s = kit(9, false);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    s.respond(Response::Pick(vec![]));
    assert!(s.find(A, Battlefield, "Test Brass Ally").is_none());
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::LibraryArranged {
                player: A,
                bottom: 8,
                ..
            }
        )),
        1
    );
}
#[test]
fn removing_the_attacker_and_a_land_does_not_change_the_player_or_make_the_look_public() {
    let mut s = kit(8, false);
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Forest Clearing").target("Plains").pass_all();
    s.cast("Test Forest Clearing")
        .target("Test Forest Kit")
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 1);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut loaded] {
        g.respond(Response::Pick(vec![0]));
        let ally = g.find(A, Battlefield, "Test Brass Ally").unwrap();
        assert!(g.st.object(ally).tapped);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        let info =
            g.st.combat
                .as_ref()
                .unwrap()
                .attackers
                .iter()
                .find(|a| a.attacker == ally)
                .unwrap();
        assert_eq!(info.defender, B);
        assert!(info.planeswalker.is_none() && info.battle.is_none());
        assert!(g.st.stack.is_empty());
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::LibraryArranged {
                    player: A,
                    bottom: 7,
                    ..
                }
            )),
            1
        );
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}
#[test]
fn reject_public_looks_missing_defenders_and_wrong_attack_destinations() {
    for bad in [
        CUB.replace("Reveal$ False", "Reveal$ True"),
        CUB.replace("Attacking$ DefendingPlayer", "Attacking$ True"),
        CUB.replace(" | Attacked$ Player.controlsLand_GE8", ""),
        CUB.replace("Player.controlsLand_GE8", "Planeswalker"),
        CUB.replace("Player.controlsLand_GE8", "Player.controlsLand_GEX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
