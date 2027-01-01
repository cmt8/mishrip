//! D-1106. CR 303.4j, 601.2i, 603.2, 701.3 and 706.
use engine_core::{
    Event, GameConfig, ObjectId, PlayerId, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const AURA: &str = "Name:Test Wandering Bell\nManaCost:2\nTypes:Enchantment Aura\nK:Enchant:Player\n\
T:Mode$ SpellCast | ValidCard$ Card.nonCreature | ValidActivatingPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Die | TriggerDescription$ Text.\n\
SVar:Die:DB$ RollDice | Sides$ 4 | ResultSVar$ Face | SubAbility$ Burn\n\
SVar:Burn:DB$ DealDamage | Defined$ TriggeredActivator | NumDmg$ Face | SubAbility$ Pick\n\
SVar:Pick:DB$ ChoosePlayer | Defined$ You | Choices$ Player.Opponent+!EnchantedBy | Random$ True | SubAbility$ Link\n\
SVar:Link:DB$ Attach | Defined$ ChosenPlayer | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearChosenPlayer$ True\nOracle:Text.";
const RAIN: &str = "Name:Test Bell Rain\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Bell Wolf\nManaCost:0\nTypes:Creature Wolf\nPT:1/2\nOracle:";
const SHIELD: &str = "Name:Test Bell Guard\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Bell Shelter\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Protection from everything | Description$ Text.\nOracle:Text.";
const DISPEL: &str = "Name:Test Bell Crack\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";

fn scene(n: u8, seed: u64) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&[AURA, RAIN, WOLF, SHIELD, SAFE, DISPEL], &[]),
        seed,
    );
    for p in (0..n).map(PlayerId) {
        sc.library(p, "Forest", 10);
    }
    let id = sc.card(B, Battlefield, "Test Wandering Bell");
    sc.attach_to_player(id, A);
    sc.cards(A, Hand, &["Test Bell Rain"; 2]);
    sc.turn(A, Step::PrecombatMain);
    (sc, id)
}

fn rolled(s: &Script, count: usize) -> i32 {
    let dice = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::DiceRolled {
                player,
                sides,
                natural,
                ..
            } => {
                assert_eq!((*player, *sides), (B, 4));
                Some(natural[0] as i32)
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(dice.len(), count);
    dice.iter().sum()
}

#[test]
fn pending_triggers_each_hit_the_caster_and_exclude_the_current_host() {
    let (sc, id) = scene(3, 1106);
    let mut s = Script::new(sc.build());
    let timestamp = s.st.object(id).timestamp;
    s.cast("Test Bell Rain")
        .pay()
        .cast("Test Bell Rain")
        .pay()
        .pass_all();
    let moved = s.st.object(id).timestamp;
    assert!(moved > timestamp);
    assert_eq!(s.st.object(id).attached_player, Some(C));
    assert_eq!(s.st.player(A).life, 40 - rolled(&s, 1));
    // Resolve the second spell and then the first trigger.
    s.pass_all().pass_all();
    assert!(s.st.object(id).timestamp > moved);
    assert_eq!(s.st.object(id).attached_player, Some(A));
    assert_eq!(s.st.player(A).life, 42 - rolled(&s, 2));
    assert_eq!(s.st.player(C).life, 40);
}

#[test]
fn no_other_opponent_or_an_illegal_attachment_leaves_the_aura_in_place() {
    for (n, other, host) in [
        (2, None, A),
        (3, Some("Test Bell Shelter"), A),
        (3, Some("Test Bell Guard"), C),
    ] {
        let (mut sc, id) = scene(n, 1106);
        if let Some(card) = other {
            sc.card(C, Battlefield, card);
        }
        let mut s = Script::new(sc.build());
        let timestamp = s.st.object(id).timestamp;
        s.cast("Test Bell Rain").pay().pass_all();
        assert_eq!(s.st.player(A).life, 40 - rolled(&s, 1));
        assert_eq!(s.st.object(id).attached_player, Some(host));
        assert_eq!(s.st.object(id).timestamp == timestamp, host == A);
        assert_eq!(
            s.count(|e| matches!(e, Event::AttachedToPlayer { .. })),
            usize::from(host != A)
        );
    }
}

#[test]
fn a_departed_source_still_deals_damage_and_neither_creatures_nor_other_casters_trigger_it() {
    let (mut sc, id) = scene(3, 1106);
    sc.card(A, Hand, "Test Bell Wolf");
    sc.card(B, Hand, "Test Bell Crack");
    let mut s = Script::new(sc.build());
    s.cast("Test Bell Wolf").pay().pass_all();
    assert!(s.find(A, Battlefield, "Test Bell Wolf").is_some());
    s.cast("Test Bell Rain").pay().pass();
    s.cast("Test Bell Crack").target_object(id).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Wandering Bell").is_some());
    assert_eq!(rolled(&s, 0), 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40 - rolled(&s, 1));
    assert_eq!(s.count(|e| matches!(e, Event::AttachedToPlayer { .. })), 0);
}

#[test]
fn random_selection_is_replayable_and_does_not_retry_a_protected_opponent() {
    let mut seen = [false; 2];
    for seed in 0..16 {
        let (mut sc, id) = scene(4, seed);
        sc.card(C, Battlefield, "Test Bell Shelter");
        let mut s = Script::new(sc.build());
        s.cast("Test Bell Rain").pay();
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        s.pass_all();
        replay.pass_all();
        assert_eq!(save_json(&s.st), save_json(&replay.st));
        let host = s.st.object(id).attached_player;
        assert!(host == Some(A) || host == Some(D));
        seen[usize::from(host == Some(D))] = true;
    }
    assert_eq!(seen, [true, true]);
}

#[test]
fn incomplete_or_different_instructions_stay_blocked() {
    for bad in [
        AURA.replace("TriggeredActivator", "Player.EnchantedBy"),
        AURA.replace("Random$ True", "Random$ False"),
        AURA.replace("!EnchantedBy", "EnchantedBy"),
        AURA.replace("ChosenPlayer |", "You |"),
        AURA.replace("ClearChosenPlayer$ True", "ClearChosenPlayer$ False"),
        AURA.replace("Enchant:Player", "Enchant:Creature"),
        AURA.replace("Card.nonCreature", "Card.nonCreature+Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
