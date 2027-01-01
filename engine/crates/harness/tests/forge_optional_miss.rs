//! D-1553. A public reveal and optional miss. CR 608.2, 701.20.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, client::Seat,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const LENS: &str = "Name:Test Rain Lens\nManaCost:1\nTypes:Artifact\n\
 A:AB$ Dig | Cost$ T | DigNum$ 1 | Reveal$ True | ChangeNum$ All | ChangeValid$ Creature.cmcLE2 | DestinationZone$ Hand | DestinationZone2$ Graveyard | DestZone2Optional$ True | SpellDescription$ Text.\n\
 Oracle:Reveal the top card of your library. If it's a creature card with mana value 2 or less, put it into your hand. Otherwise, you may put it into your graveyard.";
const HAT: &str = "Name:Test Rain Hat\nManaCost:1\nTypes:Artifact\nOracle:";
const CUB: &str = "Name:Test Rain Cub\nManaCost:1 G\nTypes:Creature Cat\nPT:2/2\nOracle:";
const LION: &str = "Name:Test Rain Lion\nManaCost:2 W\nTypes:Creature Cat\nPT:3/3\nOracle:";
const GIFTS: &str = "Name:Test Rain Gifts\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Token | TokenScript$ test_hat | TokenAmount$ PlayerCountOpponents$HasPropertycontrolsArtifact/Plus.1 | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[LENS, CUB, LION, GIFTS], &[("test_hat", HAT)]),
        1553,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [B, C] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Battlefield, "Test Rain Lens");
    sc
}

#[test]
fn only_a_miss_offers_to_move_the_visible_card_to_the_graveyard() {
    for name in ["Test Rain Lion", "Mountain"] {
        for put in [false, true] {
            let mut sc = scene();
            let next = sc.card(A, Library, "Test Rain Cub");
            let top = sc.card(A, Library, name);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(s.find(A, Battlefield, "Test Rain Lens").unwrap()))
                .join(" ");
            assert!(
                text.contains(
                    "put it into your hand. Otherwise, you may put it into your graveyard"
                ),
                "{text}"
            );
            s.activate("Test Rain Lens").pay().pass_all();
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
            assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
            assert_eq!(s.options(), [OptionDesc::Card { card: top }]);
            for seat in [Seat::Player(A), Seat::Player(B), Seat::Spectator] {
                assert_eq!(seat_view(&s.st, seat).revealed[0].id, top);
            }
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.respond(Response::Pick(if put { vec![0] } else { vec![] }));
                assert_eq!(g.kind(), ChoiceKind::Priority);
                assert!(seat_view(&g.st, Seat::Spectator).revealed.is_empty());
                assert_eq!(g.find(A, Graveyard, name).is_some(), put);
                assert_eq!(
                    g.st.zones.list(Library, A).last(),
                    Some(if put { &next } else { &top })
                );
                assert!(g.st.zones.list(Hand, A).is_empty());
            }
            assert_eq!(s.st.state_hash(), replay.st.state_hash());
        }
    }
}

#[test]
fn a_match_always_goes_to_hand_and_an_empty_library_does_nothing() {
    for hit in [true, false] {
        let mut sc = scene();
        if hit {
            sc.card(A, Library, "Mountain");
            sc.card(A, Library, "Test Rain Cub");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Rain Lens").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.find(A, Hand, "Test Rain Cub").is_some(), hit);
        assert_eq!(
            s.count(|e| matches!(e, Event::Revealed { .. })),
            usize::from(hit)
        );
        assert_eq!(s.st.zones.list(Library, A).len(), usize::from(hit));
        assert!(s.st.zones.list(Graveyard, A).is_empty());
    }
}

#[test]
fn one_extra_token_per_opponent_with_artifacts() {
    for opponents in 0..=2 {
        let mut sc = scene();
        for p in [B, C].into_iter().take(opponents) {
            sc.cards(p, Battlefield, &["Test Rain Lens"; 2]);
        }
        let spell = sc.card(A, Hand, "Test Rain Gifts");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains("number of opponents who control an artifact"),
            "{text}"
        );
        s.cast("Test Rain Gifts").pass_all();
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            opponents + 1
        );
    }
}
#[test]
fn refuse_unverified_or_mixed_optionality_and_unsupported_counts() {
    for bad in [
        LENS.replace("DestZone2Optional$ True", "DestZone2Optional$ False"),
        LENS.replace("ChangeNum$ All", "ChangeNum$ All | Optional$ True"),
        LENS.replace("Reveal$ True", "NoReveal$ True"),
        LENS.replace("DigNum$ 1", "DigNum$ 2"),
        LENS.replace("DestinationZone2$ Graveyard", "DestinationZone2$ Exile"),
        LENS.replace("you may put", "put"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    let gain = GIFTS.replace(
        "Token | TokenScript$ test_hat | TokenAmount",
        "GainLife | LifeAmount",
    );
    assert!(forge_test_blockers(&gain).is_empty());
    for bad in [
        gain.replace("controlsArtifact", "controlsCard"),
        gain.replace("Plus.1", "Plus.X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
