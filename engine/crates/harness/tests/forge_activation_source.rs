//! D-605. See docs/rules-notes/d605-activation-source.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, mana::ManaType, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Brass Gloves";
const GEAR: &str = "Name:Test Brass Gloves\nManaCost:2\nTypes:Artifact Equipment\nK:Equip:2\n\
 T:Mode$ AbilityCast | ValidCard$ Creature.EquippedBy+inRealZoneBattlefield | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Copy | OptionalDecider$ You | TriggerDescription$ Text.\n\
 SVar:Copy:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | MayChooseTarget$ True\n\
 Oracle:Whenever an ability of equipped creature is activated, if it isn't a mana ability, copy that ability. You may choose new targets for the copy.\\nEquip {2}";
const WATCH: &str = "Name:Test Brass Gloves\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ AbilityCast | ValidActivatingPlayer$ Opponent | ValidCard$ Creature.inZoneBattlefield,Land.inZoneBattlefield | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Learn | TriggerDescription$ Text.\n\
 SVar:Learn:DB$ Draw | Defined$ You | NumCards$ 1\nOracle:Whenever an opponent activates an ability of a creature or land that isn't a mana ability, you may draw a card.";
const MARK: &str = "Name:Test Brass Gloves\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ AbilityCast | ValidActivatingPlayer$ Opponent | ValidCard$ Artifact.inZoneBattlefield,Creature.inZoneBattlefield,Land.inZoneBattlefield | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Hurt | TriggerDescription$ Text.\n\
 SVar:Hurt:DB$ DealDamage | NumDmg$ 2 | Defined$ TriggeredActivator\nOracle:Whenever an opponent activates an ability of an artifact, creature, or land on the battlefield, if it isn't a mana ability, Test Brass Gloves deals 2 damage to that player.";
const BELL: &str = "Name:Test Bell Maker\nManaCost:2\nTypes:Artifact Creature Golem\nPT:1/3\nA:AB$ LoseLife | Cost$ T | ValidTgts$ Player | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Test Bell Maker";
const LAND: &str = "Name:Test Quiet Cove\nManaCost:no cost\nTypes:Land\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CYCLE: &str =
    "Name:Test White Fox\nManaCost:2\nTypes:Creature Fox\nPT:1/2\nK:Cycling:0\nOracle:Text.";
const ART: &str = "Name:Test Tin Cup\nManaCost:2\nTypes:Artifact\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(watch: &str, bell: &str, owner: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[watch, bell, LAND, CYCLE, ART], &[]),
        605,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Forest");
    }
    let gear = sc.card(owner, Battlefield, NAME);
    let host = sc.card(A, Battlefield, BODY);
    if watch.contains("Equipment") {
        sc.attach(gear, host);
    }
    sc.card(B, Battlefield, BODY);
    sc.cards(A, Battlefield, &["Test Quiet Cove", "Test Tin Cup"]);
    sc.card(A, Hand, "Test White Fox");
    sc
}
#[test]
fn the_equipment_controller_copies_even_another_players_activation_and_retargets() {
    let mut s = Script::new(scene(GEAR, BELL, B).build());
    let text = rules_text(s.st.card_def(s.find(B, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("equipped creature") && text.contains("copy that ability"),
        "{text}"
    );
    s.activate(BODY).target_player(B).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::NewTarget { .. }));
    assert_eq!(s.who(), B);
    assert!(player_view(&s.st, C).decision.is_none());
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    let n = s.events.len();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_player(C).pass_all().pass_all();
        assert_eq!((g.st.player(B).life, g.st.player(C).life), (39, 39));
    }
    assert_eq!(&s.events[n..], saved.events);
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn a_cost_sacrificing_the_host_ends_the_attachment_but_preserves_permanent_type() {
    for watch in [GEAR, WATCH] {
        let mut s =
            Script::new(scene(watch, &BELL.replace("Cost$ T", "Cost$ Sac<1/CARDNAME>"), B).build());
        s.activate(BODY).target_player(C).pay();
        assert_eq!(s.st.stack.len(), if watch == GEAR { 1 } else { 2 });
        assert!(s.find(A, Graveyard, BODY).is_some());
    }
}
#[test]
fn a_payment_is_optional_only_when_the_copy_instructs_it() {
    let gear = GEAR
        .replace("DB$ CopySpellAbility", "AB$ CopySpellAbility | Cost$ 1")
        .replace(
            "ability, copy that",
            "ability, you may pay {1}. If you do, copy that",
        );
    let mut s = Script::new(scene(&gear, BELL, A).build());
    s.activate(BODY).target_player(B).pay().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::PayUnlessCost, A));
    s.pick("decline", |_, o| *o == OptionDesc::Decline);
    assert_eq!(s.st.stack.len(), 1);
}
#[test]
fn count_nonmana_activations_of_opposing_creatures_and_lands_once() {
    let mut s = Script::new(scene(WATCH, BELL, B).build());
    s.tap("Forest", ManaType::Green);
    assert!(s.st.stack.is_empty());
    for card in ["Test White Fox", "Test Tin Cup"] {
        s.activate(card).pay();
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
    }
    s.activate("Test Quiet Cove").pay().pass_all();
    assert_eq!(s.who(), B);
    s.pick("draw", |_, o| *o == OptionDesc::Accept);
    assert_eq!(s.st.player(B).drawn_this_turn, 1);
    s.pass_all().pass().activate(BODY).target_player(C).pay();
    assert_eq!(s.st.stack.len(), 1);
    let mut s = Script::new(scene(MARK, BELL, C).build());
    s.activate(BODY).target_player(B).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 38);
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn reject_missing_zone_mana_and_copy_guards() {
    for bad in [
        GEAR.replace("+inRealZoneBattlefield", ""),
        GEAR.replace("copy that ability.", "you may copy that ability."),
        GEAR.replace("MayChooseTarget$ True", "MayChooseTarget$ False"),
        WATCH.replace("Land.inZoneBattlefield", "Land"),
        WATCH.replace("!ManaAbility", "ManaAbility"),
        WATCH.replace(
            "ValidActivatingPlayer$ Opponent",
            "ValidActivatingPlayer$ Owner",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_colored_payment_for_own_artifact_activations_cannot_use_the_wrong_color() {
    let watch = GEAR
        .replace("Artifact Equipment\\nK:Equip:2", "Artifact")
        .replace(
            "Creature.EquippedBy+inRealZoneBattlefield",
            "Artifact | ValidActivatingPlayer$ You",
        )
        .replace(" | OptionalDecider$ You", "")
        .replace("DB$ CopySpellAbility", "AB$ CopySpellAbility | Cost$ R")
        .replace(
            "an ability of equipped creature is activated",
            "you activate an ability of an artifact",
        )
        .replace(
            "ability, copy that",
            "ability, you may pay {R}. If you do, copy that",
        );
    for red in [true, false] {
        let mut sc = scene(&watch, BELL, A);
        if red {
            sc.card(A, Battlefield, "Mountain");
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Tin Cup").pay().pass_all();
        if red {
            s.pick("pay red", |_, o| *o == OptionDesc::Accept).pay();
        }
        assert_eq!(s.st.stack.len(), 1 + usize::from(red));
    }
}
