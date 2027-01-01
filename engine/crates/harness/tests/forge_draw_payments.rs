//! CR 118.12, 121.2–4, 603.5 and 608.2c–h.
//! See docs/rules-notes/d148-draw-payments.md.
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::{Battlefield, Graveyard, Hand};
use engine_core::{ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const NAME: &str = "Test Archivist";

fn creature(draw: &str, discard: &str, extra: &str) -> String {
    format!(
        "Name:{NAME}\nManaCost:0\nTypes:Creature Wizard\nPT:2/2\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Loot | TriggerDescription$ Text.\n\
        SVar:Loot:AB$ Discard | Cost$ Draw<{draw}/You> | Mode$ TgtChoose | Defined$ You | NumCards$ {discard}\n{extra}\nOracle:Text."
    )
}

fn setup(card: &str, library: usize) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[card], &[]),
        148,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.library(P, "Forest", library);
    sc.library(Q, "Island", 10);
    sc.card(P, Hand, NAME);
    sc.card(P, Hand, "Swamp");
    sc
}

fn begin(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    assert_eq!(s.who(), P);
    assert_eq!(draws(&s), 0);
    s
}

fn decide(s: &mut Script, take: bool) {
    let option = if take {
        OptionDesc::Accept
    } else {
        OptionDesc::Decline
    };
    s.pick("optional draw", |_, o| *o == option);
}

fn draws(s: &Script) -> usize {
    s.events
        .iter()
        .filter(|e| matches!(e, Event::Drew { player: P, .. }))
        .count()
}

// CR 603.5: the choice belongs to resolution. A redundant decider in the
// script cannot add another choice, even when its text says "if you do".
#[test]
fn one_choice_for_the_whole_ability() {
    let card=creature("2","1","").replace("Execute$ Loot | TriggerDescription$ Text.","Execute$ Loot | OptionalDecider$ You | TriggerDescription$ You may draw two cards. If you do, discard a card.");
    for yes in [false, true] {
        let mut s = begin(setup(&card, 5));
        let pending = save_json(&s.st);
        let mut loaded = load_json(&pending).unwrap();
        let response = Response::Pick(vec![usize::from(!yes)]);
        let step = engine_core::step(&mut loaded, response.clone()).unwrap();
        let start = s.events.len();
        s.respond(response);
        assert_eq!(s.st.state_hash(), loaded.state_hash());
        assert_eq!(step.truth, s.events[start..]);
        if yes {
            assert_eq!(draws(&s), 2);
            assert_eq!(s.kind(), ChoiceKind::Discard);
            assert_eq!(s.options().len(), 3);
            s.pick(
                "one of the new cards",
                |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Forest"),
            );
            assert!(s.find(P, Graveyard, "Forest").is_some());
        } else {
            assert_eq!(draws(&s), 0);
            assert!(
                !s.events
                    .iter()
                    .any(|e| matches!(e, Event::Discarded { .. }))
            );
        }
        assert_eq!(
            s.events
                .iter()
                .filter(|e| matches!(e, Event::MayChosen { .. }))
                .count(),
            1
        );
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.find(P, Hand, "Swamp").is_some());
    }
}

// CR 118.12: the choice to pay is what matters, even without a draw event.
#[test]
fn choosing_to_draw_zero_still_requires_the_discard() {
    let card = creature("X", "1", "SVar:X:Count$Valid Artifact.YouCtrl");
    let mut s = begin(setup(&card, 6));
    decide(&mut s, true);
    assert_eq!(draws(&s), 0);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(P, Graveyard, "Swamp").is_some());
}

#[test]
fn shared_x_sets_both_counts() {
    let card = creature("X", "X", "SVar:X:Count$CardPower");
    let mut s = begin(setup(&card, 4));
    decide(&mut s, true);
    assert_eq!(draws(&s), 2);
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert_eq!(s.options().len(), 3);
    s.respond(Response::Pick(vec![0, 2])).keep_graveyard_order();
    assert_eq!(
        s.events
            .iter()
            .filter(|e| matches!(e, Event::Discarded { player: P, .. }))
            .count(),
        2
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

// CR 121.3–4. An empty library does not remove the option to draw.
// The player finishes resolving the ability before state-based actions.
#[test]
fn empty_library_is_a_choice_and_the_discard_precedes_the_loss() {
    let card = creature("1", "1", "");
    let mut s = begin(setup(&card, 0));
    decide(&mut s, false);
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(!s.st.player(P).has_lost);
    let mut s = begin(setup(&card, 0));
    decide(&mut s, true);
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::DrewFromEmptyLibrary { player: P }))
    );
    assert_eq!(s.kind(), ChoiceKind::Discard);
    assert!(!s.st.player(P).has_lost);
    s.respond(Response::Pick(vec![0]));
    let discard = s
        .events
        .iter()
        .position(|e| matches!(e, Event::Discarded { player: P, .. }))
        .unwrap();
    let loss = s
        .events
        .iter()
        .position(|e| matches!(e, Event::PlayerLost { player: P, .. }))
        .unwrap();
    assert!(discard < loss);
}

// CR 608.2c: the condition tests the board when this link is reached.
// The optional payment gates that instruction alone.
#[test]
fn a_switched_cost_uses_only_its_link() {
    let card = "Name:Test Archivist\nManaCost:0\nTypes:Instant\n\
        A:SP$ GainLife | Defined$ You | LifeAmount$ 2 | SubAbility$ Loot | SpellDescription$ Text.\n\
        SVar:Loot:DB$ Discard | Defined$ You | Mode$ TgtChoose | NumCards$ 1 | UnlessCost$ Draw<1/You> | UnlessPayer$ You | UnlessSwitched$ True | ConditionPresent$ Land.YouCtrl | SubAbility$ Tail\n\
        SVar:Tail:DB$ LoseLife | Defined$ You | LifeAmount$ 1\nOracle:Text.";
    for (land, take) in [(false, false), (true, false), (true, true)] {
        let mut sc = setup(card, 5);
        if land {
            sc.card(P, Battlefield, "Forest");
        }
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all();
        if land {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            assert_eq!(s.st.player(P).life, 42);
            decide(&mut s, take);
            if take {
                assert_eq!(s.kind(), ChoiceKind::Discard);
                s.respond(Response::Pick(vec![0]));
            }
        }
        assert_eq!(draws(&s), usize::from(take));
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.player(P).life, 41);
    }
}

#[test]
fn other_payers_combined_and_activation_costs_stay_blocked() {
    let card = creature("1", "1", "");
    for bad in [
        card.replace("Draw<1/You>","Draw<1/Opponent>"),
        card.replace("Draw<1/You>","Draw<1/You> PayLife<1>"),
        card.replace("Draw<1/You>","Draw<1/You/more>"),
        card.replace("Execute$ Loot","Execute$ Loot | OptionalDecider$ Opponent"),
        "Name:Test Desk\nManaCost:1\nTypes:Artifact\nA:AB$ Discard | Cost$ Draw<1/You> | Mode$ TgtChoose | Defined$ You | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.".into(),
    ]{ assert!(!forge_test_blockers(&bad).is_empty(),"{bad}"); }
}
