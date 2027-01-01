//! D-823. CR 119.10, 120.4. Actual damage before the next instruction.
use engine_core::{Event, GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FEAST: &str = "Name:Test Draining Idol\nManaCost:2\nTypes:Artifact\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | Execute$ Hit | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | Defined$ Opponent | NumDmg$ 2 | RememberAmount$ True | SubAbility$ Heal\n\
SVar:Heal:DB$ GainLife | LifeAmount$ X | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:X:Count$RememberedNumber\nOracle:At the beginning of your upkeep, this artifact deals 2 damage to each opponent. You gain life equal to the damage dealt this way.";
const TWICE: &str = "Name:Test Long Night\nManaCost:1\nTypes:Enchantment\n\
R:Event$ LifeReduced | ValidPlayer$ Opponent | PlayerTurn$ True | ReplaceWith$ Double | ActiveZones$ Battlefield | Description$ Text.\n\
SVar:Double:DB$ ReplaceEffect | VarName$ Amount | VarValue$ ReplaceCount$Amount/Twice\nOracle:If an opponent would lose life during your turn, they lose twice that much life instead.";
const PREVENT: &str = "Name:Test Small Screen\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const FIXED: &str = "Name:Test Held Breath\nManaCost:1\nTypes:Artifact\nS:Mode$ CantChangeLife | ValidPlayer$ You | Description$ Text.\nOracle:Text.";
fn scene(idol: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[idol, TWICE, PREVENT, FIXED], &[]),
        823,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test Draining Idol");
    sc.turn(C, Step::End);
    sc
}
#[test]
fn prevention_changes_the_gain_but_doubling_life_loss_does_not() {
    let mut sc = scene(FEAST);
    sc.card(A, Battlefield, "Test Long Night");
    sc.card(A, Hand, "Test Small Screen");
    let mut s = Script::new(sc.build());
    s.pass_all()
        .cast("Test Small Screen")
        .target_player(B)
        .pay()
        .pass_all();
    let mut replay = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    let idx = s.events.len();
    for g in [&mut s, &mut replay] {
        g.pass_all();
        assert_eq!(g.st.player(B).life, 38);
        assert_eq!(g.st.player(C).life, 36);
        assert_eq!(g.st.player(A).life, 43);
    }
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::LifeChanged {
                player: A,
                delta: 3,
                ..
            }
        )),
        1
    );
    assert_eq!(&s.events[idx..], &replay.events);
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn lifelink_and_a_separate_life_gain_even_if_life_cannot_change() {
    let linked = FEAST.replace(
        "Types:Artifact",
        "Types:Artifact Creature Construct\nPT:2/2\nK:Lifelink",
    );
    let mut sc = scene(&linked);
    sc.card(B, Battlefield, "Test Held Breath");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).life, 48);
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 38);
    assert!(matches!(
        s.events
            .iter()
            .rev()
            .find(|e| matches!(e, Event::LifeChanged { player: A, .. })),
        Some(Event::LifeChanged {
            delta: 4,
            life: 48,
            ..
        })
    ));
}
#[test]
fn all_prevented_means_no_gain() {
    let mut sc = scene(&FEAST.replace("NumDmg$ 2", "NumDmg$ 1"));
    sc.cards(A, Hand, &["Test Small Screen"; 2]);
    let mut s = Script::new(sc.build());
    s.pass_all();
    for p in [B, C] {
        s.cast("Test Small Screen")
            .target_player(p)
            .pay()
            .pass_all();
    }
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::LifeChanged { .. })), 0);
}
#[test]
fn reject_other_uses_of_the_stored_amount() {
    for bad in [
        FEAST.replace("RememberAmount$ True", "RememberAmount$ False"),
        FEAST.replace("Count$RememberedNumber", "Count$RememberedNumber/Twice"),
        FEAST.replace("Defined$ Opponent", "Defined$ Player"),
        FEAST.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
