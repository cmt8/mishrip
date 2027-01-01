//! D-1105. CR 509.1b, 611.3 and 613.1e.
use card_model::Keyword;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::Battlefield,
};
use harness::{forge_test_blockers, forge_test_catalog, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const AURA: &str = "Name:Test Two Paths\nManaCost:1 R\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature.Green | AddPower$ 2 | AddKeyword$ Vigilance | Description$ Text.\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature.Red | AddToughness$ 2 | Description$ Text.\n\
S:Mode$ CantBlockBy | ValidAttacker$ Creature.EnchantedBy+Red\nOracle:Text.";
const WOLF: &str = "Name:Test Border Wolf\nManaCost:R G\nTypes:Creature Wolf\nPT:2/2\nOracle:";
const DYE: &str = "Name:Test Green Ink\nManaCost:G\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | SetColor$ Green | Description$ Text.\nOracle:Text.";

#[test]
fn only_the_matching_host_evades_and_both_bonuses_can_apply() {
    for (ink, attack_with_host) in [(false, true), (false, false), (true, true)] {
        let mut sc = Scenario::new(
            GameConfig::constructed_1v1(),
            forge_test_catalog(&[AURA, WOLF, DYE], &[]),
            1105,
        );
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.turn(A, Step::BeginningOfCombat);
        let host = sc.card(A, Battlefield, "Test Border Wolf");
        let other = sc.card(A, Battlefield, "Test Border Wolf");
        let blocker = sc.card(B, Battlefield, "Test Border Wolf");
        let aura = sc.card(B, Battlefield, "Test Two Paths");
        sc.attach(aura, host);
        if ink {
            let dye = sc.card(A, Battlefield, "Test Green Ink");
            sc.attach(dye, host);
        }
        let mut s = Script::new(sc.build());
        let c = chars(&s.st, host);
        assert_eq!(c.power, Some(4));
        assert_eq!(c.toughness, Some(if ink { 2 } else { 4 }));
        assert!(c.has(Keyword::Vigilance));
        assert_eq!(chars(&s.st, other).power, Some(2));
        let attacker = if attack_with_host { host } else { other };
        s.pass_all();
        if !attack_with_host {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        s.pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        });
        if attack_with_host {
            s.respond(engine_core::Response::Pick(vec![]));
        }
        s.pass_all();
        assert_eq!(s.has(|_,o|matches!(o, OptionDesc::Block{blocker:b,attacker:a,..} if *b==blocker && *a==attacker)),ink||!attack_with_host);
    }
}

#[test]
fn missing_source_or_unknown_qualifier_does_not_give_evasion() {
    for bad in [
        AURA.replace("EnchantedBy+Red","EnchantedBy+Orange"),
        AURA.replace("EnchantedBy+Red","EnchantedBy+Red+Unparsed"),
        "Name:Test Other Paths\nManaCost:1 R\nTypes:Enchantment\nS:Mode$ CantBlockBy | ValidAttacker$ Creature.EnchantedBy+Red\nOracle:Text.".to_string()
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(),"{bad}");
    }
}
