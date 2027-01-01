//! D-396. See docs/rules-notes/d396-activation-haste.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Early Bell";
const BELL: &str = "Name:Test Early Bell\nManaCost:0\nTypes:Artifact\nS:Mode$ ActivateAbilityAsIfHaste | ValidCard$ Creature.YouCtrl+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const ELF: &str = "Name:Test Field Courier\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Field Blessing\nManaCost:G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const OUT: &str = "Name:Test Quiet Bell\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const STOP: &str = "Name:Test Dense Fogbank\nManaCost:0\nTypes:Enchantment\nS:Mode$ CantBeActivated | Activator$ Player | AffectedZone$ Battlefield | ValidCard$ Creature | ValidSA$ Activated | Description$ Text.\nOracle:Text.";
fn scene(bell: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[bell, ELF, GROW, OUT, STOP], &[]),
        396,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn activation(s: &Script, id: ObjectId, ok: bool) {
    assert_eq!(
        s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
        ok
    );
    assert_eq!(
        s.has(|_, o| matches!(o,OptionDesc::TapForMana{source,..} if *source==id)),
        ok
    );
}
#[test]
fn cr_609_4_tap_for_a_nonmana_ability_without_gaining_haste() {
    let mut sc = scene(BELL);
    let bell = sc.card(A, Battlefield, NAME);
    sc.card(A, Hand, "Test Field Courier");
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(bell))
            .join(" ")
            .contains("as though those creatures had haste")
    );
    s.cast("Test Field Courier").pay().pass_all();
    let id = s.find(A, Battlefield, "Test Field Courier").unwrap();
    assert!(!chars(&s.st, id).has(Keyword::Haste));
    activation(&s, id, true);
    s.activate("Test Field Courier").pay().pass_all();
    assert_eq!(s.st.player(A).life, 41);
    activation(&s, id, false);
}
#[test]
fn cr_605_3_available_during_mana_payment_and_persists_across_save() {
    let mut sc = scene(&BELL.replace("+inZoneBattlefield", ""));
    sc.card(A, Battlefield, NAME);
    let id = sc.card(A, Battlefield, "Test Field Courier");
    sc.sick(id);
    sc.card(A, Hand, "Test Field Blessing");
    let mut s = Script::new(sc.build());
    s.cast("Test Field Blessing");
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert!(g.st.object(id).tapped);
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}
#[test]
fn cr_302_6_does_not_enable_attacks() {
    let mut sc = scene(BELL);
    sc.card(A, Battlefield, NAME);
    let tired = sc.card(A, Battlefield, "Test Field Courier");
    sc.sick(tired);
    let ready = sc.card(A, Battlefield, "Test Field Courier");
    sc.turn(A, Step::BeginningOfCombat);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    assert!(s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==ready)));
    assert!(!s.has(|_, o| matches!(o,OptionDesc::Attack{attacker,..} if *attacker==tired)));
}
#[test]
fn removing_the_source_immediately_removes_permission_and_the_mana_route() {
    let mut sc = scene(BELL);
    let source = sc.card(A, Battlefield, NAME);
    let id = sc.card(A, Battlefield, "Test Field Courier");
    sc.sick(id);
    sc.card(A, Hand, "Test Quiet Bell");
    let card = sc.card(A, Hand, "Test Field Blessing");
    let mut s = Script::new(sc.build());
    activation(&s, id, true);
    assert!(s.options().contains(&OptionDesc::CastSpell { card }));
    s.cast("Test Quiet Bell")
        .target_object(source)
        .pay()
        .pass_all();
    activation(&s, id, false);
    assert!(!s.options().contains(&OptionDesc::CastSpell { card }));
}
#[test]
fn only_other_creatures_controlled_by_the_right_player() {
    let bell=BELL.replace("Types:Artifact","Types:Creature Human\nPT:2/2\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.\nA:AB$ GainLife | Cost$ T | LifeAmount$ 1 | SpellDescription$ Text.").replace("Creature.YouCtrl","Creature.Other+YouCtrl");
    let mut sc = scene(&bell);
    let source = sc.card(A, Battlefield, NAME);
    let a = sc.card(A, Battlefield, "Test Field Courier");
    let b = sc.card(B, Battlefield, "Test Field Courier");
    for id in [source, a, b] {
        sc.sick(id);
    }
    let mut s = Script::new(sc.build());
    activation(&s, source, false);
    activation(&s, a, true);
    s.pass();
    activation(&s, b, false);
}
#[test]
fn activation_prohibitions_still_win() {
    let mut sc = scene(BELL);
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Dense Fogbank");
    let id = sc.card(A, Battlefield, "Test Field Courier");
    sc.sick(id);
    let s = Script::new(sc.build());
    activation(&s, id, false);
}
#[test]
fn unsupported_filters_and_extra_conditions_stay_blocked() {
    for bad in [
        "Creature.OppCtrl",
        "Creature.YouCtrl+inZoneGraveyard",
        "Creature.YouCtrl | IsPresent$ Land",
    ] {
        assert!(
            !forge_test_blockers(&BELL.replace("Creature.YouCtrl+inZoneBattlefield", bad))
                .is_empty()
        );
    }
}

// D-2824. See docs/rules-notes/d2824-sacrifice-other-target.md.
const RUNNER: &str = "Test Quick Runner";
const RACE: &str = "Name:Test Quick Runner\nManaCost:0\nTypes:Creature Human\nPT:2/3\nK:Haste\nA:AB$ Pump | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature.Other | KW$ Haste | SpellDescription$ Text.\nOracle:Haste\\nSacrifice this creature: Give another target creature haste until end of turn.";
fn race() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[RACE, ELF], &[]),
        2824,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let source = sc.card(A, Battlefield, RUNNER);
    (sc, source)
}

#[test]
fn cr_602_2b_a_needed_other_target_must_exist_before_paying() {
    let (sc, id) = race();
    let s = Script::new(sc.build());
    assert!(!s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)));
    let blockers = forge_test_blockers(&RACE.replace("Creature.Other", "Creature"));
    assert!(
        blockers.iter().any(|b| b.contains("oracle:another target")),
        "{blockers:?}"
    );
}

#[test]
fn cr_601_2c_exclude_only_the_activating_object_then_pay_and_grant_haste() {
    use engine_core::stack::Target;
    let (mut sc, id) = race();
    let twin = sc.card(A, Battlefield, RUNNER);
    let rival = sc.card(B, Battlefield, "Test Field Courier");
    let mut s = Script::new(sc.build());
    s.pick(
        "activate first",
        |_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id),
    );
    for (object, valid) in [(id, false), (twin, true), (rival, true)] {
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Target{target: Target::Object(t)} if *t==object)),
            valid
        );
    }
    assert!(s.find(A, Graveyard, RUNNER).is_none());
    s.target_object(rival).pay();
    assert!(s.find(A, Graveyard, RUNNER).is_some());
    assert!(!chars(&s.st, rival).has(Keyword::Haste));
    s.pass_all();
    assert!(chars(&s.st, rival).has(Keyword::Haste));
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(!chars(&s.st, rival).has(Keyword::Haste));
}
