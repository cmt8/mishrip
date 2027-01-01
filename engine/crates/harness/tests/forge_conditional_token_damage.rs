//! D-1603. See docs/rules-notes/d1603-conditional-token-damage.md.
use card_model::{CardType, CounterKind, describe::rules_text_in};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const MAGE:&str="Name:Test Ember Guide
ManaCost:2 R
Types:Planeswalker
Loyalty:3
A:AB$ Token | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | TokenScript$ test_raven | TokenOwner$ You | RememberOriginalTokens$ True | SubAbility$ Wait | SpellDescription$ Text.
SVar:Wait:DB$ ImmediateTrigger | TriggerAmount$ Remembered$Amount | ConditionPresent$ Permanent.Red+YouCtrl+Other | Execute$ Burn | SubAbility$ Clear | TriggerDescription$ Text.
SVar:Burn:DB$ DealDamage | NumDmg$ N | ValidTgts$ Any | ConditionPresent$ Permanent.Red+YouCtrl+Other | SpellDescription$ Text.
SVar:N:Count$Valid Creature.YouCtrl
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:[0]: Create a Bird token. When you do, if you control a red permanent other than Test Ember Guide, it deals damage equal to the number of creatures you control to any target.";
const KEEPER:&str="Name:Test Ember Keeper
ManaCost:3
Types:Planeswalker
Loyalty:4
A:AB$ ChooseCard | Cost$ SubCounter<2/LOYALTY> | Planeswalker$ True | Ultimate$ True | Defined$ Opponent | Choices$ Permanent.nonLand | ChooseEach$ Artifact & Creature | ControlledByPlayer$ Chooser | Mandatory$ True | Reveal$ True | SubAbility$ Rest | SpellDescription$ Text.
SVar:Rest:DB$ SacrificeAll | ValidCards$ Permanent.nonLand+OppCtrl+nonChosenCard | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True
Oracle:Each opponent chooses an artifact and a creature from among their nonland permanents, then sacrifices the rest.";
const BIRD: &str = "Name:Test Ember Raven\nManaCost:no cost\nTypes:Creature Bird\nPT:1/1\nOracle:";
const FOX: &str = "Name:Test Ember Fox\nManaCost:R\nTypes:Creature Fox\nPT:2/2\nOracle:";
const MOUSE: &str = "Name:Test Ember Mouse\nManaCost:1\nTypes:Creature Mouse\nPT:1/2\nOracle:";
const SHARD: &str = "Name:Test Ember Shard\nManaCost:1\nTypes:Artifact\nOracle:";
const CAVE: &str = "Name:Test Ember Cave\nManaCost:no cost\nTypes:Artifact Land\nOracle:";
const DOUBLE: &str = "Name:Test Ember Twin\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Creature.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const KILL: &str = "Name:Test Ember End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(players: usize, name: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players as u8),
        forge_test_catalog(
            &[MAGE, KEEPER, FOX, MOUSE, SHARD, CAVE, DOUBLE, KILL],
            &[("test_raven", BIRD)],
        ),
        1603,
    );
    for &p in &[A, B, C][..players] {
        sc.library(p, "Island", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    let id = sc.card(A, Battlefield, name);
    sc.counters(id, CounterKind::LOYALTY, 3);
    sc
}
#[test]
fn the_source_and_opposing_permanents_cannot_satisfy_other() {
    let mut sc = scene(2, "Test Ember Guide");
    sc.card(B, Battlefield, "Test Ember Fox");
    let mut s = Script::new(sc.build());
    let guide = s.find(A, Battlefield, "Test Ember Guide").unwrap();
    let text = rules_text_in(s.st.card_def(guide), &|key| {
        s.st.catalog.find(key).map(|id| s.st.catalog.get(id))
    })
    .join(" ");
    assert!(
        text.contains("When you do, if") && text.contains("red permanent"),
        "{text}"
    );
    s.activate("Test Ember Guide").pass_all();
    assert!(s.find(A, Battlefield, "Test Ember Raven").is_some());
    assert!(s.st.stack.is_empty());
    assert_eq!(s.kind(), ChoiceKind::Priority);
}
#[test]
fn the_condition_and_creature_count_are_checked_again_on_resolution() {
    for remove_red in [true, false] {
        let mut sc = scene(2, "Test Ember Guide");
        let red = sc.card(A, Battlefield, "Test Ember Fox");
        let other = sc.card(A, Battlefield, "Test Ember Mouse");
        sc.card(A, Hand, "Test Ember End");
        let mut s = Script::new(sc.build());
        s.activate("Test Ember Guide").pass_all().target_player(B);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.cast("Test Ember End")
                .target_object(if remove_red { red } else { other })
                .pass_all()
                .pass_all();
            assert_eq!(g.st.player(B).life, if remove_red { 40 } else { 38 });
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn doubled_tokens_give_independent_target_choices() {
    let mut sc = scene(3, "Test Ember Guide");
    sc.cards(A, Battlefield, &["Test Ember Fox", "Test Ember Twin"]);
    let mut s = Script::new(sc.build());
    s.activate("Test Ember Guide").pass_all();
    assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
    s.respond(Response::Order(vec![1, 0]))
        .target_player(B)
        .target_player(C)
        .pass_all()
        .pass_all();
    for p in [B, C] {
        assert_eq!(s.st.player(p).life, 37);
    }
}
#[test]
fn opponents_only_keep_nonland_choices_in_turn_order() {
    let mut sc = scene(3, "Test Ember Keeper");
    let ours = sc.cards(A, Battlefield, &["Test Ember Fox"; 2]);
    let cave = sc.card(B, Battlefield, "Test Ember Cave");
    let theirs = sc.cards(B, Battlefield, &["Test Ember Shard"; 2]);
    let mice = sc.cards(C, Battlefield, &["Test Ember Mouse"; 2]);
    let mut s = Script::new(sc.build());
    s.activate("Test Ember Keeper").pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::KeepPermanent {
            controller: B,
            kind: CardType::Artifact
        }
    );
    assert_eq!(s.who(), B);
    assert!(!s.options().contains(&OptionDesc::Card { card: cave }));
    s.pick("shard", |_, o| *o == OptionDesc::Card { card: theirs[0] });
    assert_eq!(s.who(), C);
    s.pick("mouse", |_, o| *o == OptionDesc::Card { card: mice[0] });
    for id in [ours[0], ours[1], cave, theirs[0], mice[0]] {
        assert!(s.st.still_there(id));
    }
    for id in [theirs[1], mice[1]] {
        assert!(!s.st.still_there(id));
    }
}
#[test]
fn mismatched_guards_and_nonland_sacrifice_stay_blocked() {
    for invalid in [
        MAGE.replacen(
            "Permanent.Red+YouCtrl+Other",
            "Permanent.Blue+YouCtrl+Other",
            1,
        ),
        MAGE.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        MAGE.replace("if you control", "unless you control"),
        KEEPER.replace("Permanent.nonLand+OppCtrl", "Permanent.nonLand"),
    ] {
        assert!(!forge_test_blockers(&invalid).is_empty(), "{invalid}");
    }
}
