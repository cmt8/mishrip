//! D-1886. CR 601.2b,c,h, 608.2b,h, 702.33.
use card_model::{OptionalCostKind::Kicker, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Shell Slam";
const STRIKE: &str = "Name:Test Shell Slam\nManaCost:G\nTypes:Sorcery\nK:Kicker:Return<1/Land>\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Hit | StackDescription$ None | SpellDescription$ Text.\n\
SVar:Hit:DB$ DealDamage | ValidTgts$ Creature.OppCtrl | NumDmg$ Force | DamageSource$ ParentTarget\n\
SVar:Force:Count$Kicked.Hard.Soft\n\
SVar:Hard:ParentTargeted$CardPower/Times.2\n\
SVar:Soft:ParentTargeted$CardPower\nOracle:Target creature you control deals damage to target creature an opponent controls.";
const FOX: &str =
    "Name:Test Shell Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nK:Lifelink\nOracle:Lifelink";
const WALL: &str = "Name:Test Shell Guard\nManaCost:1\nTypes:Creature Crab\nPT:3/9\nOracle:";
const GROW: &str = "Name:Test Shell Gift\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ +1 | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Shell Cut\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn cast(kick: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[STRIKE, FOX, WALL, GROW, KILL], &[]),
        1886,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    let land = sc.card(A, Battlefield, "Forest");
    sc.card(A, Battlefield, "Test Shell Fox");
    sc.card(B, Battlefield, "Test Shell Guard");
    let id = sc.card(A, Hand, NAME);
    sc.cards(A, Hand, &["Test Shell Gift", "Test Shell Cut"]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(id)).join(" ");
    assert!(text.contains("kicked"), "{text}");
    s.cast(NAME);
    assert_eq!(s.kind(), ChoiceKind::PayOptionalCost(Kicker));
    s.pick("pay or decline", |_, o| {
        if kick {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    })
    .target("Test Shell Fox")
    .target("Test Shell Guard")
    .pay();
    if kick {
        assert_eq!(s.kind(), ChoiceKind::ReturnToHand);
        assert_eq!(s.options(), &[OptionDesc::Card { card: land }]);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(s.find(A, Hand, "Forest").is_some(), kick);
    s
}
#[test]
fn the_same_land_can_produce_mana_then_pay_kicker_and_the_source_uses_its_live_power() {
    for kick in [false, true] {
        let mut s = cast(kick);
        s.cast("Test Shell Gift")
            .target("Test Shell Fox")
            .pass_all();
        let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
        g.pass_all();
        let damage = if kick { 6 } else { 3 };
        let wall = g.find(B, Battlefield, "Test Shell Guard").unwrap();
        assert_eq!(g.st.object(wall).damage_marked, damage);
        assert_eq!(g.st.player(A).life, 40 + damage as i32);
    }
}
#[test]
fn if_either_target_is_illegal_neither_branch_deals_damage() {
    for target in ["Test Shell Fox", "Test Shell Guard"] {
        let mut s = cast(true);
        s.cast("Test Shell Cut")
            .target(target)
            .pass_all()
            .pass_all();
        assert_eq!(s.st.player(A).life, 40);
        if let Some(id) = s.find(B, Battlefield, "Test Shell Guard") {
            assert_eq!(s.st.object(id).damage_marked, 0);
        }
    }
    for bad in [
        STRIKE.replace(
            "ParentTargeted$CardPower/Times.2",
            "Targeted$CardPower/Times.2",
        ),
        STRIKE.replace(
            "ParentTargeted$CardPower/Times.2",
            "ParentTargeted$CardToughness/Times.2",
        ),
        STRIKE.replace("K:Kicker:Return<1/Land>\n", ""),
        STRIKE.replace(
            "ParentTargeted$CardPower\n",
            "ParentTargeted$CardPower/Times.X\n",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
