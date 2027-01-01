//! D-1554. CR 119.7, 120.8 and 611.2a.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId,
    players::{can_gain_life, can_lose_life},
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ash Fox";
const FOX:&str="Name:Test Ash Fox
ManaCost:2 R
Types:Creature Fox
PT:1/4
T:Mode$ DamageDoneOnce | ValidTarget$ Card.Self | TriggerZones$ Battlefield | Execute$ Sting
SVar:Sting:DB$ DealDamage | ValidTgts$ Creature.Other,Player,Planeswalker.Other,Battle.Other | NumDmg$ N | RememberDamaged$ True | SubAbility$ Seal
SVar:N:TriggerCount$DamageAmount
SVar:Seal:DB$ Effect | StaticAbilities$ Lock | Duration$ Permanent | RememberObjects$ Player.IsRemembered | SubAbility$ Clear
SVar:Lock:Mode$ CantGainLife | ValidPlayer$ Player.IsRemembered
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const WISP: &str = "Name:Test Ash Wisp\nManaCost:0\nTypes:Creature Spirit\nPT:1/5\nOracle:";
const HIT: &str = "Name:Test Ash Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2\nOracle:Text.";
const RISE: &str = "Name:Test Ash Blossom\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 3\nOracle:Text.";
const KILL: &str = "Name:Test Ash Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature\nOracle:Text.";
const SHIELD: &str = "Name:Test Ash Ward\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 2\nOracle:Text.";
const LINK: &str = "Name:Test Ash Thread\nManaCost:0\nTypes:Enchantment Aura\nK:Flash\nK:Enchant:Creature\n\
 R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ Card.EnchantedBy | DamageTarget$ ReplacedTargetController | ReplaceWith$ Move\n\
 SVar:Move:DB$ ReplaceEffect | VarName$ Affected | VarType$ Player | VarValue$ ReplacedTargetController\nOracle:Text.";
const LOCK: &str = "Name:Test Ash Urn\nManaCost:0\nTypes:Artifact\nS:Mode$ CantLoseLife | ValidPlayer$ You | Description$ Text.\nOracle:You can't lose life.";

fn scene(shield: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[
                FOX,
                WISP,
                HIT,
                RISE,
                KILL,
                &SHIELD.replace("Amount$ 2", &format!("Amount$ {shield}")),
                LINK,
                LOCK,
            ],
            &[],
        ),
        1554,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Battlefield, NAME);
    sc.card(B, Battlefield, "Test Ash Wisp");
    sc.cards(
        A,
        Hand,
        &[
            "Test Ash Bolt",
            "Test Ash Cut",
            "Test Ash Ward",
            "Test Ash Thread",
            "Test Ash Blossom",
            "Test Ash Blossom",
        ],
    );
    sc
}
fn trigger(sc: Scenario) -> Script {
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        text.contains("any other target")
            && text.contains("can't gain life for the rest of the game"),
        "{text}"
    );
    s.cast("Test Ash Bolt").target_object(id).pass_all();
    assert!(!s.options().contains(&OptionDesc::Target {
        target: Target::Object(id)
    }));
    s
}
#[test]
fn life_gain_stays_prohibited_after_source_death_and_cleanup_for_only_the_damaged_player() {
    let mut s = trigger(scene(2));
    s.target_player(B);
    s.cast("Test Ash Cut").target(NAME).pass_all();
    assert!(s.find(A, Graveyard, NAME).is_some());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 38);
    assert!(can_lose_life(&s.st, B) && !can_gain_life(&s.st, B));
    assert!(can_gain_life(&s.st, A) && can_gain_life(&s.st, C));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut replay] {
        g.cast("Test Ash Blossom").target_player(B).pass_all();
        g.cast("Test Ash Blossom").target_player(C).pass_all();
        assert_eq!((g.st.player(B).life, g.st.player(C).life), (38, 43));
        for _ in 0..6 {
            if g.st.turn.active == B {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.active, B);
        assert!(!can_gain_life(&g.st, B));
    }
    assert_eq!(s.st.state_hash(), replay.st.state_hash());
}
#[test]
fn full_prevention_creates_no_ban_but_partial_prevention_does() {
    for shield in [1, 2] {
        let mut s = trigger(scene(shield));
        s.target_player(B);
        s.cast("Test Ash Ward")
            .target_player(B)
            .pass_all()
            .pass_all();
        assert_eq!(can_gain_life(&s.st, B), shield == 2);
        assert_eq!(s.st.player(B).life, 38 + shield as i32);
    }
}
#[test]
fn use_the_actual_damaged_recipient_even_after_redirection() {
    for redirect in [false, true] {
        let mut s = trigger(scene(2));
        s.target("Test Ash Wisp");
        if redirect {
            s.cast("Test Ash Thread").target("Test Ash Wisp").pass_all();
        }
        s.pass_all();
        assert_eq!(can_gain_life(&s.st, B), !redirect);
        assert_eq!(s.st.player(B).life, if redirect { 38 } else { 40 });
    }
}
#[test]
fn preventing_life_loss_is_not_preventing_damage() {
    let mut sc = scene(2);
    sc.card(B, Battlefield, "Test Ash Urn");
    let mut s = trigger(sc);
    assert!(can_gain_life(&s.st, B));
    s.target_player(B).pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert!(!can_gain_life(&s.st, B));
}
#[test]
fn refuse_other_abilities_targets_durations_and_memory_bindings() {
    for bad in [
        FOX.replace("DamageDoneOnce", "DamageDone"),
        FOX.replace("Duration$ Permanent", "Duration$ UntilYourNextTurn"),
        FOX.replace("ValidPlayer$ Player.IsRemembered", "ValidPlayer$ Opponent"),
        FOX.replace("Creature.Other,Player", "Creature,Player"),
        FOX.replace("N:TriggerCount$DamageAmount", "N:Number$3"),
        FOX.replace("CantGainLife", "CantLoseLife"),
        FOX.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
