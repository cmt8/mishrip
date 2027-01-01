//! D-1835. CR 614.12–13. Land sacrifices before entry.
use ai::HeuristicAgent;
use card_model::describe::rules_text;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Sunken Harbor";
const HARBOR:&str="Name:Test Sunken Harbor
ManaCost:no cost
Types:Land
A:AB$ Mana | Cost$ T | Produced$ U | SpellDescription$ Text.
R:Event$ Moved | Destination$ Battlefield | ValidCard$ Card.Self | ReplaceWith$ Choose | Description$ Text.
SVar:Choose:DB$ Sacrifice | SacValid$ Island | Defined$ You | RememberSacrificed$ True | SubAbility$ Sink
SVar:Sink:DB$ ChangeZone | Origin$ All | Destination$ Graveyard | Defined$ ReplacedCard | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ0 | SubAbility$ Sail
SVar:Sail:DB$ ChangeZone | Origin$ All | Destination$ Battlefield | Defined$ ReplacedCard | ConditionCheckSVar$ Paid | ConditionSVarCompare$ EQ1 | SubAbility$ End
SVar:End:DB$ Cleanup | ClearRemembered$ True
SVar:Paid:Remembered$Amount
Oracle:Text.";
const SAFE: &str = "Name:Test Floating Island\nManaCost:no cost\nTypes:Land Island\nS:Mode$ CantSacrifice | ValidCard$ Card.Self | Description$ Text.\nOracle:Text.";
const RISE: &str = "Name:Test High Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Land.YouOwn | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Imitate\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Land | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Morning Sky\nManaCost:2\nTypes:Enchantment\n\
 R:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card | ReplaceWith$ Send | Description$ Text.\n\
 SVar:Send:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\n\
 Oracle:If a card or token would be put into a graveyard from anywhere, exile it instead.";
fn double() -> String {
    HARBOR
        .replace(
            "SacValid$ Island",
            "SacValid$ Land.untapped | Amount$ 2 | StrictAmount$ True",
        )
        .replace("EQ0", "LT2")
        .replace("EQ1", "GE2")
}
fn scene(script: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[script, SAFE, RISE, COPY, EXILE], &[]),
        1835,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn play(mut sc: Scenario) -> Script {
    let card = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.pick("play harbor", |_, o| *o == OptionDesc::PlayLand { card });
    s
}
#[test]
fn sacrifice_is_mandatory_and_only_legal_lands_you_control_are_offered() {
    let mut sc = scene(HARBOR);
    let island = sc.card(A, Battlefield, "Island");
    sc.tapped(island);
    sc.card(A, Battlefield, "Test Floating Island");
    sc.card(A, Battlefield, "Forest");
    sc.card(B, Battlefield, "Island");
    let mut s = play(sc);
    assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("sacrifice an Island instead") && !text.contains("you may"),
        "{text}"
    );
    assert_eq!(s.options(), [OptionDesc::Card { card: island }]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    assert!(s.find(A, Battlefield, NAME).is_none());
    s.respond(Response::Pick(vec![0]));
    assert!(s.find(A, Battlefield, NAME).is_some());
    let paid = s.find(A, Graveyard, "Island").unwrap();
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed{player,object} if *player==A && *object==paid)),
        1
    );
}
#[test]
fn an_unpaid_land_never_enters_and_uses_the_land_play() {
    let mut sc = scene(&HARBOR.replace("SacValid$ Island", "SacValid$ Island.untapped"));
    let tapped = sc.card(A, Battlefield, "Island");
    sc.tapped(tapped);
    sc.card(A, Hand, "Swamp");
    let s = play(sc);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(!s.has(|_, o| matches!(o, OptionDesc::PlayLand { .. })));
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}
#[test]
fn never_sacrifice_a_partial_group() {
    let mut sc = scene(&double());
    sc.card(A, Battlefield, "Island");
    let tapped = sc.card(A, Battlefield, "Mountain");
    sc.tapped(tapped);
    let s = play(sc);
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.find(A, Battlefield, "Island").is_some());
}
#[test]
fn two_lands_are_sacrificed_together_even_if_they_end_up_in_exile() {
    let mut sc = scene(&double());
    sc.cards(
        A,
        Battlefield,
        &["Island", "Forest", "Swamp", "Test Morning Sky"],
    );
    let mut s = play(sc);
    assert_eq!(s.options().len(), 3);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 2, max: 2 });
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
    assert!(text.contains("sacrifice two untapped lands"), "{text}");
    let hash = s.st.state_hash();
    assert!(engine_core::step(&mut s.st, Response::Pick(vec![1])).is_err());
    assert_eq!(hash, s.st.state_hash());
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut bot = HeuristicAgent::new(910, s.st.catalog.clone());
    let answer = bot.decide(&player_view(&s.st, A), s.decision());
    for g in [&mut s, &mut resumed] {
        g.respond(answer.clone());
        assert_eq!(g.st.zones.exile.len(), 2);
        assert!(g.find(A, Battlefield, NAME).is_some());
    }
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    assert_eq!(s.st.state_hash(), resumed.st.state_hash());
}
#[test]
fn cannot_sacrifice_a_land_returning_simultaneously() {
    let mut sc = scene(HARBOR);
    sc.cards(A, Graveyard, &["Island", NAME]);
    sc.card(A, Hand, "Test High Tide");
    let mut s = Script::new(sc.build());
    s.cast("Test High Tide").pass_all();
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
}
#[test]
fn a_token_copy_also_needs_its_own_sacrifice() {
    for enough in [false, true] {
        let mut sc = scene(HARBOR);
        sc.card(B, Battlefield, NAME);
        sc.card(A, Hand, "Test Imitate");
        if enough {
            sc.card(A, Battlefield, "Island");
        }
        let mut s = Script::new(sc.build());
        s.cast("Test Imitate").target(NAME).pass_all();
        if enough {
            s.respond(Response::Pick(vec![0]));
        }
        assert_eq!(s.find(A, Battlefield, NAME).is_some(), enough);
        assert_eq!(
            s.count(|e| matches!(e, Event::Sacrificed { .. })),
            usize::from(enough)
        );
    }
}
#[test]
fn reject_optional_sacrifices_mismatched_thresholds_and_unchecked_costs() {
    for bad in [
        HARBOR.replace("SacValid$ Island", "SacValid$ Island | Optional$ True"),
        HARBOR.replace("Island", "Island.tapped"),
        HARBOR.replace(
            "ReplaceWith$",
            "ReplacementResult$ Unchecked | ReplaceWith$",
        ),
        HARBOR.replace("Defined$ You", "Defined$ Opponent"),
        HARBOR.replace("EQ0", "GE1"),
        HARBOR.replace("Remembered$Amount", "Number$1"),
        double().replace("StrictAmount$ True | ", ""),
        double().replace("GE2", "GE1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
