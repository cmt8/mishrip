//! D-1771. Target the ability, check its controller and its source separately.
use card_model::{CardType, Color, ContinuousEffect, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    actions::{GameAction, execute},
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GLASS: &str = "Name:Test Clear Glass\nManaCost:1\nTypes:Artifact\n\
A:AB$ CopySpellAbility | Cost$ T | TargetType$ Activated.YouCtrl,Triggered.YouCtrl | ValidTgts$ Card.Colorless,Emblem | MayChooseTarget$ True | SpellDescription$ Text.\nOracle:Copy target ability you control from a colorless source. You may choose new targets for the copy.";
const WISP: &str = "Name:Test Howling Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/2\nK:Flash\n\
T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Sweep | TriggerDescription$ Text.\n\
SVar:Sweep:DB$ Counter | TargetType$ Activated,Triggered | ValidTgts$ Artifact,Enchantment | DestroyPermanent$ True\nOracle:Text.";
const BELL: &str = "Name:Test Silver Bell\nManaCost:1\nTypes:Artifact Creature Construct\nPT:2/2\nK:Hexproof\nA:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SHRINE: &str = "Name:Test Autumn Shrine\nManaCost:0\nTypes:Enchantment\nT:Mode$ ChangesZone | ValidCard$ Card.Self | Destination$ Battlefield | Execute$ Bless | TriggerDescription$ Text.\nSVar:Bless:DB$ GainLife | LifeAmount$ 2\nOracle:Text.";
const BIRD: &str = "Name:Test Scarlet Bird\nManaCost:R\nTypes:Creature Bird\nPT:1/2\nA:AB$ GainLife | Cost$ 0 | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OPAL: &str = "Name:Test Cracked Opal\nManaCost:0\nTypes:Artifact\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Test Steadfast Ward\nManaCost:2\nTypes:Enchantment\nR:Event$ Counter | ValidSA$ Spell,Activated,Triggered | Layer$ CantHappen | ActiveZones$ Battlefield | Description$ Text.\nOracle:Spells and abilities can't be countered.";
const SUN: &str = "Name:Test Distant Sun\nManaCost:W\nTypes:Sorcery\n\
A:SP$ Effect | Name$ Emblem — Test Sun | Abilities$ Warm | Duration$ Permanent | SpellDescription$ Text.\n\
SVar:Warm:AB$ GainLife | Cost$ Sac<1/Creature> | ActivationZone$ Command | LifeAmount$ Size | SubAbility$ More\n\
SVar:More:DB$ Draw | NumCards$ Size\nSVar:Size:Sacrificed$CardPower\nOracle:Text.";
const CROWN: &str = "Name:Test Tiara\nManaCost:0\nTypes:Instant\nA:SP$ BecomeMonarch | ValidTgts$ Player | SpellDescription$ Text.\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[GLASS, WISP, BELL, SHRINE, BIRD, OPAL, LOCK, SUN, CROWN],
            &[],
        ),
        1771,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 9);
    }
    sc.card(B, Hand, "Test Howling Wisp");
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn can_echo(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==id))
}
fn alter(s: &mut Script, id: ObjectId, e: ContinuousEffect) {
    let card = s.st.object(id).card;
    execute(
        &mut s.st,
        GameAction::AddContinuous {
            source: id,
            card,
            controller: A,
            affected: vec![id],
            effects: vec![e],
            until_end_of_turn: true,
        },
    );
}
fn respond(s: &mut Script) -> ObjectId {
    let id = s.st.stack.last().unwrap().id;
    s.pass()
        .cast("Test Howling Wisp")
        .pay()
        .pass_all()
        .target_object(id);
    id
}
#[test]
fn the_ability_of_a_hexproof_permanent_is_counterable_but_both_steps_require_success() {
    for (blocked, lose_type) in [(false, false), (true, false), (false, true)] {
        let mut sc = scene();
        let id = sc.card(A, Battlefield, "Test Silver Bell");
        if blocked {
            sc.card(B, Battlefield, "Test Steadfast Ward");
        }
        let mut s = Script::new(sc.build());
        let wisp = s.find(B, Hand, "Test Howling Wisp").unwrap();
        let text = rules_text(s.st.card_def(wisp)).join(" ");
        assert!(
            text.contains("artifact or enchantment source")
                && text.contains("destroy that permanent"),
            "{text}"
        );
        s.activate("Test Silver Bell").pay();
        let ability = respond(&mut s);
        if lose_type {
            alter(
                &mut s,
                id,
                ContinuousEffect::RemoveTypes(vec![CardType::Artifact]),
            );
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let success = !(blocked || lose_type);
        assert_eq!(
            s.count(|e| matches!(e,Event::Countered{object}if *object==ability)),
            usize::from(success)
        );
        assert_eq!(s.find(A, Graveyard, "Test Silver Bell").is_some(), success);
        if !success {
            s.pass_all();
        }
        assert_eq!(s.st.player(A).life, if success { 20 } else { 22 });
    }
}
#[test]
fn an_enchantment_trigger_qualifies_but_an_ordinary_creatures_activation_does_not() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Autumn Shrine");
    let mut s = Script::new(sc.build());
    s.cast("Test Autumn Shrine").pay().pass_all();
    respond(&mut s);
    s.pass_all();
    assert!(s.find(A, Graveyard, "Test Autumn Shrine").is_some());
    assert_eq!(s.st.player(A).life, 20);

    let mut sc = scene();
    sc.card(A, Battlefield, "Test Scarlet Bird");
    let mut s = Script::new(sc.build());
    s.activate("Test Scarlet Bird")
        .pay()
        .pass()
        .cast("Test Howling Wisp")
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 22);
}
#[test]
fn a_sacrificed_artifact_supplies_its_last_type_and_color_but_cannot_be_destroyed_again() {
    for echo in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, "Test Cracked Opal");
        sc.card(A, Battlefield, "Test Clear Glass");
        let mut s = Script::new(sc.build());
        s.activate("Test Cracked Opal").pay();
        assert!(s.find(A, Graveyard, "Test Cracked Opal").is_some());
        if echo {
            let id = s.st.stack.last().unwrap().id;
            s.activate("Test Clear Glass")
                .target_object(id)
                .pass_all()
                .pass_all()
                .pass_all();
            assert_eq!(s.st.player(A).life, 24);
        } else {
            respond(&mut s);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 20);
            assert!(s.st.stack.is_empty());
        }
    }
}
#[test]
fn controller_and_color_matter_at_selection_and_the_source_may_change_color() {
    for (player, name, legal) in [
        (B, "Test Silver Bell", false),
        (A, "Test Scarlet Bird", false),
        (A, "Test Silver Bell", true),
    ] {
        let mut sc = scene();
        let source = sc.card(player, Battlefield, name);
        let glass = sc.card(A, Battlefield, "Test Clear Glass");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(glass)).join(" ");
        assert!(
            text.contains("you control from a colorless source"),
            "{text}"
        );
        if player == B {
            s.pass();
        }
        s.activate(name).pay();
        if player == B {
            s.pass();
        }
        assert_eq!(can_echo(&s, glass), legal);
        if legal {
            let ability = s.st.stack.last().unwrap().id;
            s.activate("Test Clear Glass").target_object(ability);
            alter(
                &mut s,
                source,
                ContinuousEffect::SetColors(vec![Color::Green]),
            );
            s.pass_all();
            assert_eq!(s.st.stack.len(), 1);
            s.pass_all();
            assert_eq!(s.st.player(A).life, 22);
        }
    }
}
#[test]
fn cr_114_3_an_emblem_is_colorless_but_a_sourceless_monarch_trigger_is_ineligible() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Plains");
    sc.card(A, Battlefield, "Test Clear Glass");
    sc.card(A, Hand, "Test Distant Sun");
    let bell = sc.card(A, Battlefield, "Test Silver Bell");
    let mut s = Script::new(sc.build());
    s.cast("Test Distant Sun").pay().pass_all();
    let emblem = s.st.zones.command[0];
    s.pick(
        "emblem",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==emblem),
    )
    .pay()
    .pick("sacrifice", |_, o| *o == OptionDesc::Card { card: bell })
    .pay();
    let ability = s.st.stack.last().unwrap().id;
    s.activate("Test Clear Glass")
        .target_object(ability)
        .pass_all()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 24);

    let mut sc = scene();
    sc.turn(A, Step::PostcombatMain);
    sc.card(A, Hand, "Test Tiara");
    let glass = sc.card(A, Battlefield, "Test Clear Glass");
    let mut s = Script::new(sc.build());
    s.cast("Test Tiara")
        .target_player(A)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    assert!(!can_echo(&s, glass));
}
#[test]
fn unknown_source_filters_and_mixed_ability_kinds_stay_blocked() {
    for bad in [
        WISP.replace("Artifact,Enchantment", "Artifact,Enchantment.Other"),
        WISP.replace("Activated,Triggered", "Triggered"),
        WISP.replace("DestroyPermanent$ True", "DestroyPermanent$ False"),
        GLASS.replace("Card.Colorless,Emblem", "Card.Colorless,Card"),
        GLASS.replace("Activated.YouCtrl", "Activated"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
