//! D-567. See docs/rules-notes/d567-exiled-abilities.md.
use card_model::{CounterKind::PlusOne, ManaType, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Archive Pot";
const POT: &str = "Name:Test Archive Pot\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl+counters_GE1_P1P1 | EffectZone$ Battlefield | GainsAbilitiesOf$ Creature.ExiledWithSource | GainsAbilitiesOfZones$ Exile | Description$ Text.\n\
A:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | RememberChanged$ True | ValidTgts$ Card | SubAbility$ Watch | SpellDescription$ Text.\n\
SVar:Watch:DB$ ImmediateTrigger | ConditionDefined$ Remembered | ConditionPresent$ Creature | ConditionCompare$ GE1 | Execute$ Grow | SubAbility$ Clean | TriggerDescription$ Text.\n\
SVar:Grow:DB$ PutCounter | ValidTgts$ Creature.YouCtrl | CounterType$ P1P1 | CounterNum$ 1\n\
SVar:Clean:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile target card from a graveyard. When a creature card is exiled this way, put a +1/+1 counter on target creature you control.";
const REED: &str = "Test Reed Dancer";
const ELF: &str = "Name:Test Reed Dancer\nManaCost:0\nTypes:Creature Elf\nPT:1/2\nK:Flying\nA:AB$ PutCounter | Cost$ 0 | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.\nOracle:Text.";
const WOLF: &str = "Test Reed Wolf";
const CUB: &str = "Name:Test Reed Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/1\nOracle:";
const PULL: &str = "Name:Test Pull\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const LIFT: &str = "Name:Test Lift\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Artifact | SpellDescription$ Text.\nOracle:Text.";
fn scene(source: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[source, ELF, CUB, PULL, LIFT], &[]),
        567,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn gained(s: &Script, id: ObjectId) -> Vec<u32> {
    chars(&s.st, id)
        .abilities
        .iter()
        .filter_map(|a| a.gained_from)
        .collect()
}
#[test]
fn cr_607_2a_apply_the_grant_only_after_the_reflexive_counter() {
    let mut sc = scene(POT);
    let pot = sc.card(A, Battlefield, NAME);
    let mine = sc.card(A, Battlefield, WOLF);
    let other = sc.card(A, Battlefield, WOLF);
    let theirs = sc.card(B, Battlefield, WOLF);
    sc.counters(theirs, PlusOne, 1);
    let donor = sc.card(B, Graveyard, REED);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(pot)).join(" ");
    assert!(
        text.contains("activated abilities of creature cards exiled with"),
        "{text}"
    );
    s.activate(NAME).target_object(donor).pay().pass_all();
    assert!(gained(&s, mine).is_empty());
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(mine).pass_all();
        let exiled = g.find(B, Exile, REED).unwrap();
        assert_ne!(donor, exiled);
        assert_eq!(gained(g, mine), [exiled.0]);
        assert!(gained(g, theirs).is_empty() && gained(g, other).is_empty());
        assert!(chars(&g.st, mine).keywords.is_empty());
        let view = player_view(&g.st, B);
        let granted = &view
            .battlefield
            .iter()
            .find(|o| o.id == mine)
            .unwrap()
            .granted;
        assert_eq!(granted.len(), 1);
        assert_eq!(granted[0].gained_from, Some(exiled.0));
        g.activate(WOLF).pay().pass_all();
        assert_eq!(g.st.object(mine).counters_of(PlusOne), 2);
        assert!(!g.has(|_, o| matches!(o,OptionDesc::ActivateAbility{source,..}if *source==mine)));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_400_7_recast_does_not_relink_but_activation_still_resolves() {
    let mut sc = scene(POT);
    let pot = sc.card(A, Battlefield, NAME);
    let mine = sc.card(A, Battlefield, WOLF);
    let donor = sc.card(B, Graveyard, REED);
    sc.card(A, Hand, "Test Lift");
    let mut s = Script::new(sc.build());
    s.activate(NAME)
        .target_object(donor)
        .pay()
        .pass_all()
        .target_object(mine)
        .pass_all();
    s.activate(WOLF)
        .pay()
        .cast("Test Lift")
        .target_object(pot)
        .pay()
        .pass_all();
    assert!(gained(&s, mine).is_empty());
    s.pass_all().cast(NAME).pay().pass_all();
    assert!(s.find(B, Exile, REED).is_some());
    assert!(gained(&s, mine).is_empty());
    assert_eq!(s.st.object(mine).counters_of(PlusOne), 2);
}
#[test]
fn cr_607_2a_other_exile_and_wrong_card_type_do_not_grant() {
    for card in [REED, "Forest"] {
        let mut sc = scene(POT);
        sc.card(A, Battlefield, NAME);
        let mine = sc.card(A, Battlefield, WOLF);
        sc.counters(mine, PlusOne, 1);
        let donor = sc.card(B, Graveyard, card);
        sc.card(A, Hand, "Test Pull");
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_object(donor).pay();
        if card == REED {
            s.cast("Test Pull").target_object(donor).pay().pass_all();
        }
        s.pass_all();
        assert!(s.find(B, Exile, card).is_some());
        assert!(gained(&s, mine).is_empty());
        assert_eq!(s.st.object(mine).counters_of(PlusOne), 1);
        assert!(s.has(|_, o| matches!(o, OptionDesc::Pass)));
    }
}
#[test]
fn cr_305_6_multiple_linked_land_cards_grant_intrinsic_mana_abilities() {
    let pot = format!(
        "{}T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\nSVar:Take:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ 3 | ValidTgts$ Land.YouOwn | Origin$ Graveyard | Destination$ Exile\nOracle:Text.",
        POT.split("A:AB")
            .next()
            .unwrap()
            .replace("Creature.ExiledWithSource", "Land.ExiledWithSource")
            .replace("+counters_GE1_P1P1", "")
    );
    let mut sc = scene(&pot);
    sc.card(A, Hand, NAME);
    let mine = sc.card(A, Battlefield, WOLF);
    let blue = sc.card(A, Graveyard, "Island");
    let green = sc.card(A, Graveyard, "Forest");
    sc.card(A, Graveyard, "Swamp");
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass_all()
        .target_object(blue)
        .target_object(green)
        .respond(Response::Pick(vec![]))
        .pass_all();
    assert_eq!(gained(&s, mine).len(), 2);
    s.tap(WOLF, ManaType::Blue);
    assert!(s.st.object(mine).tapped);
}
#[test]
fn missing_or_mismatched_links_stay_blocked() {
    for bad in [
        POT.replace("ExiledWithSource","Exiled"),
        POT.replace("Zones$ Exile","Zones$ Library"),
        format!("{}Oracle:Text.",POT.split("A:AB").next().unwrap()),
        POT.replace("A:AB","A:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nA:AB"),
    ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}

#[test]
fn cr_611_3a_new_token_gets_the_ability_from_the_same_trigger() {
    let source = format!(
        "{}T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Take | TriggerDescription$ Text.\nSVar:Take:DB$ ChangeZone | TargetMin$ 0 | TargetMax$ 1 | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SubAbility$ Bake\nSVar:Bake:DB$ Token | TokenScript$ test_food | TokenOwner$ You\nOracle:Text.",
        POT.split("A:AB")
            .next()
            .unwrap()
            .replace("Creature.YouCtrl+counters_GE1_P1P1", "Food.YouCtrl")
    );
    let tokens = [(
        "test_food",
        "Name:Test Cake\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
    )];
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&source, ELF], &tokens),
        567,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, NAME);
    let donor = sc.card(B, Graveyard, REED);
    let mut s = Script::new(sc.build());
    s.cast(NAME)
        .pay()
        .pass_all()
        .target_object(donor)
        .pass_all();
    let food = s.find(A, Battlefield, "Test Cake").unwrap();
    let exiled = s.find(B, Exile, REED).unwrap();
    assert_eq!(gained(&s, food), [exiled.0]);
    s.activate("Test Cake").pay().pass_all();
    assert_eq!(s.st.object(food).counters_of(PlusOne), 1);
}

// D-2630. Use the printed exile activation on a permanent that
// grants itself the activated abilities of everything it imprints.
const BRIDGE: &str = "Test Tuning Fork";
const FORK: &str = "Name:Test Tuning Fork\nManaCost:0\nTypes:Artifact Creature Construct\nPT:2/3\n\
S:Mode$ Continuous | EffectZone$ Battlefield | AffectedDefined$ Self | GainsAbilitiesOfZones$ Exile | GainsAbilitiesOf$ Card.IsImprinted+ExiledWithSource | Description$ Text.\n\
A:AB$ ChangeZone | Cost$ T | ValidTgts$ Artifact | Origin$ Graveyard | Destination$ Exile | Imprint$ True | SpellDescription$ Text.\n\
T:Mode$ ChangesZone | Static$ True | Origin$ Exile | Destination$ Any | ValidCard$ Card.IsImprinted+ExiledWithSource | Execute$ Forget\n\
SVar:Forget:DB$ Pump | ForgetImprinted$ TriggeredCard\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Static$ True | Execute$ Reset\n\
SVar:Reset:DB$ Cleanup | ClearImprinted$ True\nOracle:Text.";
const SPRING: &str = "Name:Test Green Chime\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Produced$ G | Cost$ T | SpellDescription$ Text.\nOracle:Text.";
const FETCH: &str = "Name:Test Retrieve\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | Destination$ Graveyard | ChangeNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn tuning() -> Scenario {
    let donor = ELF.replace("Creature Elf", "Artifact Creature Elf");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FORK, SPRING, &donor, FETCH, LIFT, PULL, CUB], &[]),
        2630,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn next_turn(s: &mut Script) {
    use engine_core::ChoiceKind;
    for _ in 0..70 {
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("{k:?}"),
        };
        if s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.kind() == ChoiceKind::Priority
        {
            return;
        }
    }
    panic!("missed main phase");
}
fn use_fork(s: &mut Script, recipient: ObjectId, donor: Option<ObjectId>) {
    s.pick("activate the selected ability",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==recipient && ability.gained_from==donor.map(|d|d.0)));
}
#[test]
fn cr_607_2a_only_the_permanent_that_imprinted_these_cards_gains_their_abilities() {
    let mut sc = tuning();
    let fork = sc.card(A, Battlefield, BRIDGE);
    let other = sc.card(A, Battlefield, BRIDGE);
    let dancer = sc.card(B, Graveyard, REED);
    let chime = sc.card(A, Graveyard, "Test Green Chime");
    let wolf = sc.card(B, Graveyard, WOLF);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(fork)).join(" ");
    assert!(
        text.contains("activated abilities of cards exiled with"),
        "{text}"
    );
    use_fork(&mut s, fork, None);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::Target {target:engine_core::stack::Target::Object(id)} if *id==wolf)));
    s.target_object(dancer).pay().pass_all();
    let exiled = s.find(B, Exile, REED).unwrap();
    assert_eq!(gained(&s, fork), [exiled.0]);
    assert!(chars(&s.st, fork).keywords.is_empty());
    use_fork(&mut s, fork, Some(exiled));
    s.pay().pass_all();
    assert_eq!(s.st.object(fork).counters_of(PlusOne), 1);
    assert!(!s.has(|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==fork && ability.gained_from.is_some())));
    next_turn(&mut s);
    use_fork(&mut s, fork, None);
    s.target_object(chime).pay().pass_all();
    next_turn(&mut s);
    let mut grants = gained(&s, fork);
    grants.sort();
    assert_eq!(
        grants,
        [exiled.0, s.find(A, Exile, "Test Green Chime").unwrap().0]
    );
    assert!(gained(&s, other).is_empty());
    s.tap(BRIDGE, ManaType::Green);
    assert!(s.st.object(fork).tapped);
}
#[test]
fn cr_400_7_the_grant_ends_on_exit_without_removing_the_stack_ability() {
    let mut sc = tuning();
    let fork = sc.card(A, Battlefield, BRIDGE);
    let donor = sc.card(B, Graveyard, REED);
    sc.card(A, Hand, "Test Retrieve");
    let mut s = Script::new(sc.build());
    s.activate(BRIDGE).target_object(donor).pay().pass_all();
    let exiled = s.find(B, Exile, REED).unwrap();
    use_fork(&mut s, fork, Some(exiled));
    s.pay().cast("Test Retrieve").target_object(exiled).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pass_all();
        assert!(gained(game, fork).is_empty());
        assert_eq!(game.st.object(fork).counters_of(PlusOne), 0);
        game.pass_all();
        assert_eq!(game.st.object(fork).counters_of(PlusOne), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_607_5_an_identical_gained_exile_activation_does_not_feed_the_printed_link() {
    let mut sc = tuning();
    let fork = sc.card(A, Battlefield, BRIDGE);
    let twin = sc.card(B, Graveyard, BRIDGE);
    let donor = sc.card(A, Graveyard, REED);
    sc.card(A, Hand, "Test Lift");
    let mut s = Script::new(sc.build());
    s.activate(BRIDGE).target_object(twin).pay().pass_all();
    next_turn(&mut s);
    let exiled = s.find(B, Exile, BRIDGE).unwrap();
    use_fork(&mut s, fork, Some(exiled));
    s.target_object(donor).pay().pass_all();
    assert!(s.find(A, Exile, REED).is_some());
    assert_eq!(gained(&s, fork), [exiled.0]);
    s.cast("Test Lift")
        .target_object(fork)
        .pay()
        .pass_all()
        .cast(BRIDGE)
        .pay()
        .pass_all();
    let recast = s.find(A, Battlefield, BRIDGE).unwrap();
    assert_ne!(fork, recast);
    assert!(gained(&s, recast).is_empty());
}
#[test]
fn the_activated_imprint_pair_needs_both_cleanup_records_and_a_unique_source() {
    for bad in [
        FORK.replace("Imprint$ True","Imprint$ False"),
        FORK.replace("Zones$ Exile","Zones$ Graveyard"),
        FORK.replace("ClearImprinted$ True","ClearImprinted$ False"),
        FORK.replace("ForgetImprinted$ TriggeredCard","ForgetImprinted$ Self"),
        FORK.replace("A:AB","A:AB$ ChangeZone | Cost$ 0 | ValidTgts$ Artifact | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nA:AB"),
        FORK.lines().filter(|l|!l.contains("Execute$ Forget")).collect::<Vec<_>>().join("\n"),
        FORK.replace("AffectedDefined$ Self","AffectedDefined$ ChosenCard"),
    ]{assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");}
}
