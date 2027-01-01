//! D-1614. See docs/rules-notes/d1614-behold-for-token.md.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Canopy Sage";
const SAGE:&str="Name:Test Canopy Sage
ManaCost:0
Types:Creature Human Druid
PT:2/2
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Offer | TriggerDescription$ Text.
SVar:Offer:AB$ Token | Cost$ Behold<1/Elf> | TokenScript$ test_branch
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Elf.YouCtrl | TriggerZones$ Battlefield | Execute$ Grow | TriggerDescription$ Text.
SVar:Grow:DB$ PutCounter | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ Fly
SVar:Fly:DB$ Animate | Defined$ Self | Types$ Elf | Keywords$ Flying
Oracle:You may behold an Elf. If you do, create a Branch token. Whenever an Elf you control enters, this creature gets a +1/+1 counter and becomes an Elf with flying until end of turn.";
const TOKEN: &str = "Name:Test Branch\nManaCost:no cost\nColors:colorless\nTypes:Artifact\nOracle:";
const ELF: &str =
    "Name:Test Canopy Scout\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nK:Shroud\nOracle:Shroud";
const MASK: &str = "Name:Test Moth\nManaCost:0\nTypes:Creature Shapeshifter\nPT:1/1\nK:Changeling\nOracle:Changeling";
const SHRINE: &str = "Name:Test Shrine\nManaCost:1\nTypes:Kindred Enchantment Elf\nOracle:";
const CUT: &str = "Name:Test Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[SAGE, ELF, MASK, SHRINE, CUT], &[("test_branch", TOKEN)]),
        1614,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Hand, NAME);
    sc.card(B, Hand, "Test Canopy Scout");
    sc.card(B, Battlefield, "Test Canopy Scout");
    sc
}
#[test]
fn only_the_selected_hand_card_is_revealed_and_the_choice_survives_source_departure() {
    let mut sc = scene();
    let elf = sc.card(A, Hand, "Test Canopy Scout");
    let mask = sc.card(A, Hand, "Test Moth");
    sc.card(A, Hand, "Test Fall");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .cast("Test Fall")
        .target(NAME)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(matches!(s.kind(),ChoiceKind::Behold(kind) if kind.name()=="Elf"));
    let prompt = harness::text::decision_prompt(&player_view(&s.st, A), s.decision());
    assert!(prompt.contains("Elf") && prompt.contains("reveal") && prompt.contains("decline"));
    assert!(player_view(&s.st, B).decision.is_none());
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: elf },
            OptionDesc::Card { card: mask },
            OptionDesc::Decline
        ]
    );
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pick("behold", |_, o| *o == OptionDesc::Card { card: mask });
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{player:A,cards} if cards==&[mask])),
            1
        );
        assert_eq!(g.count(|e| matches!(e, Event::Revealed { .. })), 1);
        for id in [elf, mask] {
            assert_eq!(g.st.object(id).zone, Hand);
        }
        assert!(g.find(A, Battlefield, "Test Branch").is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn choose_a_permanent_without_targeting_revealing_or_moving_it() {
    for name in ["Test Canopy Scout", "Test Shrine"] {
        let mut sc = scene();
        let elf = sc.card(A, Battlefield, name);
        sc.card(A, Hand, "Test Moth");
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        assert_eq!(s.options()[0], OptionDesc::Card { card: elf });
        s.respond(Response::Pick(vec![0]));
        assert_eq!(s.st.object(elf).zone, Battlefield);
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert!(s.find(A, Battlefield, "Test Branch").is_some());
    }
}
#[test]
fn declining_is_private_with_or_without_a_qualifying_card() {
    for has in [false, true] {
        let mut sc = scene();
        sc.card(A, Hand, if has { "Test Canopy Scout" } else { "Forest" });
        let mut s = Script::new(sc.build());
        s.cast(NAME).pass_all().pass_all();
        assert!(matches!(s.kind(), ChoiceKind::Behold(_)));
        assert_eq!(s.options().len(), 1 + usize::from(has));
        assert!(player_view(&s.st, B).decision.is_none());
        s.pick("decline", |_, o| *o == OptionDesc::Decline);
        assert!(s.find(A, Battlefield, "Test Branch").is_none());
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    }
}
#[test]
fn a_later_entry_adds_a_counter_and_a_temporary_type_and_keyword() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Canopy Scout");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pass_all()
        .pass_all()
        .pick("decline", |_, o| *o == OptionDesc::Decline);
    let sage = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(sage)).join(" ");
    assert!(
        text.contains("you may behold an Elf") && text.contains("is also an Elf and has flying"),
        "{text}"
    );
    s.cast("Test Canopy Scout").pass_all().pass_all();
    let c = chars(&s.st, sage);
    assert!(c.has_subtype("Elf") && c.has_subtype("Human") && c.has(Keyword::Flying));
    assert_eq!(s.st.object(sage).counters_of(CounterKind::PlusOne), 1);
    for _ in 0..48 {
        if s.st.turn.active == B {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass();
            }
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]));
            }
            kind => panic!("{kind:?}"),
        }
    }
    assert_eq!(s.st.turn.active, B);
    let c = chars(&s.st, sage);
    assert!(!c.has_subtype("Elf") && c.has_subtype("Human") && !c.has(Keyword::Flying));
    assert_eq!(c.power, Some(3));
}
#[test]
fn reject_unsupported_costs_and_token_modifiers() {
    for bad in [
        SAGE.replace("Behold<1/", "Behold<2/"),
        SAGE.replace("Behold<1/Elf>", "Behold<1/Artifact>"),
        SAGE.replace(
            "TokenScript$ test_branch",
            "TokenScript$ test_branch | TokenAmount$ 2",
        ),
        SAGE.replace(
            "Origin$ Any | Destination$ Battlefield | Execute$ Offer",
            "Origin$ Hand | Destination$ Battlefield | Execute$ Offer",
        ),
    ] {
        let card = [("test".into(), bad.clone()), ("elf".into(), ELF.into())];
        let tokens = [("test_branch".into(), TOKEN.into())];
        let lib = card_db::forge::Library::build(&card, &tokens, None);
        assert!(
            lib.blocked
                .values()
                .flatten()
                .any(|why| why.contains("unsupported behold payment")),
            "{bad}"
        );
    }
}

const TRAIL:&str="Name:Test Green Trail
ManaCost:no cost
Types:Land
A:AB$ ChangeZone | Cost$ T PayLife<1> Sac<1/CARDNAME/this land> | Origin$ Library | Destination$ Battlefield | Tapped$ True | ChangeType$ Land.Basic | ChangeTypeDesc$ basic land | RememberChanged$ True | SubAbility$ Stand | SpellDescription$ Text.
SVar:Stand:DB$ Untap | Defined$ Remembered | UnlessCost$ Behold<1/Elf> | UnlessPayer$ You | UnlessSwitched$ True | SubAbility$ Finish
SVar:Finish:DB$ Cleanup | ClearRemembered$ True
Oracle:Search your library for a basic land card. You may behold an Elf. If you do, untap that land.";
fn trail_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[TRAIL, ELF, SHRINE, MASK], &[]),
        1512,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Library, "Test Canopy Scout");
    sc.card(A, Battlefield, "Test Green Trail");
    let old = sc.card(A, Battlefield, "Mountain");
    sc.tapped(old);
    sc.card(B, Battlefield, "Test Shrine");
    sc
}
fn fetch(s: &mut Script, find: bool) {
    s.activate("Test Green Trail").pay();
    assert!(s.find(A, Graveyard, "Test Green Trail").is_some());
    assert_eq!(s.st.player(A).life, 39);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 5);
    s.respond(Response::Pick(if find { vec![0] } else { Vec::new() }));
    assert_eq!(s.count(|e| matches!(e, Event::Shuffled { player: A })), 1);
    assert!(matches!(s.kind(),ChoiceKind::Behold(kind) if kind.name()=="Elf"));
    assert!(player_view(&s.st, B).decision.is_none());
}
#[test]
fn the_land_is_already_tapped_when_behold_is_offered_after_the_shuffle() {
    let mut sc = trail_scene();
    let elf = sc.card(A, Hand, "Test Canopy Scout");
    let shrine = sc.card(A, Battlefield, "Test Shrine");
    let moth = sc.card(A, Hand, "Test Moth");
    let mut s = Script::new(sc.build());
    let text =
        rules_text(s.st.card_def(s.find(A, Battlefield, "Test Green Trail").unwrap())).join(" ");
    assert!(
        text.contains("behold an Elf") && text.contains("untap that land"),
        "{text}"
    );
    fetch(&mut s, true);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Card { card: shrine },
            OptionDesc::Card { card: elf },
            OptionDesc::Card { card: moth },
            OptionDesc::Decline
        ]
    );
    let found = s.find(A, Battlefield, "Forest").unwrap();
    assert!(s.st.object(found).tapped);
    for pick in [None, Some(shrine), Some(moth), Some(elf)] {
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        replay.pick("behold", |_, o| {
            *o == pick.map_or(OptionDesc::Decline, |card| OptionDesc::Card { card })
        });
        assert!(replay.st.stack.is_empty());
        assert_eq!(replay.st.object(found).tapped, pick.is_none());
        assert!(
            replay
                .st
                .object(replay.find(A, Battlefield, "Mountain").unwrap())
                .tapped
        );
        assert!(!replay.st.object(shrine).tapped);
        assert_eq!(replay.st.object(elf).zone, Hand);
        let revealed = replay
            .events
            .iter()
            .filter_map(|e| match e {
                Event::Revealed { cards, player: A } => Some(cards.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if let Some(id) = pick.filter(|&id| id != shrine) {
            assert_eq!(revealed, [vec![id]]);
        } else {
            assert!(revealed.is_empty());
        }
    }
}
#[test]
fn failing_the_search_still_offers_behold_without_untapping_a_different_land() {
    for eligible in [true, false] {
        let mut sc = trail_scene();
        let card = sc.card(
            A,
            Hand,
            if eligible {
                "Test Canopy Scout"
            } else {
                "Forest"
            },
        );
        let mut s = Script::new(sc.build());
        fetch(&mut s, false);
        assert_eq!(s.options().len(), 1 + usize::from(eligible));
        s.pick("choose", |_, o| {
            *o == if eligible {
                OptionDesc::Card { card }
            } else {
                OptionDesc::Decline
            }
        });
        assert!(
            s.st.object(s.find(A, Battlefield, "Mountain").unwrap())
                .tapped
        );
        assert!(s.find(A, Battlefield, "Forest").is_none());
        assert!(s.st.stack.is_empty());
    }
}
#[test]
fn reject_beholding_for_a_different_player_or_an_unlinked_untap() {
    for bad in [
        TRAIL.replace("Behold<1/", "Behold<2/"),
        TRAIL.replace("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        TRAIL.replace("UnlessSwitched$ True", "UnlessSwitched$ False"),
        TRAIL.replace("Defined$ Remembered", "Defined$ Self"),
        TRAIL.replace("Tapped$ True", "Tapped$ False"),
        TRAIL.replace("Tapped$ True | ", ""),
        TRAIL.replace("Land.Basic", "Creature"),
    ] {
        assert!(!harness::forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
