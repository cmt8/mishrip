//! D-1846. Resolve each listed property against the current abilities.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, PlayerId, Response, layers::chars, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LEADER: &str = "Name:Test Hill Leader\nManaCost:3\nTypes:Legendary Creature Human\nPT:1/2\nK:Partner\n\
T:Mode$ Phase | Phase$ BeginCombat | TriggerZones$ Battlefield | Execute$ Ward | TriggerDescription$ Text.\n\
SVar:Ward:DB$ PumpAll | ValidCards$ Creature.Other+YouCtrl+withProtection | NumAtt$ +1 | NumDef$ +1 | SubAbility$ Pair\n\
SVar:Pair:DB$ PumpAll | ValidCards$ Creature.Other+YouCtrl+withPartner | NumAtt$ +1 | NumDef$ +1 | SubAbility$ Hide\n\
SVar:Hide:DB$ PumpAll | ValidCards$ Creature.Other+YouCtrl+withHexproof | NumAtt$ +1 | NumDef$ +1\nOracle:Text.";
const ALLY: &str = "Name:Test Copper Mouse\nManaCost:2\nTypes:Legendary Creature Mouse\nPT:2/2\nK:Partner\nOracle:Partner";
const ERASE: &str = "Name:Test Uneven Fog\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
fn scene(ally: &str) -> Scenario {
    for source in [LEADER, ally] {
        assert_eq!(
            forge_test_blockers(source),
            Vec::<String>::new(),
            "{source}"
        );
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEADER, ally, ERASE], &[]),
        1846,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Test Hill Leader");
    sc.card(A, Hand, "Test Uneven Fog");
    sc
}
#[test]
fn cr_702_124n_only_plain_grouped_and_named_partner_count() {
    for (variant, expected) in [
        ("Partner", true),
        ("Partner:Survivors", true),
        ("Partner:Character select", true),
        ("Partner:Friends forever", true),
        ("Partner:Father & Son", true),
        ("Partner with:Test Hill Leader", true),
        ("Choose a Background", false),
        ("Doctor's companion", false),
    ] {
        let mut sc = scene(&ALLY.replace("K:Partner", &format!("K:{variant}")).replace(
            "Oracle:Partner",
            &format!("Oracle:{}", variant.replace(':', " ")),
        ));
        let ally = sc.card(A, Battlefield, "Test Copper Mouse");
        let other = sc.card(B, Battlefield, "Test Copper Mouse");
        let mut s = Script::new(sc.build());
        let source = s.find(A, Battlefield, "Test Hill Leader").unwrap();
        let text = rules_text(s.st.card_def(source)).join(" ");
        assert!(
            text.contains("with protection") && text.contains("with partner"),
            "{text}"
        );
        s.pass_all().pass_all();
        assert_eq!(
            chars(&s.st, ally).power,
            Some(2 + i32::from(expected)),
            "{variant}"
        );
        assert_eq!(chars(&s.st, other).power, Some(2));
        assert_eq!(chars(&s.st, source).power, Some(1));
    }
}

#[test]
fn one_bonus_per_family_at_resolution_even_after_abilities_change() {
    let card=ALLY.replace("K:Partner","K:Partner\nK:Partner:Friends forever\nK:Hexproof:Red\nK:Hexproof:Blue\nK:Protection from green\nK:Protection from red");
    for before in [true, false] {
        let mut sc = scene(&card);
        let ally = sc.card(A, Battlefield, "Test Copper Mouse");
        let mut s = Script::new(sc.build());
        s.pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            if !before {
                g.pass_all();
            }
            g.cast("Test Uneven Fog").target_object(ally).pass_all();
            if before {
                g.pass_all();
            }
            let c = chars(&g.st, ally);
            assert!(!c.has(Keyword::Hexproof));
            assert!(c.abilities.is_empty());
            let expected = Some(if before { 2 } else { 5 });
            assert_eq!((c.power, c.toughness), (expected, expected));
            for _ in 0..20 {
                if g.st.turn.active == B {
                    break;
                }
                if g.kind() == ChoiceKind::DeclareAttackers {
                    g.respond(Response::Pick(Vec::new()));
                } else {
                    g.pass_all();
                }
            }
            assert_eq!(g.st.turn.active, B);
            assert_eq!(chars(&g.st, ally).power, Some(2));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn unsupported_keyword_names_and_duplicate_checks_stay_blocked() {
    for property in [
        "withPartnerWith",
        "withProtection+withoutProtection",
        "withProtection from test",
        "withPartner+withPartner",
    ] {
        assert!(
            !forge_test_blockers(&LEADER.replace("withPartner", property)).is_empty(),
            "{property}"
        );
    }
}
