//! D-436. See docs/rules-notes/d436-ascend.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const CAPTAIN: &str = "Name:Test Tower Captain
ManaCost:0
Types:Creature Elf
PT:1/1
K:Ascend
S:Mode$ Continuous | Affected$ Creature.Elf+YouCtrl | AddPower$ 2 | AddToughness$ 2 | Condition$ Blessing | IsPresent$ Card.Self | Description$ Text.
S:Mode$ CantAttack,CantBlock | ValidCard$ Card.Self | CheckSVar$ X | Description$ Text.
SVar:X:Count$Blessing.0.1
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Gain | Blessing$ True | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 3
Oracle:Text.";
const NAME: &str = "Test Tower Captain";
const STONE: &str = "Test Tower Stone";
const LAND: &str = "Name:Test Tower Stone
ManaCost:no cost
Types:Land
K:Ascend
A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.
A:AB$ Draw | Cost$ T | Activation$ Blessing | SpellDescription$ Text.
Oracle:Text.";
const SPELL: &str = "Name:Test Tower Wind
ManaCost:0
Types:Instant
K:Ascend
A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.
SVar:X:Count$Blessing.3.1
Oracle:Text.";
const FALL: &str = "Name:Test Tower Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CURSE: &str = "Name:Test Tower Curse\nManaCost:0\nTypes:Instant\nK:Ascend\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BRIDGE: &str = "Name:Test Tower Bridge
ManaCost:0
Types:Instant
A:SP$ Token | TokenScript$ test_elf | SubAbility$ Gain | SpellDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 2 | Condition$ Blessing
Oracle:Text.";
const WATCH: &str = "Name:Test Tower Bell
ManaCost:1
Types:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.YouCtrl+powerGE3 | Blessing$ True | TriggerZones$ Battlefield | Execute$ Gain | TriggerDescription$ Text.
SVar:Gain:DB$ GainLife | LifeAmount$ 4
Oracle:Text.";
const ELF: &str = "Name:Test Tower Elf\nManaCost:no cost\nTypes:Creature Elf\nPT:1/1\nOracle:";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[CAPTAIN, LAND, SPELL, FALL, CURSE, BRIDGE, WATCH],
            &[("test_elf", ELF)],
        ),
        436,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn cr_702_131b_and_d_the_tenth_permanent_turns_on_the_lord_before_triggers_and_the_next_instruction()
 {
    let mut sc = scene();
    let captain = sc.card(A, Battlefield, NAME);
    // The static restriction is live even before the designation is obtained.
    sc.card(A, Battlefield, "Test Tower Bell");
    sc.cards(A, Battlefield, &["Forest"; 7]);
    sc.card(A, Hand, "Test Tower Bridge");
    let mut s = Script::new(sc.build());
    assert!(!s.st.player(A).citys_blessing);
    assert_eq!(chars(&s.st, captain).power, Some(1));
    let text = rules_text(s.st.card_def(captain)).join(" ");
    assert!(
        text.contains("unless you have the city's blessing"),
        "{text}"
    );
    s.cast("Test Tower Bridge").pay().pass_all();
    assert!(s.st.player(A).citys_blessing);
    assert_eq!(chars(&s.st, captain).power, Some(3));
    assert_eq!(s.st.player(A).life, 42);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 46);
}
#[test]
fn cr_702_131c_each_player_keeps_the_designation_after_departures_and_reload() {
    let mut sc = scene();
    for p in [A, B] {
        sc.cards(p, Battlefield, &["Forest"; 9]);
        sc.card(p, Battlefield, NAME);
    }
    sc.card(A, Hand, "Test Tower Fall");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Tower Fall").target_object(id).pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::GotCitysBlessing { .. })), 2);
    let loaded = load_json(&save_json(&s.st)).unwrap();
    for p in [A, B] {
        assert!(loaded.player(p).citys_blessing);
        assert!(player_view(&loaded, B).players[p.index()].citys_blessing);
    }
    assert_eq!(loaded.state_hash(), s.st.state_hash());
}
#[test]
fn cr_702_131a_spell_checks_only_on_resolution_before_its_other_text() {
    for n in [9, 10] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &vec!["Forest"; n]);
        sc.card(A, Hand, "Test Tower Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Tower Wind").pay();
        assert!(!s.st.player(A).citys_blessing);
        s.pass_all();
        assert_eq!(s.st.player(A).citys_blessing, n == 10);
        assert_eq!(s.st.player(A).life, if n == 10 { 43 } else { 41 });
    }
}
#[test]
fn cr_608_2b_no_blessing_from_a_spell_with_no_legal_target() {
    let mut sc = scene();
    sc.cards(A, Battlefield, &["Forest"; 10]);
    let id = sc.card(B, Battlefield, NAME);
    sc.cards(A, Hand, &["Test Tower Curse", "Test Tower Fall"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Tower Curse").target_object(id).pay();
    s.cast("Test Tower Fall")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(!s.st.player(A).citys_blessing);
}
#[test]
fn cr_702_131b_a_land_can_grant_its_own_activation_condition() {
    for n in [8, 9] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &vec!["Forest"; n]);
        let id = sc.card(A, Battlefield, STONE);
        let s = Script::new(sc.build());
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..} if *source==id)),
            n == 9
        );
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(
            text.contains("Ascend")
                && text.contains("Activate only if you have the city's blessing"),
            "{text}"
        );
    }
}
#[test]
fn cr_508_1c_combat_restriction_checks_the_blessing() {
    for n in [8, 9] {
        let mut sc = scene();
        sc.turn(A, Step::BeginningOfCombat);
        sc.cards(A, Battlefield, &vec!["Forest"; n]);
        sc.card(A, Battlefield, NAME);
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.kind() == ChoiceKind::DeclareAttackers, n == 9);
    }
}
#[test]
fn malformed_conditions_and_unrecognized_keywords_stay_blocked() {
    for bad in [
        CAPTAIN.replace("Blessing$ True", "Blessing$ Maybe"),
        CAPTAIN.replace("Count$Blessing.0.1", "Count$Blessing.X.1"),
        CAPTAIN.replace("K:Ascend", "K:Ascend:2"),
        CAPTAIN.replace(
            "Condition$ Blessing",
            "Condition$ Blessing | PresentCompare$ GE2",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn cr_702_131d_the_tenth_permanent_created_before_a_conditional_copy_counts_itself() {
    let den:&str="Name:Test Tower Den
ManaCost:1
Types:Creature Elf
PT:2/2
K:Ascend
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Life | Execute$ Call | TriggerZones$ Battlefield | TriggerDescription$ Text.
SVar:Call:DB$ Token | TokenScript$ test_elf | TokenOwner$ You | SubAbility$ More
SVar:More:DB$ CopyPermanent | Condition$ Blessing | Defined$ Valid Card.token+YouCtrl+ThisTurnEntered
SVar:Life:Count$LifeYouGainedThisTurn
Oracle:Text.";
    for n in [7, 8] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[den, SPELL], &[("test_elf", ELF)]),
            436,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PostcombatMain);
        sc.cards(A, Battlefield, &vec!["Forest"; n]);
        sc.card(A, Battlefield, "Test Tower Den");
        sc.card(A, Hand, "Test Tower Wind");
        let mut s = Script::new(sc.build());
        s.cast("Test Tower Wind").pay().pass_all();
        assert!(!s.st.player(A).citys_blessing);
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).citys_blessing, n == 8);
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            if n == 8 { 2 } else { 1 }
        );
    }
}
#[test]
fn cr_704_the_tenth_permanent_can_die_immediately() {
    let card = CAPTAIN
        .replace("1/1", "0/0")
        .replace("Creature.Elf+YouCtrl", "Creature.Fox+YouCtrl");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&card], &[]),
        436,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 9]);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast(NAME).pay().pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    assert!(s.st.player(A).citys_blessing);
}
#[test]
fn cr_608_2c_a_blessed_draw_replaces_the_shared_draw() {
    let gift:&str="Name:Test Tower Gift
ManaCost:1
Types:Enchantment
K:Ascend
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Share | TriggerDescription$ Text.
SVar:Share:DB$ Draw | Defined$ Player | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ0 | SubAbility$ Mine
SVar:Mine:DB$ Draw | Defined$ You | ConditionCheckSVar$ X | ConditionSVarCompare$ EQ1
SVar:X:Count$Blessing.1.0
Oracle:At the beginning of combat on your turn, each player draws a card. If you have the city's blessing, instead you draw a card.";
    for n in [8, 9] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[gift], &[]),
            436,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::PrecombatMain);
        sc.cards(A, Battlefield, &vec!["Forest"; n]);
        let id = sc.card(A, Battlefield, "Test Tower Gift");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(id)).join(" ");
        assert!(text.contains("Otherwise, each player draws"), "{text}");
        s.pass_all().pass_all();
        assert_eq!(s.st.player(A).drawn_this_turn, 1);
        assert_eq!(s.st.player(B).drawn_this_turn, u32::from(n == 8));
    }
}
