//! D-1174. A token's death trigger and planeswalker subtypes.
use card_model::{CounterKind as K, describe::rules_text};
use engine_core::{GameConfig, PlayerId, testing::Scenario, turn::Step, zones::Zone::*};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Dusk Fox\nManaCost:no cost\nColors:black,green\nTypes:Creature Fox\nPT:2/2\n\
 T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.Self | Execute$ Mark | TriggerDescription$ When this creature dies, put a loyalty counter on each Ajani you control.\n\
 SVar:Mark:DB$ PutCounterAll | ValidCards$ Ajani.YouCtrl | CounterType$ LOYALTY | CounterNum$ 1\nOracle:When this creature dies, put a loyalty counter on each Ajani you control.";
const WALKER: &str = "Name:Test Wild Warden\nManaCost:1\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SUMMON: &str = "Name:Test Wild Help\nManaCost:0\nTypes:Instant\nA:SP$ Token | TokenScript$ test_fox | TokenAmount$ 1 | TokenOwner$ You | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Wild End\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Test Wild Escape\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
#[test]
fn only_that_tokens_death_puts_loyalty_on_each_matching_planeswalker_you_control() {
    for dies in [true, false] {
        let second = WALKER.replace("Wild Warden", "Wild Guard");
        let other = WALKER
            .replace("Wild Warden", "Wild Mage")
            .replace("Ajani", "Jace");
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(
                &[WALKER, &second, &other, SUMMON, KILL, EXILE],
                &[("test_fox", FOX)],
            ),
            1174,
        );
        sc.turn(A, Step::PrecombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 5);
        }
        let first = sc.card(A, Battlefield, "Test Wild Warden");
        let another = sc.card(A, Battlefield, "Test Wild Guard");
        let opponent = sc.card(B, Battlefield, "Test Wild Warden");
        let mage = sc.card(A, Battlefield, "Test Wild Mage");
        for id in [first, another, opponent, mage] {
            sc.counters(id, K::LOYALTY, 4);
        }
        sc.cards(
            A,
            Hand,
            &[
                "Test Wild Help",
                "Test Wild Help",
                "Test Wild End",
                "Test Wild Escape",
            ],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Wild Help")
            .pass_all()
            .cast("Test Wild Help")
            .pass_all();
        let fox = s.find(A, Battlefield, "Test Dusk Fox").unwrap();
        let text = rules_text(s.st.card_def(fox)).join(" ");
        assert!(
            text.contains("dies") && text.contains("loyalty counter"),
            "{text}"
        );
        s.cast(if dies {
            "Test Wild End"
        } else {
            "Test Wild Escape"
        })
        .target_object(fox)
        .pass_all();
        assert!(!s.st.objects.contains_key(&fox));
        assert_eq!(s.st.stack.len(), usize::from(dies));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for t in [&mut s, &mut replay] {
            if dies {
                t.pass_all();
            }
            for id in [first, another, opponent, mage] {
                let n = if dies && [first, another].contains(&id) {
                    5
                } else {
                    4
                };
                assert_eq!(t.st.object(id).counters_of(K::LOYALTY), n);
            }
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn reject_unverified_self_filters() {
    let simple = FOX
        .replace("Ajani.YouCtrl", "Creature.YouCtrl")
        .replace("LOYALTY", "P1P1")
        .replace(
            "loyalty counter on each Ajani",
            "+1/+1 counter on each creature",
        )
        .replace("ManaCost:no cost\nColors:black,green", "ManaCost:B G");
    assert!(
        forge_test_blockers(&simple).is_empty(),
        "{:?}",
        forge_test_blockers(&simple)
    );
    for bad in [
        simple.replace("Creature.Self", "Creature.Self+attacking"),
        simple.replace("Destination$ Graveyard", "Destination$ Exile"),
        simple.replace(
            "Oracle:When this creature dies",
            "Oracle:Whenever another creature dies",
        ),
        simple.replace("Types:Creature Fox\nPT:2/2", "Types:Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
