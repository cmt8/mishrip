//! D-1769. Amount and payment precede a private, mandatory choice.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, PlayerId, Primitive, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Scholar";
const SCHOLAR: &str = "Name:Test Glass Scholar\nManaCost:3\nTypes:Legendary Planeswalker\nLoyalty:2\n\
A:AB$ ChooseNumber | Cost$ SubCounter<1/LOYALTY> | Planeswalker$ True | Defined$ You | ChooseAnyNumber$ True | ListTitle$ payment | SubAbility$ Look | SpellDescription$ Text.\n\
SVar:Look:DB$ Dig | DigNum$ Y | ChangeNum$ 1 | RestRandomOrder$ True | UnlessCost$ Y | UnlessPayer$ You | UnlessSwitched$ True\n\
SVar:Y:Count$ChosenNumber\nOracle:Text.";
const STONE: &str = "Name:Test Radiant Stone\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ CantCastNonArtifactSpells | SpellDescription$ Text.\nOracle:Text.";
const WELL: &str = "Name:Test Sealed Well\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ U | RestrictValid$ CostContainsX | SpellDescription$ Text.\nOracle:Text.";
const BREAK: &str = "Name:Test Glass Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";

fn activate(lands: usize, loyalty: u32) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCHOLAR, STONE, WELL, BREAK], &[]),
        1769,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 8);
    if lands > 0 {
        sc.library(A, "Swamp", lands);
    }
    let walker = sc.card(A, Battlefield, NAME);
    sc.counters(walker, CounterKind::LOYALTY, loyalty);
    sc.cards(
        A,
        Battlefield,
        &["Test Radiant Stone", "Test Sealed Well", "Island", "Forest"],
    );
    sc.card(B, Hand, "Test Glass Break");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(
        text.contains("any amount of mana") && text.contains("random order"),
        "{text}"
    );
    s.activate(NAME);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s
}

#[test]
fn a_departed_planeswalker_still_allows_payment_and_the_private_choice() {
    let mut s = activate(7, 1);
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 3 });
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Number(4)).is_err());
    assert_eq!(s.st.state_hash(), hash);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.respond(Response::Number(3)).pay();
        assert_eq!(g.kind(), ChoiceKind::ChooseCards);
        assert_eq!(g.options().len(), 3);
        assert_eq!(g.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert!(g.decision().validate(&Response::Pick(Vec::new())).is_err());
        assert!(player_view(&g.st, B).decision.is_none());
        assert!(player_view(&g.st, B).revealed.is_empty());
        let untouched = g.st.zones.libraries[0][..4].to_vec();
        g.respond(Response::Pick(vec![1]));
        assert_eq!(g.st.zones.hands[0].len(), 1);
        assert_eq!(g.st.zones.libraries[0].len(), 6);
        assert_eq!(&g.st.zones.libraries[0][2..], &untouched);
        assert_eq!(
            g.count(|e| matches!(
                e,
                Event::Drew { .. } | Event::Shuffled { .. } | Event::Revealed { .. }
            )),
            0
        );
        assert!(
            g.st.object(g.find(A, Battlefield, "Test Radiant Stone").unwrap())
                .tapped
        );
        assert!(
            !g.st
                .object(g.find(A, Battlefield, "Test Sealed Well").unwrap())
                .tapped
        );
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}

#[test]
fn payment_tracks_mana_available_after_responses_and_zero_skips_the_look() {
    let mut s = activate(5, 2);
    s.pass()
        .cast("Test Glass Break")
        .target("Forest")
        .pass_all()
        .pass_all();
    assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
    s.respond(Response::Number(0));
    assert!(s.st.zones.hands[0].is_empty());
    assert!(s.st.stack.is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAtLibrary { .. } | Event::LookedAt { .. })),
        0
    );
}

#[test]
fn paying_more_than_library_size_takes_only_what_exists() {
    for size in [0, 1, 2] {
        let mut s = activate(size, 2);
        s.pass_all().respond(Response::Number(3)).pay();
        if size > 1 {
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), size);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.zones.hands[0].len(), usize::from(size > 0));
        assert_eq!(
            s.count(|e| matches!(e, Event::DrewFromEmptyLibrary { .. })),
            0
        );
    }
}

#[test]
fn require_a_single_shared_number_and_an_exact_dig() {
    assert!(forge_test_blockers(SCHOLAR).is_empty());
    assert!(
        forge_test_blockers(
            &SCHOLAR
                .replace("$ Y |", "$ X |")
                .replace("SVar:Y", "SVar:X")
        )
        .is_empty()
    );
    for (old, new) in [
        ("UnlessPayer$ You", "UnlessPayer$ Opponent"),
        ("UnlessCost$ Y", "UnlessCost$ X"),
        ("RestRandomOrder$ True", "RestRandomOrder$ False"),
        ("ChangeNum$ 1", "ChangeNum$ 2"),
        ("Count$ChosenNumber", "Count$xPaid"),
    ] {
        assert!(
            !forge_test_blockers(&SCHOLAR.replace(old, new)).is_empty(),
            "{new}"
        );
    }
}
