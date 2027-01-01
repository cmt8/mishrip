//! D-1798. Reflexive payments use live counts for target legality.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, stack::Target, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Bronze Vault";
const VAULT: &str = "Name:Test Bronze Vault\nManaCost:2\nTypes:Enchantment Shrine\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Cost | TriggerDescription$ Text.\n\
SVar:Cost:AB$ ImmediateTrigger | Cost$ 1 | Execute$ Claim | SpellDescription$ Text.\n\
SVar:Claim:DB$ Destroy | ValidTgts$ Creature.toughnessLEX\n\
SVar:X:Count$Valid Shrine.YouCtrl\nOracle:At the beginning of your end step, you may pay {1}. When you do, destroy target creature with toughness no greater than the number of Shrines you control.";
const OWL: &str = "Name:Test Bronze Owl\nManaCost:1\nTypes:Creature Bird\nPT:4/2\nOracle:";
const DOG: &str = "Name:Test Bronze Dog\nManaCost:2\nTypes:Creature Dog\nPT:1/3\nOracle:";
const GROW: &str = "Name:Test Bronze Armor\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumDef$ +1 | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test Bronze Wash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const ROCK: &str = "Name:Test Bronze Cave\nManaCost:1\nTypes:Enchantment Shrine\nOracle:";
fn scene(extra: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[VAULT, ROCK, OWL, DOG, GROW, END], &[]),
        1798,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.cards(A, Battlefield, &[NAME, "Forest"]);
    sc.cards(
        B,
        Battlefield,
        &["Test Bronze Cave", "Test Bronze Owl", "Test Bronze Dog"],
    );
    sc.cards(A, Hand, &["Test Bronze Armor", "Test Bronze Wash"]);
    if extra {
        sc.card(A, Battlefield, "Test Bronze Cave");
    }
    sc.turn(A, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(text.contains("Shrines you control"), "{text}");
    s.pass_all();
    assert!(s.st.stack[0].targets.iter().flatten().next().is_none());
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s
}
#[test]
fn cr_608_2b_changing_the_limit_or_target_toughness_in_response_stops_destruction() {
    for which in ["", "Test Bronze Wash", "Test Bronze Armor"] {
        let mut s = scene(true);
        let owl = s.find(B, Battlefield, "Test Bronze Owl").unwrap();
        s.pick("pay", |_, o| *o == OptionDesc::Accept).pay();
        assert_eq!(
            s.options(),
            [OptionDesc::Target {
                target: Target::Object(owl)
            }]
        );
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.target_object(owl);
            assert_eq!(g.st.stack.len(), 1);
            if !which.is_empty() {
                g.cast(which)
                    .target(if which.ends_with("Wash") {
                        NAME
                    } else {
                        "Test Bronze Owl"
                    })
                    .pass_all();
            }
            g.pass_all();
            assert_eq!(g.st.still_there(owl), !which.is_empty());
            assert!(g.st.stack.is_empty());
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_603_3d_declining_skips_the_target_but_no_legal_target_does_not_refund_payment() {
    for pay in [false, true] {
        let mut s = scene(!pay);
        let land = s.find(A, Battlefield, "Forest").unwrap();
        s.pick("choose", |_, o| {
            *o == if pay {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            }
        })
        .pay();
        assert!(s.st.stack.is_empty());
        assert_eq!(s.st.object(land).tapped, pay);
        assert!(s.find(B, Battlefield, "Test Bronze Owl").is_some());
    }
}
#[test]
fn unsupported_amounts_do_not_default_to_a_count() {
    assert!(
        forge_test_blockers(VAULT).is_empty(),
        "{:?}",
        forge_test_blockers(VAULT)
    );
    for bad in [
        VAULT.replace("toughnessLEX", "toughnessLTX"),
        VAULT.replace("Count$Valid Shrine.YouCtrl", "Count$xPaid"),
        VAULT.replace("Count$Valid Shrine.YouCtrl", "Count$CardPower"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
