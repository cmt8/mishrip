//! D-311. See docs/rules-notes/d311-damage-recipient.md.
use card_model::CounterKind;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{ChoiceKind, GameConfig, OptionDesc, PlayerId, Response};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WALKER: &str = "Name:Test Flash Sage\nManaCost:U\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\n\
    A:AB$ Draw | Cost$ AddCounter<0/LOYALTY> | Planeswalker$ True | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const KNIGHT: &str =
    "Name:Test Flash Knight\nManaCost:0\nTypes:Creature Human\nPT:3/6\nOracle:Text.";
const BLADE: &str = "Name:Test Flash Blade\nManaCost:0\nTypes:Artifact Equipment\nK:Equip:1\n\
    S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddTrigger$ Reward | Description$ Text.\n\
    SVar:Reward:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player,Planeswalker | CombatDamage$ True | Execute$ Make | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
    SVar:Make:DB$ Token | TokenAmount$ N | TokenScript$ test_crab | TokenOwner$ You\n\
    SVar:N:TriggerCount$DamageAmount\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_crab",
    "Name:Test Flash Crab\nManaCost:no cost\nTypes:Creature Crab\nColors:blue\nPT:1/1\nOracle:",
)];

#[test]
fn one_granted_trigger_for_a_player_or_planeswalker_but_none_for_a_blocker() {
    for (walker, block, expected) in [(false, false, 3), (true, false, 3), (false, true, 0)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[WALKER, KNIGHT, BLADE], &TOKENS),
            311,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        let body = sc.card(A, Battlefield, "Test Flash Knight");
        let equipment = sc.card(A, Battlefield, "Test Flash Blade");
        sc.attach(equipment, body);
        let sage = sc.card(B, Battlefield, "Test Flash Sage");
        sc.counters(sage, CounterKind::LOYALTY, 5);
        sc.card(B, Battlefield, "Test Flash Knight");
        let mut s = Script::new(sc.build());
        for _ in 0..100 {
            if s.st.turn.step == Step::EndOfCombat {
                break;
            }
            match s.kind(){
                ChoiceKind::DeclareAttackers if walker=>s.pick("walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{attacker,planeswalker} if *attacker==body && *planeswalker==sage)),
                ChoiceKind::DeclareAttackers=>s.pick("player",|_,o|matches!(o,OptionDesc::Attack{defender:B,..})),
                ChoiceKind::DeclareBlockers if block=>s.pick("block",|_,o|matches!(o,OptionDesc::Block{attacker,..} if *attacker==body)),
                ChoiceKind::DeclareBlockers=>s.respond(Response::Pick(Vec::new())),
                ChoiceKind::Priority=>s.pass(),
                k=>panic!("{k:?}"),
            };
        }
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&o| s.st.object(o).is_token)
                .count(),
            expected
        );
        assert_eq!(
            s.st.object(sage).counters_of(CounterKind::LOYALTY),
            if walker { 2 } else { 5 }
        );
        assert_eq!(s.st.player(B).life, if walker || block { 40 } else { 37 });
    }
}

#[test]
fn a_mixed_recipient_trigger_cannot_treat_every_recipient_as_a_player() {
    let effect = "Name:Test Flash Herald\nManaCost:0\nTypes:Creature Knight\nPT:2/4\n\
        T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player,Planeswalker | CombatDamage$ True | Execute$ Heal | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Heal:DB$ GainLife | Defined$ TriggeredTarget | LifeAmount$ 1\nOracle:Text.";
    assert!(!forge_test_blockers(effect).is_empty());
    assert!(
        !forge_test_blockers(
            &effect
                .replace("Player,Planeswalker", "Player,Future")
                .replace("TriggeredTarget", "You")
        )
        .is_empty()
    );
    assert!(forge_test_blockers(&effect.replace("TriggeredTarget", "You")).is_empty());
}
