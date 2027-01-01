//! D-1369. Choose by ownership at resolution. Then use the value twice.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Old Lesson";
const LESSON:&str="Name:Test Old Lesson
Types:Instant
ManaCost:0
A:SP$ ChooseCard | Choices$ Card.IsCommander+YouOwn | ChoiceZone$ Command,Battlefield | Mandatory$ True | ChoiceTitle$ Select your leader | SubAbility$ Read | SpellDescription$ Text.
SVar:Read:DB$ Draw | NumCards$ N | SubAbility$ Price
SVar:Price:DB$ LoseLife | LifeAmount$ N
SVar:N:ChosenCard$CardManaCost
Oracle:Choose a commander you own on the battlefield or in the command zone. Draw X cards and lose X life based on its mana value.";
const SAGE: &str = "Name:Test Old Sage\nTypes:Legendary Creature Wizard\nManaCost:2\nPT:2/2\nK:Partner\nOracle:Partner";
const OWL: &str = "Name:Test Old Owl\nTypes:Legendary Creature Bird\nManaCost:4\nPT:2/2\nK:Partner\nA:AB$ Clone | Cost$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Partner";
const FOX: &str = "Name:Test Old Fox\nTypes:Creature Fox\nManaCost:3\nPT:3/2\nOracle:Text.";
const FADE: &str = "Name:Test Old Fog\nTypes:Instant\nManaCost:0\nA:SP$ Phases | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DOUBLE: &str = "Name:Test Old Lens\nTypes:Artifact\nManaCost:1\nR:Event$ Draw | ActiveZones$ Battlefield | ValidPlayer$ You | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ Draw | Defined$ You | NumCards$ 2\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LESSON, SAGE, OWL, FOX, FADE, DOUBLE], &[]),
        1369,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 16);
    }
    sc.card(A, Hand, NAME);
    sc
}

#[test]
fn a_stolen_partner_and_a_partner_in_command_are_both_options() {
    for small in [true, false] {
        let mut sc = scene();
        let sage = sc.commander(A, Battlefield, "Test Old Sage");
        let owl = sc.commander(A, Command, "Test Old Owl");
        let other = sc.commander(B, Battlefield, "Test Old Owl");
        sc.st.objects.get_mut(&sage).unwrap().controller = B;
        sc.st.objects.get_mut(&other).unwrap().controller = A;
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap())).join(" ");
        assert!(
            words.contains("commander you own") && words.contains("command zone"),
            "{words}"
        );
        s.cast(NAME).pay();
        assert_eq!(s.kind(), ChoiceKind::Priority);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 2);
        assert!(!s.options().contains(&OptionDesc::Card { card: other }));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            let card = if small { sage } else { owl };
            g.pick("choose commander", |_, o| *o == OptionDesc::Card { card });
            let value = if small { 2 } else { 4 };
            assert_eq!(g.st.zones.list(Hand, A).len(), value);
            assert_eq!(g.st.player(A).life, 40 - value as i32);
            assert_eq!(g.st.player(B).life, 40);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn copying_another_creature_changes_the_value_and_additional_draws_do_not_increase_the_loss() {
    let mut sc = scene();
    let owl = sc.commander(A, Battlefield, "Test Old Owl");
    let fox = sc.card(B, Battlefield, "Test Old Fox");
    sc.card(A, Battlefield, "Test Old Lens");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .activate("Test Old Owl")
        .target_object(fox)
        .pay()
        .pass_all();
    assert_eq!(chars(&s.st, owl).mana_value(), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 37);
    assert_eq!(s.st.zones.list(Hand, A).len(), 6);
}

#[test]
fn a_phased_out_commander_and_one_in_hand_do_not_supply_a_value() {
    let mut sc = scene();
    let sage = sc.commander(A, Battlefield, "Test Old Sage");
    sc.commander(A, Hand, "Test Old Owl");
    sc.card(B, Hand, "Test Old Fog");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass()
        .cast("Test Old Fog")
        .target_object(sage)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(sage).zone, PhasedOut);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.zones.list(Hand, A).len(), 1);
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn reject_changed_choices_or_unequal_quantities() {
    for card in [
        LESSON.replace("Command,Battlefield", "Command,Hand"),
        LESSON.replace("Mandatory$ True", "Mandatory$ False"),
        LESSON.replace("YouOwn", "YouCtrl"),
        LESSON.replace("LifeAmount$ N", "LifeAmount$ 1"),
        LESSON.replace("ChosenCard$CardManaCost", "ChosenCard$CardPower"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

// D-1527. Measure once, with no commander choice.
const SKY: &str = "Name:Test Sky Cache\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Dig | DigNum$ X | Reveal$ True | ChangeNum$ Any | ChangeValid$ Permanent | DestinationZone$ Battlefield | Optional$ True | RestRandomOrder$ True | SpellDescription$ Text.\n\
 SVar:X:Count$ValidBattlefield,Command Card.IsCommander+YouOwn$GreatestCardManaCost\n\
 Oracle:Reveal the top X cards of your library. You may put any number of permanent cards from among them onto the battlefield. Put the rest on the bottom of your library in a random order.";
fn cache_scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[SKY, SAGE, OWL, FOX, FADE], &[]),
        1527,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.cards(
        A,
        Library,
        &["Test Old Fox", "Forest", "Test Old Fog", "Test Old Fox"],
    );
    sc.card(A, Hand, "Test Sky Cache");
    sc
}
#[test]
fn cr_903_3e_choose_any_permanents_from_the_greatest_eligible_commander_value() {
    use engine_core::{Event, Response};
    for stolen in [false, true] {
        let mut sc = cache_scene();
        let owl = sc.commander(
            A,
            if stolen { Battlefield } else { Command },
            "Test Old Owl",
        );
        sc.commander(
            A,
            if stolen { Command } else { Battlefield },
            "Test Old Sage",
        );
        if stolen {
            sc.st.objects.get_mut(&owl).unwrap().controller = B;
        }
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, "Test Sky Cache").unwrap())).join(" ");
        assert!(
            text.contains("greatest mana value") && text.contains("command zone"),
            "{text}"
        );
        s.cast("Test Sky Cache").pass_all();
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,Event::Revealed{cards,..} if cards.len()==4))
        );
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options().len(), 3);
        assert_eq!(
            s.decision().prim,
            engine_core::Primitive::PickN { min: 0, max: 3 }
        );
        let mut r = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut r] {
            let cards = if stolen { vec![] } else { vec![0, 1] };
            let n = cards.len();
            g.respond(Response::Pick(cards));
            assert_eq!(g.st.zones.list(Library, A).len(), 12 - n);
            assert!(g.st.stack.is_empty());
            assert_eq!(g.st.zones.battlefield.len(), 1 + n);
        }
        assert_eq!(s.st.state_hash(), r.st.state_hash());
    }
}
#[test]
fn foreign_or_ineligible_commanders_do_not_raise_the_limit() {
    for zone in [Hand, Graveyard] {
        let mut sc = cache_scene();
        sc.commander(A, zone, "Test Old Owl");
        let foreign = sc.commander(B, Battlefield, "Test Old Owl");
        sc.st.objects.get_mut(&foreign).unwrap().controller = A;
        sc.commander(A, Command, "Test Old Sage");
        let mut s = Script::new(sc.build());
        s.cast("Test Sky Cache").pass_all();
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e,engine_core::Event::Revealed{cards,..} if cards.len()==2))
        );
        assert_eq!(s.options().len(), 1);
    }
}
#[test]
fn a_commander_that_phases_out_in_response_leaves_a_zero_limit() {
    let mut sc = cache_scene();
    let owl = sc.commander(A, Battlefield, "Test Old Owl");
    sc.card(B, Hand, "Test Old Fog");
    let mut s = Script::new(sc.build());
    s.cast("Test Sky Cache")
        .pass()
        .cast("Test Old Fog")
        .target_object(owl)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.object(owl).zone, PhasedOut);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e,engine_core::Event::Revealed{cards,..} if !cards.is_empty()))
    );
    assert_eq!(s.st.zones.list(Library, A).len(), 12);
}
#[test]
fn the_commander_zone_filter_and_aggregate_must_match() {
    assert!(forge_test_blockers(SKY).is_empty());
    for bad in [
        SKY.replace("Battlefield,Command", "Battlefield,Graveyard"),
        SKY.replace("YouOwn", "YouCtrl"),
        SKY.replace("GreatestCardManaCost", "TotalCMC"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
