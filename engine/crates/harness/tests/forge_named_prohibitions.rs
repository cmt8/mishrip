//! D-1788. CR 201.4, 607.2d, 614.12a, 602.5 and 605.3.
use card_model::{ChoiceOf, Chosen, NamedAction, PlayerRule, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view,
    players::{ActivationKind, may_activate},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
use std::sync::Arc;
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOCK:&str="Name:Test Quiet Warden
ManaCost:0
Types:Creature Fox
PT:1/1
K:ETBReplacement:Other:NameIt
SVar:NameIt:DB$ NameCard | Defined$ You | ValidCards$ Card.nonLand | ValidDescription$ nonland | SpellDescription$ Text.
S:Mode$ CantBeActivated | ValidCard$ Card.NamedCard | Description$ Text.
Oracle:As this creature enters, choose a nonland card name. Activated abilities of sources with the chosen name can't be activated.";
const BAR:&str="Name:Test Brass Seal
ManaCost:0
Types:Artifact
K:ETBReplacement:Other:NameIt
SVar:NameIt:DB$ NameCard | Defined$ You | SpellDescription$ Text.
S:Mode$ CantBeActivated | ValidCard$ Card.NamedCard | ValidSA$ Activated.!ManaAbility | Description$ Text.
Oracle:As this artifact enters, choose a card name. Activated abilities of sources with the chosen name can't be activated unless they're mana abilities.";
const STOP:&str="Name:Test Gray March
ManaCost:0
Types:Enchantment
K:ETBReplacement:Other:NameIt
SVar:NameIt:DB$ NameCard | Defined$ You | ValidCards$ Card.nonLand | SpellDescription$ Text.
S:Mode$ CantBeCast | ValidCard$ Card.NamedCard | Description$ Text.
Oracle:As this enchantment enters, choose a nonland card name. Spells with the chosen name can't be cast.";
const STONE: &str = "Name:Test Garden Bell\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WISP: &str = "Name:Test Moss Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ ExileFromHand<1/CARDNAME> | Produced$ G | ActivationZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Fern\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const CHANGE: &str = "Name:Test North Wood\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test South Wood\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ G\nOracle:Text.";
const SPLIT: &str = "Name:Test Moss\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nAlternateMode:Split\nOracle:You gain 1 life.\n\nALTERNATE\n\nName:Test Marsh\nManaCost:0\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2\nOracle:You gain 2 life.";
const MASK: &str = "Name:Test Hidden Tree\nManaCost:0\nTypes:Creature Treefolk\nPT:2/3\nK:Morph:0\nA:AB$ GainLife | Cost$ 0 | LifeAmount$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Tale\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(rule: &str) -> Scenario {
    let mut cat = forge_test_catalog(
        &[rule, STONE, WISP, PRICE, CHANGE, SPLIT, MASK, COPY, KILL],
        &[],
    );
    let id = cat.find("Test Garden Bell").unwrap();
    let mut token = cat.get(id).clone();
    token.name = "Test Only Token".into();
    token.token = true;
    let choices = Arc::make_mut(&mut cat);
    assert!(choices.add_printing_name("Test Secret Bell".into(), id));
    choices.add(token);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 1788);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(
        A,
        Hand,
        rule.lines().next().unwrap().trim_start_matches("Name:"),
    );
    sc
}
fn enter(sc: Scenario, name: &str) -> Script {
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, name).unwrap())).join(" ");
    assert!(
        text.contains("card name") && text.contains("chosen name"),
        "{text}"
    );
    s.cast(name).pass_all();
    assert!(matches!(
        s.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::CardName { .. },
            ..
        }
    ));
    s
}
fn name(s: &mut Script, wanted: &str) {
    s.pick(
        "card name",
        |_, o| matches!(o,OptionDesc::CardName{name}if name==wanted),
    );
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
fn can_tap(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..}if *source==id))
}
#[test]
fn choices_are_public_catalog_names_independent_of_both_hands() {
    let mut sc = setup(LOCK);
    sc.cards(B, Hand, &["Test Garden Bell", "Test Hidden Tree"]);
    let mut s = enter(sc, "Test Quiet Warden");
    let other = enter(setup(LOCK), "Test Quiet Warden");
    assert_eq!(s.options(), other.options());
    assert!(player_view(&s.st, B).decision.is_none());
    for n in [
        "Test Moss",
        "Test Marsh",
        "Test North Wood",
        "Test Garden Bell",
        "Test Secret Bell",
        "Test Quiet Warden",
    ] {
        assert!(
            s.options()
                .contains(&OptionDesc::CardName { name: n.into() }),
            "{n}"
        );
    }
    for n in [
        "Test Moss // Test Marsh",
        "Forest",
        "Test South Wood",
        "Test Only Token",
    ] {
        assert!(
            !s.options()
                .contains(&OptionDesc::CardName { name: n.into() }),
            "{n}"
        );
    }
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let prior = s.events.len();
    for g in [&mut s, &mut saved] {
        name(g, "Test Secret Bell");
        let view = player_view(&g.st, B);
        let id = g.st.catalog.find("Test Garden Bell").unwrap();
        assert!(
            matches!(view.battlefield[0].chosen.as_slice(),[Chosen::CardName{card,..}] if *card==id)
        );
        for p in &view.players {
            assert!(p.rules.contains(&PlayerRule::ChosenNameBan {
                action: NamedAction::Activate { except_mana: false },
                name: Some("Test Garden Bell".into())
            }));
        }
        assert!(
            g.events.iter().any(
                |e| matches!(e,Event::Chose{chosen:Chosen::CardName{card,..},..} if *card==id)
            )
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
    assert_eq!(&s.events[prior..], saved.events);
    let any = enter(setup(BAR), "Test Brass Seal");
    for n in ["Forest", "Test South Wood"] {
        assert!(
            any.options()
                .contains(&OptionDesc::CardName { name: n.into() }),
            "{n}"
        );
    }
}
#[test]
fn restrictions_apply_to_both_players_and_mana_planning_respects_exceptions() {
    for (rule, spell, except) in [
        (LOCK, "Test Quiet Warden", false),
        (BAR, "Test Brass Seal", true),
    ] {
        let mut sc = setup(rule);
        let own = sc.card(A, Battlefield, "Test Garden Bell");
        let theirs = sc.card(B, Battlefield, "Test Garden Bell");
        sc.cards(A, Hand, &["Test Fern", "Test Break"]);
        sc.card(B, Hand, "Test Fern");
        let mut s = enter(sc, spell);
        name(&mut s, "Test Secret Bell");
        assert!(!can_activate(&s, own));
        assert_eq!(can_tap(&s, own), except);
        assert_eq!(s.can_cast("Test Fern"), except);
        s.pass();
        assert!(!can_activate(&s, theirs));
        assert_eq!(can_tap(&s, theirs), except);
        assert_eq!(s.can_cast("Test Fern"), except);
        if !except {
            s.pass();
            s.cast("Test Break").target("Test Quiet Warden").pass_all();
            assert!(can_activate(&s, own) && can_tap(&s, own) && s.can_cast("Test Fern"));
        }
    }
}
#[test]
fn a_hidden_card_can_still_be_a_prohibited_source_without_becoming_public() {
    for (rule, spell, except) in [
        (LOCK, "Test Quiet Warden", false),
        (BAR, "Test Brass Seal", true),
    ] {
        let mut sc = setup(rule);
        let id = sc.card(A, Hand, "Test Moss Wisp");
        sc.card(A, Hand, "Test Fern");
        let mut s = enter(sc, spell);
        name(&mut s, "Test Moss Wisp");
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ExileForMana{source,..}if *source==id)),
            except
        );
        assert_eq!(s.can_cast("Test Fern"), except);
        assert!(s.can_cast("Test Moss Wisp"));
        assert!(player_view(&s.st, B).players[0].hand.is_none());
    }
}
#[test]
fn check_the_proposed_face_including_split_halves_and_nameless_spells() {
    let mut sc = setup(STOP);
    sc.card(A, Hand, "Test Moss // Test Marsh");
    let mut s = enter(sc, "Test Gray March");
    name(&mut s, "Test Marsh");
    assert!(!s.has(
        |g, o| matches!(o,OptionDesc::CastFace{card,face}if g.face_name(*card,*face)=="Test Marsh")
    ));
    s.cast_face("Test Moss").pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
    let mut sc = setup(STOP);
    let modal = sc.card(A, Hand, "Test North Wood");
    let mut s = enter(sc, "Test Gray March");
    name(&mut s, "Test North Wood");
    assert!(!s.can_cast("Test North Wood"));
    assert!(s.has(|_, o| matches!(o,OptionDesc::PlayLandFace{card,..} if *card==modal)));
    let mut sc = setup(STOP);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let hidden = sc.card(A, Hand, "Test Hidden Tree");
    let mut s = enter(sc, "Test Gray March");
    name(&mut s, "Test Hidden Tree");
    assert!(!s.can_cast("Test Hidden Tree"));
    s.pick(
        "face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==hidden),
    )
    .pay()
    .pass_all();
    let down =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|id| s.st.object(*id).face_down.is_some())
            .unwrap();
    assert!(engine_core::layers::chars(&s.st, down).name.is_empty());
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==down),
    )
    .pay();
    assert!(can_activate(&s, down));
}
#[test]
fn a_copy_entering_chooses_afresh_and_copied_names_match() {
    let mut sc = setup(LOCK);
    let tree = sc.card(A, Battlefield, "Test Hidden Tree");
    sc.cards(A, Hand, &["Test Tale", "Test Tale", "Test Break"]);
    let bell = sc.card(A, Battlefield, "Test Garden Bell");
    let mut s = enter(sc, "Test Quiet Warden");
    name(&mut s, "Test Garden Bell");
    let first = s.find(A, Battlefield, "Test Quiet Warden").unwrap();
    s.cast("Test Tale").target_object(first).pass_all();
    name(&mut s, "Test Hidden Tree");
    assert!(!can_activate(&s, tree));
    assert!(!can_tap(&s, bell));
    s.cast("Test Tale").target_object(tree).pass_all();
    let copy = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(copy).is_token);
    assert_eq!(
        engine_core::layers::chars(&s.st, copy).name,
        "Test Hidden Tree"
    );
    assert!(!can_activate(&s, copy));
    assert!(!may_activate(&s.st, A, copy, ActivationKind::Other));
    s.cast("Test Break").target_object(first).pass_all();
    assert!(can_tap(&s, bell));
    assert!(!can_activate(&s, tree));
}
#[test]
fn reject_partial_links_and_other_restrictions() {
    for bad in [
        LOCK.replace("Card.nonLand", "Card.Land"),
        LOCK.replace("Defined$ You", "Defined$ Opponent"),
        LOCK.replace("NameCard |", "NameCard | SubAbility$ More |"),
        LOCK.replace("Card.NamedCard", "Card"),
        BAR.replace("Activated.!ManaAbility", "Activated.Loyalty"),
        BAR.replace("K:ETBReplacement:Other:NameIt", ""),
        STOP.replace("Description$ Text.", "Activator$ You | Description$ Text."),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn check_the_current_name_both_before_and_after_turning_face_up() {
    let mut sc = setup(LOCK);
    sc.cards(A, Battlefield, &["Forest"; 3]);
    let hidden = sc.card(A, Hand, "Test Hidden Tree");
    let mut s = enter(sc, "Test Quiet Warden");
    name(&mut s, "Test Hidden Tree");
    s.pick(
        "face down",
        |_, o| matches!(o,OptionDesc::CastFaceDown{card,..} if *card==hidden),
    )
    .pay()
    .pass_all();
    let down = *s.st.zones.battlefield.last().unwrap();
    assert!(s.st.object(down).face_down.is_some());
    assert!(may_activate(&s.st, A, down, ActivationKind::Other));
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,..} if *object==down),
    )
    .pay();
    assert!(!may_activate(&s.st, A, down, ActivationKind::Other));
    assert!(!can_activate(&s, down));
}

#[test]
fn naming_the_source_cannot_cancel_an_existing_activation() {
    let mut sc = setup(&LOCK.replace("PT:1/1", "PT:1/1\nK:Flash"));
    sc.card(A, Battlefield, "Test Garden Bell");
    let mut s = Script::new(sc.build());
    s.activate("Test Garden Bell")
        .cast("Test Quiet Warden")
        .pass_all();
    name(&mut s, "Test Garden Bell");
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 41);
}
