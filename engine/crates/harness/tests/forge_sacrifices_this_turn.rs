//! D-1136. See docs/rules-notes/d1136-sacrifices-this-turn.md.
use card_model::{SacrificeKind as K, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, player_view, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOOD: &str = "Name:Test Pudding\nManaCost:0\nTypes:Artifact Food\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const CLUE: &str = "Name:Test Key\nManaCost:1\nTypes:Artifact Clue\nOracle:";
const END: &str = "Name:Test Supper\nManaCost:0\nTypes:Enchantment\n\
T:Mode$ Phase | Phase$ End of Turn | TriggerZones$ Battlefield | ValidPlayer$ You | CheckSVar$ Feast | OptionalDecider$ You | Execute$ Gift | TriggerDescription$ Text.\n\
SVar:Gift:DB$ GainLife | LifeAmount$ 4\nSVar:Feast:PlayerCountPropertyYou$SacrificedThisTurn Food\nOracle:At the beginning of your end step, if you sacrificed a Food this turn, you may gain 4 life.";
const LINK: &str = "Name:Test Echo Vault\nManaCost:3\nTypes:Enchantment\n\
T:Mode$ Sacrificed | ValidCard$ Permanent.!token | Execute$ File | TriggerZones$ Battlefield | ValidPlayer$ You | TriggerDescription$ Text.\n\
SVar:File:DB$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile\n\
S:Mode$ Continuous | Affected$ Card.ExiledWithSource | AffectedZone$ Exile | Condition$ PlayerTurn | MayPlay$ True | CheckSVar$ X | Description$ Text.\n\
SVar:X:PlayerCountPropertyYou$SacrificedThisTurn Permanent.!token\nOracle:Text.";
const COUNT: &str = "Name:Test Recount\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:PlayerCountPropertyYou$SacrificedThisTurn Permanent\nOracle:Text.";
const TAKE: &str = "Name:Test Borrow\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Smash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Ash\nManaCost:2\nTypes:Enchantment\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Graveyard | ValidCard$ Card.!token+OppOwn | ReplaceWith$ Banish | Description$ Text.\nSVar:Banish:DB$ ChangeZone | Hidden$ True | Origin$ All | Destination$ Exile | Defined$ ReplacedCard\nOracle:Text.";
const ALL: &str = "Name:Test Reset\nManaCost:0\nTypes:Instant\nA:SP$ SacrificeAll | ValidCards$ Artifact | SpellDescription$ Text.\nOracle:Text.";
const CREATE: &str = "Name:Test Bake\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_food | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_food",
    "Name:Test Snack\nManaCost:no cost\nColors:colorless\nTypes:Artifact Food\nOracle:",
);
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[FOOD, CLUE, END, LINK, COUNT, TAKE, KILL, EXILE, ALL, CREATE],
            &[TOKEN],
        ),
        1136,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc
}
#[test]
fn a_sacrifice_cost_precedes_the_source_and_reset_occurs_at_the_turn_boundary() {
    for destroy in [false, true] {
        let mut sc = scene();
        let pudding = sc.card(A, Battlefield, "Test Pudding");
        sc.cards(A, Hand, &["Test Supper", "Test Smash"]);
        let mut g = Script::new(sc.build());
        if destroy {
            g.cast("Test Smash").target_object(pudding).pass_all();
        } else {
            g.activate("Test Pudding").pay();
            assert_eq!(g.st.player(A).sacrifices_this_turn[&K::Food], 1);
            g.pass_all();
        }
        g.cast("Test Supper").pass_all();
        let id = g.find(A, Battlefield, "Test Supper").unwrap();
        let words = rules_text(g.st.card_def(id)).join(" ");
        assert!(
            words.contains("if you sacrificed a Food this turn"),
            "{words}"
        );
        g.pass_all();
        assert_eq!(g.st.turn.step, Step::End);
        assert_eq!(g.st.stack.len(), usize::from(!destroy));
        if !destroy {
            g.pass_all().pick("accept", |_, o| *o == OptionDesc::Accept);
            assert_eq!(g.st.player(A).life, 45);
        }
        g.pass_all();
        assert_eq!(g.st.turn.active, B);
        assert!(g.st.player(A).sacrifices_this_turn.is_empty());
    }
}
#[test]
fn pre_batch_controller_and_type_count_even_if_the_card_is_exiled_instead() {
    let mut sc = scene();
    let stolen = sc.card(B, Battlefield, "Test Pudding");
    sc.card(A, Battlefield, "Test Ash");
    sc.card(B, Battlefield, "Test Key");
    sc.cards(
        A,
        Hand,
        &["Test Borrow", "Test Bake", "Test Reset", "Test Recount"],
    );
    let mut g = Script::new(sc.build());
    g.cast("Test Borrow").target_object(stolen).pass_all();
    g.cast("Test Bake").pass_all();
    g.cast("Test Reset").pass_all();
    assert!(g.find(B, Exile, "Test Pudding").is_some());
    let view = player_view(&g.st, B);
    let history = &view.players[0].sacrifices_this_turn;
    assert_eq!(history[&K::Permanent], 2);
    assert_eq!(history[&K::Nontoken], 1);
    assert_eq!(history[&K::Food], 2);
    assert_eq!(history[&K::Artifact], 2);
    assert!(!history.contains_key(&K::Clue));
    assert_eq!(view.players[1].sacrifices_this_turn[&K::Clue], 1);
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    let n = g.events.len();
    for s in [&mut g, &mut saved] {
        s.cast("Test Recount").pass_all();
        assert_eq!(s.st.player(A).life, 42);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
    assert_eq!(&g.events[n..], saved.events);
}
fn offered(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::PlayLand{card} if *card==id))
}
#[test]
fn the_linked_land_needs_a_nontoken_sacrifice_and_the_sources_permission() {
    let mut sc = scene();
    let source = sc.card(A, Battlefield, "Test Echo Vault");
    sc.cards(
        A,
        Hand,
        &["Test Bake", "Test Reset", "Test Pudding", "Test Smash"],
    );
    let other = sc.card(A, Exile, "Island");
    let mut g = Script::new(sc.build());
    g.cast("Test Bake").pass_all().cast("Test Reset").pass_all();
    assert!(g.st.stack.is_empty());
    assert!(
        !g.st
            .player(A)
            .sacrifices_this_turn
            .contains_key(&K::Nontoken)
    );
    g.cast("Test Pudding")
        .pass_all()
        .activate("Test Pudding")
        .pay();
    assert_eq!(g.st.stack.len(), 2);
    g.pass_all().pass_all();
    let land = g.find(A, Exile, "Forest").unwrap();
    assert!(offered(&g, land) && !offered(&g, other));
    g.cast("Test Smash").target_object(source).pass_all();
    assert!(!offered(&g, land));
}
#[test]
fn reject_unsupported_sacrifice_filters() {
    for bad in [
        END.replace("Turn Food", "Turn Food.YouOwn"),
        END.replace("PropertyYou", "PropertyOpponent"),
        COUNT.replace("Turn Permanent", "Turn Creature"),
        LINK.replace("Permanent.!token", "Permanent.!token+YouOwn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn a_static_bonus_and_a_cost_reduction_read_the_current_players_history() {
    let reward = "Name:Test Rusher\nManaCost:R\nTypes:Creature Fox\nPT:2/1\n\
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Menace | AddPower$ 1 | CheckSVar$ Paid | Description$ Text.\n\
SVar:Paid:PlayerCountPropertyYou$SacrificedThisTurn Permanent\nOracle:Text.";
    let discount = "Name:Test Grant\nManaCost:2 G\nTypes:Creature Fox\nPT:3/3\n\
S:Mode$ ReduceCost | ValidCard$ Card.Self | EffectZone$ All | Type$ Spell | Amount$ 2 | CheckSVar$ X | Description$ Text.\n\
SVar:X:PlayerCountPropertyYou$SacrificedThisTurn Artifact\nOracle:This spell costs {2} less to cast if you've sacrificed an artifact this turn.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[FOOD, reward, discount], &[]),
        1136,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 6);
    }
    sc.cards(A, Battlefield, &["Test Pudding", "Forest"]);
    let mine = sc.card(A, Battlefield, "Test Rusher");
    let theirs = sc.card(B, Battlefield, "Test Rusher");
    sc.card(A, Hand, "Test Grant");
    let mut g = Script::new(sc.build());
    assert!(!g.can_cast("Test Grant"));
    assert_eq!(engine_core::layers::chars(&g.st, mine).power, Some(2));
    g.activate("Test Pudding").pay().pass_all();
    assert_eq!(engine_core::layers::chars(&g.st, mine).power, Some(3));
    assert_eq!(engine_core::layers::chars(&g.st, theirs).power, Some(2));
    g.cast("Test Grant").pay().pass_all();
    assert!(g.find(A, Battlefield, "Test Grant").is_some());
}
