//! D-2721. Filter a private look against the current creatures you control.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, client::Seat, player_view,
    seat_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Jade Scholar";
const SCHOLAR: &str = "Name:Test Jade Scholar\nManaCost:4\nTypes:Creature Elf Wizard\nPT:2/3\n\
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+!token,Card.Self | TriggerZones$ Battlefield | Execute$ Seek | TriggerDescription$ Text.\n\
SVar:Seek:DB$ Dig | DigNum$ N | ChangeNum$ 1 | Optional$ True | ChangeValid$ Card.Creature+!sharesCreatureTypeWith Valid Creature.YouCtrl | DestinationZone$ Hand | DestinationZone2$ Library | RestRandomOrder$ True\n\
SVar:N:TriggeredCard$CardManaCost\nOracle:Look at the top cards. You may reveal a creature card that doesn't share a creature type with a creature you control. Put the others back in a random order.";
const BIRD: &str = "Name:Test Mist Hawk\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:Text.";
const ELF: &str =
    "Name:Test Mist Guard\nManaCost:2\nTypes:Creature Elf Archer\nPT:2/2\nOracle:Text.";
const TWIN: &str = "Name:Test Twin\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const MANY: &str = "Name:Test All Shapes\nManaCost:3\nTypes:Creature Shapeshifter\nPT:3/3\nK:Changeling\nOracle:Changeling";
const NONE: &str = "Name:Test No Shape\nManaCost:2\nTypes:Creature\nPT:1/1\nOracle:Text.";
const KINDRED: &str = "Name:Test Bird Stone\nManaCost:1\nTypes:Kindred Artifact Bird\nOracle:Text.";
const KILL: &str = "Name:Test Frost Line\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SCHOLAR, BIRD, ELF, TWIN, MANY, NONE, KINDRED, KILL], &[]),
        2721,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Island", 8);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc
}
#[test]
fn self_entry_private_look_disqualifies_a_single_shared_type_and_reveals_only_the_pick() {
    let mut sc = scene();
    sc.card(A, Hand, NAME);
    sc.card(A, Battlefield, "Test Bird Stone");
    sc.card(B, Battlefield, "Test Mist Hawk");
    let below = sc.card(A, Library, "Forest");
    let seen = sc.cards(
        A,
        Library,
        &[
            "Test Mist Guard",
            "Test Mist Hawk",
            "Test All Shapes",
            "Test Bird Stone",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("doesn't share a creature type") && text.contains("random order"),
        "{text}"
    );
    s.cast(NAME).pay().pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options(), [OptionDesc::Card { card: seen[1] }]);
    assert!(player_view(&s.st, B).decision.is_none());
    assert!(seat_view(&s.st, Seat::Spectator).revealed.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Pick(vec![0]));
        assert!(g.find(A, Hand, "Test Mist Hawk").is_some());
        assert_eq!(
            g.count(|e| matches!(e,Event::Revealed{cards,..} if *cards==[seen[1]])),
            1
        );
        let remaining = g.st.zones.list(Library, A);
        assert_eq!(remaining.len(), 4);
        assert_eq!(remaining.last(), Some(&below));
        assert!(remaining[..3].iter().all(|id| seen.contains(id)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_typeless_card_shares_nothing_even_with_a_changeling_and_a_miss_is_still_private() {
    for no_type in [true, false] {
        let mut sc = scene();
        sc.card(A, Hand, NAME);
        sc.card(A, Battlefield, "Test All Shapes");
        let below = sc.card(A, Library, "Forest");
        sc.cards(A, Library, &["Island", "Test Mist Hawk", "Test Mist Guard"]);
        let last = sc.card(
            A,
            Library,
            if no_type {
                "Test No Shape"
            } else {
                "Test All Shapes"
            },
        );
        let mut s = Script::new(sc.build());
        s.cast(NAME).pay().pass_all().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(
            s.options().contains(&OptionDesc::Card { card: last }),
            no_type
        );
        assert_eq!(s.options().len(), usize::from(no_type));
        assert!(player_view(&s.st, B).decision.is_none());
        s.respond(Response::Pick(vec![]));
        assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
        assert_eq!(s.st.zones.list(Library, A).last(), Some(&below));
    }
}
#[test]
fn departed_entrant_supplies_mana_value_but_no_longer_excludes_its_type() {
    for kill in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Hand, &["Test Mist Hawk", "Test Frost Line"]);
        sc.cards(A, Library, &["Test No Shape", "Island"]);
        let bird = sc.card(A, Library, "Test Mist Hawk");
        let mut s = Script::new(sc.build());
        s.cast("Test Mist Hawk").pay().pass_all();
        if kill {
            s.cast("Test Frost Line")
                .target("Test Mist Hawk")
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(
            s.count(|e| matches!(e,Event::LookedAt{cards,..} if cards.len()==2)),
            1
        );
        assert_eq!(s.options().contains(&OptionDesc::Card { card: bird }), kill);
        assert_eq!(s.options().len(), usize::from(kill));
    }
}
#[test]
fn only_the_token_copys_own_ability_triggers_and_other_tokens_still_disqualify() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Mist Hawk");
    sc.cards(A, Hand, &["Test Twin", "Test Twin"]);
    sc.cards(
        A,
        Library,
        &["Test Mist Hawk", "Test Mist Guard", "Island", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Twin").target("Test Mist Hawk").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Twin").target(NAME).pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(
        s.count(|e| matches!(e,Event::LookedAt{cards,..} if cards.len()==4)),
        1
    );
    assert!(s.options().is_empty());
}
#[test]
fn alternate_scopes_and_destination_mismatches_stay_blocked() {
    for bad in [
        SCHOLAR.replace(
            "Creature.YouCtrl | Destination",
            "Creature.OppCtrl | Destination",
        ),
        SCHOLAR.replace("Optional$ True", "Optional$ False"),
        SCHOLAR.replace("ChangeNum$ 1", "ChangeNum$ 2"),
        SCHOLAR.replace("RestRandomOrder$ True", "RestRandomOrder$ False"),
        SCHOLAR.replace("DestinationZone$ Hand", "DestinationZone$ Exile"),
        SCHOLAR.replace("TriggeredCard$CardManaCost", "TriggeredCard$CardPower"),
        SCHOLAR.replace("doesn't share", "shares"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
