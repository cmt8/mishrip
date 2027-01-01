//! D-1189. See docs/rules-notes/d1189-permission-recipient.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const BOSS: &str = "Name:Test Border Captain
ManaCost:0
Types:Creature Human Pirate
PT:2/2
S:Mode$ Continuous | Affected$ Creature.YouCtrl+YouDontOwn | AddType$ Mercenary | Description$ Text.
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Raid | TriggerDescription$ Text.
SVar:Raid:DB$ Dig | ValidTgts$ Opponent | DigNum$ X | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit
SVar:X:Count$Valid Permanent.Outlaw+YouCtrl
SVar:Permit:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Rule | EffectOwner$ You | ForgetOnMoved$ Exile | SubAbility$ Clear
SVar:Rule:Mode$ Continuous | Affected$ Card.IsRemembered+nonLand | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreType$ True | Description$ Text.
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const CLAIM: &str = "Name:Test Claim\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BODY: &str = "Name:Test Cub\nManaCost:1\nTypes:Creature Cat\nPT:1/1\nOracle:";
const PRIZE: &str = "Name:Test Scroll\nManaCost:U C\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn trigger_controller_gets_only_the_exiled_spells_counted_when_resolving() {
    for steal in [false, true] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[BOSS, CLAIM, BODY, PRIZE], &[]),
            1189,
        );
        sc.turn(B, Step::End);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.cards(B, Library, &["Mountain", "Test Scroll"]);
        let boss = sc.card(B, Battlefield, "Test Border Captain");
        let cat = sc.card(B, Battlefield, "Test Cub");
        let own = sc.card(A, Battlefield, "Test Cub");
        sc.cards(A, Hand, &["Test Claim", "Test Claim"]);
        let extra = sc.card(A, Hand, "Test Scroll");
        sc.cards(A, Battlefield, &["Forest", "Forest"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(boss)).join(" ");
        assert!(
            words.contains("outlaws you control")
                && words.contains("target opponent")
                && words.contains("Mercenaries"),
            "{words}"
        );
        s.pass()
            .cast("Test Claim")
            .target_object(boss)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.turn.step, Step::Upkeep);
        assert_eq!(s.who(), A);
        s.target_player(B);
        if steal {
            s.cast("Test Claim").target_object(cat).pass_all();
        }
        for (id, granted) in [(cat, steal), (boss, true), (own, false)] {
            let c = chars(&s.st, id);
            assert_eq!(c.subtypes.iter().any(|ty| ty == "Mercenary"), granted);
        }
        s.pass_all();
        let prize = s.find(B, Exile, "Test Scroll").unwrap();
        let land = s.find(B, Exile, "Mountain");
        assert_eq!(land.is_some(), steal);
        let cast = OptionDesc::CastSpell { card: prize };
        assert!(!s.options().contains(&cast));
        s.pass_all().pass_all();
        assert_eq!(s.st.turn.step, Step::PrecombatMain);
        assert!(s.options().contains(&cast));
        if let Some(card) = land {
            assert!(!s.options().contains(&OptionDesc::PlayLand { card }));
        }
        assert!(!s.options().contains(&OptionDesc::CastSpell { card: extra }));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pick("exiled spell", |_, o| o == &cast).pay().pass_all();
            assert_eq!(g.st.player(A).life, 22);
            assert!(g.find(B, Graveyard, "Test Scroll").is_some());
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn another_recipient_or_a_different_zone_requires_separate_support() {
    assert!(forge_test_blockers(BOSS).is_empty());
    for bad in [
        BOSS.replace("EffectOwner$ You", "EffectOwner$ Targeted"),
        BOSS.replace("EffectOwner$ You", "EffectOwner$ Opponent"),
        BOSS.replace("ForgetOnMoved$ Exile", "ForgetOnMoved$ Graveyard"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
