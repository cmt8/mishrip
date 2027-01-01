//! D-889. Origin discounts and the independent plot price.
use engine_core::{
    Event, GameConfig, OptionDesc, PlayerId,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const MAP: &str = "Name:Test Outland Map\nManaCost:1\nTypes:Artifact\n\
 S:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.wasCastFromYourGraveyard,Card.wasCastFromExile | Amount$ 1\n\
 S:Mode$ ReduceCost | Activator$ You | ValidSpell$ Static.Plotting | AffectedZone$ Hand | Amount$ 2\nOracle:Text.";
const TOMB: &str = "Name:Test Quiet Tomb\nManaCost:2\nTypes:Artifact\n\
 S:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.wasCastFromYourGraveyard | Amount$ 1\nOracle:Text.";
const SCHOOL: &str = "Name:Test Outland School\nManaCost:1\nTypes:Enchantment Class\n\
 K:Class:2:0:AddStaticAbility$ Gift\n\
 SVar:Gift:Mode$ Continuous | Affected$ Creature.YouCtrl | AddPower$ 1\n\
 K:Class:3:0:AddStaticAbility$ Clever\n\
 SVar:Clever:Mode$ ReduceCost | Type$ Spell | Activator$ You | ValidCard$ Card.!wasCastFromYourHand | Amount$ 2\nOracle:Text.";
const TOOLS: &str = "Name:Test Borrow Tools\nManaCost:0\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Find\n\
 SVar:Find:DB$ Dig | Defined$ Player.Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Permit | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreColor$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:You may play the card and spend mana as though it were mana of any color on that spell.";
const TRIP: &str = "Name:Test Short Trip\nManaCost:2 R\nTypes:Instant\nK:Flashback:2 R\nK:Plot:1 G\n\
 A:SP$ GainLife | LifeAmount$ 1\nOracle:Text.\\nPlot {1}{G}";
const TRICK: &str = "Name:Test Cheap Trick\nManaCost:3\nTypes:Artifact\nK:Plot:2\nOracle:Plot {2}";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[MAP, TOMB, SCHOOL, TOOLS, TRIP, TRICK], &[]),
        889,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

#[test]
fn graveyard_discounts_stack_on_flashback_without_enabling_cards_in_other_zones() {
    for p in [A, B] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &["Test Outland Map", "Mountain"]);
        sc.card(p, Battlefield, "Test Quiet Tomb");
        sc.card(A, Graveyard, "Test Short Trip");
        sc.card(A, Hand, "Test Short Trip");
        sc.card(A, Exile, "Test Cheap Trick");
        let mut s = Script::new(sc.build());
        assert!(!s.can_cast("Test Cheap Trick"));
        assert!(!s.can_cast("Test Short Trip"));
        assert_eq!(s.can_cast_with("Test Short Trip"), p == A);
        if p == A {
            s.cast_with("Test Short Trip").pay().pass_all();
            assert!(s.find(A, Exile, "Test Short Trip").is_some());
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                1
            );
        }
    }
}

#[test]
fn a_class_discount_begins_at_its_level_and_excludes_your_hand() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Test Outland School", "Mountain"]);
    sc.card(A, Graveyard, "Test Short Trip");
    sc.card(A, Hand, "Test Short Trip");
    let mut s = Script::new(sc.build());
    s.activate("Test Outland School").pass_all();
    assert!(!s.can_cast_with("Test Short Trip"));
    s.activate("Test Outland School").pass_all();
    assert!(!s.can_cast("Test Short Trip"));
    s.cast_with("Test Short Trip").pay().pass_all();
    assert!(s.find(A, Exile, "Test Short Trip").is_some());
}

#[test]
fn exile_is_shared_even_when_the_card_is_their_property() {
    for relic in ["Test Quiet Tomb", "Test Outland Map"] {
        let mut sc = scene();
        sc.turn(A, Step::PostcombatMain);
        sc.cards(
            A,
            Battlefield,
            &["Test Borrow Tools", relic, "Mountain", "Mountain"],
        );
        sc.card(B, Library, "Test Short Trip");
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert!(s.find(B, Exile, "Test Short Trip").is_some());
        assert_eq!(s.can_cast("Test Short Trip"), relic == "Test Outland Map");
        if s.can_cast("Test Short Trip") {
            s.cast("Test Short Trip").pay().pass_all();
            assert_eq!(
                s.count(|e| matches!(e, Event::ManaPaid { amount: 2, .. })),
                1
            );
            assert!(s.find(B, Graveyard, "Test Short Trip").is_some());
        }
    }
}

#[test]
fn plotting_has_its_own_price_and_keeps_the_colored_requirement() {
    for land in ["Mountain", "Forest"] {
        let mut sc = scene();
        let ids = sc.cards(A, Battlefield, &["Test Outland Map", land]);
        let trip = sc.card(A, Hand, "Test Short Trip");
        let trick = sc.card(A, Hand, "Test Cheap Trick");
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(ids[0])).join(" ");
        assert!(
            text.contains("your graveyard or from exile") && text.contains("Plotting"),
            "{text}"
        );
        assert!(!s.can_cast("Test Cheap Trick"));
        s.pick(
            "free plot",
            |_, o| matches!(o,OptionDesc::Plot{card,cost} if *card==trick && cost.to_text()=="{0}"),
        );
        assert!(s.find(A, Exile, "Test Cheap Trick").is_some());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Plot{card,..} if *card==trip)),
            land == "Forest"
        );
        if land == "Forest" {
            s.pick("green plot",|_,o|matches!(o,OptionDesc::Plot{card,cost} if *card==trip && cost.to_text()=="{G}"));
            let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
            for g in [&mut s, &mut replay] {
                g.pay();
                assert_eq!(
                    g.count(|e| matches!(e, Event::ManaPaid { amount: 1, .. })),
                    1
                );
                assert!(g.find(A, Exile, "Test Short Trip").is_some());
            }
        }
    }
}

#[test]
fn reject_bad_origins_extra_conditions_and_other_special_actions() {
    for bad in [
        MAP.replace("FromYourGraveyard", "FromGraveyard"),
        MAP.replace("Amount$ 1", "Amount$ X"),
        MAP.replace("Amount$ 2", "Amount$ 0"),
        MAP.replace("Hand", "Exile"),
        MAP.replace("Static.Plotting", "Static.Foretelling"),
        MAP.replace("Amount$ 1", "Amount$ 1 | ValidTarget$ Card.Self"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
