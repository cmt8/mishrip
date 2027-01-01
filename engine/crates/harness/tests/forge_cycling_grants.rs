//! D-1648. See docs/rules-notes/d1648-cycling-grants.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GRANT: &str = "Name:Test Mist Academy\nManaCost:2\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn | EffectZone$ Battlefield | AffectedZone$ Hand | AddKeyword$ Cycling:1 U | Description$ Text.\nOracle:Each creature card in your hand has cycling {1}{U}.";
const SPELL: &str = "Test Mist Academy";
const CRAB: &str = "Name:Test Blue Crab\nManaCost:4\nTypes:Creature Crab\nPT:3/4\nK:Cycling:3\nT:Mode$ Cycled | ValidCard$ Card.Self | Execute$ Heal | TriggerDescription$ Text.\nSVar:Heal:DB$ GainLife | LifeAmount$ 2\nOracle:Cycling {3}\\nWhen you cycle this card, you gain 2 life.";
const NAME: &str = "Test Blue Crab";
const CRAB2: &str =
    "Name:Test Silver Crab\nManaCost:1\nTypes:Artifact Creature Crab\nPT:1/2\nOracle:Text.";
const CHEAP: &str = "Name:Test Quick Wheel\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Card | ValidSpell$ Activated.Cycling | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Heat Wave\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const SEARCH: &str = "Name:Test Crab Beacon\nManaCost:4\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Crab | EffectZone$ Battlefield | AffectedZone$ Hand | AddKeyword$ TypeCycling:Crab:1 | Description$ Text.\nOracle:Each Crab card in each player's hand has crabcycling {1}.";

fn scene(grant: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[grant, SEARCH, CRAB, CRAB2, CHEAP, KILL], &[]),
        1648,
    );
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn granted(s: &Script, card: ObjectId) -> bool {
    s.options().iter().any(|o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==card&&ability.granted))
}
#[test]
fn multiple_instances_offer_their_own_costs_and_the_card_triggers() {
    let mut sc = scene(GRANT);
    sc.cards(A, Battlefield, &[SPELL, "Island", "Island", "Island"]);
    sc.card(A, Hand, "Test Heat Wave");
    let id = sc.card(A, Hand, NAME);
    sc.card(A, Library, "Swamp");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, SPELL).unwrap())).join(" ");
    assert!(
        text.contains("Each creature card in your hand has cycling {1}{U}"),
        "{text}"
    );
    assert!(granted(&s, id));
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id))
            .count(),
        2
    );
    assert!(player_view(&s.st, B).decision.is_none());
    s.pick("granted cycle",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==id&&ability.granted));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut loaded] {
        game.pay();
        assert!(game.find(A, Graveyard, NAME).is_some());
        assert_eq!(
            game.count(|e| matches!(e, Event::Cycled { player: A, .. })),
            1
        );
        assert_eq!(game.st.stack.len(), 2);
        game.cast("Test Heat Wave")
            .target(SPELL)
            .pass_all()
            .pass_all();
        assert_eq!(game.st.player(A).life, 42);
        game.pass_all();
        assert!(game.find(A, Hand, "Swamp").is_some());
    }
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
}

#[test]
fn a_discount_applies_only_to_an_eligible_hand_card_with_a_live_grant() {
    for (filter, part, eligible) in [
        ("Creature.YouOwn", "creature card", [true, true, false]),
        (
            "Card.Historic+YouOwn",
            "historic card",
            [false, true, false],
        ),
        ("Land.YouOwn", "land card", [false, false, true]),
    ] {
        let mut sc = scene(&GRANT.replace("Creature.YouOwn", filter));
        sc.cards(A, Battlefield, &["Test Quick Wheel", "Island", SPELL]);
        sc.cards(B, Battlefield, &["Island", "Island"]);
        let rival = sc.card(B, Hand, "Test Silver Crab");
        let ids = [NAME, "Test Silver Crab", "Forest"].map(|name| sc.card(A, Hand, name));
        sc.card(A, Hand, "Test Heat Wave");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Battlefield, SPELL).unwrap())).join(" ");
        assert!(text.contains(part), "{text}");
        assert_eq!(ids.map(|id| granted(&s, id)), eligible);
        s.pass();
        assert!(!granted(&s, rival));
        s.pass();
    }
    let mut sc = scene(GRANT);
    sc.cards(A, Battlefield, &[SPELL, "Island", "Island"]);
    sc.card(A, Hand, "Test Heat Wave");
    let crab = sc.card(A, Hand, "Test Silver Crab");
    let gone = sc.card(A, Graveyard, "Test Silver Crab");
    let live = sc.card(A, Battlefield, "Test Silver Crab");
    let mut s = Script::new(sc.build());
    assert!(granted(&s, crab));
    assert!(!granted(&s, gone) && !granted(&s, live));
    s.cast("Test Heat Wave").target(SPELL).pass_all();
    assert!(!granted(&s, crab));
}

#[test]
fn every_hand_receives_typecycling_and_only_the_searcher_sees_the_library() {
    for p in [A, B] {
        let mut sc = scene(GRANT);
        let giver = sc.card(A, Battlefield, "Test Crab Beacon");
        sc.card(p, Battlefield, "Island");
        let card = sc.card(p, Hand, "Test Silver Crab");
        let land = sc.card(p, Hand, "Island");
        sc.cards(p, Library, &["Swamp", NAME]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(giver)).join(" ");
        assert!(
            text.contains("Each Crab card in each player's hand has crabcycling {1}"),
            "{text}"
        );
        if p == B {
            s.pass();
        }
        assert!(granted(&s, card));
        assert!(!granted(&s, land));
        s.activate("Test Silver Crab").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 1);
        assert!(
            player_view(&s.st, if p == A { B } else { A })
                .decision
                .is_none()
        );
        s.respond(Response::Pick(vec![0]));
        assert!(s.find(p, Hand, NAME).is_some());
        assert_eq!(s.count(|e| matches!(e, Event::Cycled { .. })), 1);
        assert_eq!(s.count(|e| matches!(e, Event::Drew { .. })), 0);
    }
}

#[test]
fn mismatched_grants_stay_blocked() {
    for bad in [
        GRANT.replace("1 U", "X U"),
        GRANT.replace("Creature.YouOwn", "Creature.OppOwn"),
        GRANT.replace("Zone$ Hand", "Zone$ Graveyard"),
        GRANT.replace("Zone$ Battlefield", "Zone$ Command"),
        GRANT.replace("1 U", "1 U PayLife<1>"),
        SEARCH.replace("Crab:1", "Bird:1"),
        SEARCH.replace("Affected$ Crab", "Affected$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
