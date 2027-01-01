//! D-2006. A single mixed target limits a free cast on resolution.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, player_view, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Quiet Quay";
const BACK: &str = "Name:Test Quiet Quay\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Card.inZoneStack+OppCtrl,Permanent.nonLand+OppCtrl | TgtZone$ Battlefield,Stack | Origin$ Stack,Battlefield | Destination$ Hand | SubAbility$ Pick | SpellDescription$ Text.\n\
 SVar:Pick:DB$ Play | Valid$ Card.YouOwn | ValidZone$ Hand | ValidSA$ Sorcery.cmcLELimit,Instant.cmcLELimit | WithoutManaCost$ True | Optional$ True\n\
 SVar:Limit:SVar$Permanent/Plus.Spell\nSVar:Spell:SpellTargeted$CardManaCostLKI\nSVar:Permanent:Targeted$CardManaCostLKI\nOracle:Text.";
const FOX: &str = "Name:Test Grey Fox\nManaCost:2\nTypes:Creature Fox\nPT:2/1\nOracle:";
const LIGHT: &str =
    "Name:Test Low Sun\nManaCost:2\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const SKY: &str =
    "Name:Test High Sun\nManaCost:3\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const SMALL: &str =
    "Name:Test Small Sun\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 1\nOracle:Text.";
const X: &str = "Name:Test Sized Sun\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const KILL: &str = "Name:Test Gone\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn scene(back: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[back, FOX, LIGHT, SKY, SMALL, X, KILL], &[]),
        2006,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Hand, &["Test Sized Sun", "Test Gone"]);
    sc.cards(
        A,
        Battlefield,
        &["Forest", "Forest", "Forest", "Test Grey Fox"],
    );
    sc.cards(
        B,
        Hand,
        &[
            NAME,
            "Test Low Sun",
            "Test High Sun",
            "Test Grey Fox",
            "Test Small Sun",
        ],
    );
    sc
}
#[test]
fn cr_608_2g_offer_a_sorcery_in_response_time_only_after_returning_a_permanent() {
    for pay in [false, true] {
        let mut s = Script::new(scene(BACK).build());
        let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
        assert!(
            text.contains("equal or lesser mana value")
                && text.contains("instant or sorcery spell"),
            "{text}"
        );
        let fox = s.find(A, Battlefield, "Test Grey Fox").unwrap();
        s.pass().cast(NAME).target_object(fox).pass_all();
        assert!(s.find(A, Hand, "Test Grey Fox").is_some());
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert!(player_view(&s.st, A).decision.is_none());
        assert_eq!(s.options().len(), 2);
        assert!(
            s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Small Sun"))
        );
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            if pay {
                g.pick(
                    "cast",
                    |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Low Sun"),
                )
                .pay();
                assert_eq!(g.st.stack.len(), 1);
                g.pass_all();
            } else {
                g.respond(Response::Pick(vec![]));
            }
            assert_eq!(g.st.player(B).life, if pay { 43 } else { 40 });
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn cr_202_3e_x_on_the_stack_counts_even_though_the_returned_card_now_has_zero_value() {
    for n in 1..=3 {
        let mut s = Script::new(
            scene(&BACK.replace("Permanent/Plus.Spell", "Spell/Plus.Permanent")).build(),
        );
        s.cast("Test Sized Sun").respond(Response::Number(n)).pay();
        let spell = s.st.stack[0].id;
        s.pass().cast(NAME).target_object(spell).pass_all();
        assert!(s.find(A, Hand, "Test Sized Sun").is_some());
        assert_eq!(s.options().len(), n as usize);
        assert!(
            s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test Small Sun"))
        );
        assert_eq!(
            s.has(|g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)=="Test High Sun")),
            n == 3
        );
    }
}
#[test]
fn cr_608_2b_an_illegal_sole_target_cancels_the_free_offer() {
    let mut s = Script::new(scene(BACK).build());
    let fox = s.find(A, Battlefield, "Test Grey Fox").unwrap();
    s.pass()
        .cast(NAME)
        .target_object(fox)
        .pass()
        .cast("Test Gone")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.find(A, Graveyard, "Test Grey Fox").is_some());
    assert!(s.find(B, Graveyard, NAME).is_some());
}
#[test]
fn reject_unrelated_reads_mixed_bounds_and_unavailable_targets() {
    for bad in [
        BACK.replace("SVar$Permanent/Plus.Spell", "SVar$Permanent/Plus.Permanent"),
        BACK.replace("Targeted$CardManaCostLKI", "Targeted$CardPower"),
        BACK.replace("Instant.cmcLELimit", "Instant.cmcLE2"),
        BACK.replace("Sorcery.cmcLELimit", "Sorcery.cmcEQLimit"),
        BACK.replace("ValidZone$ Hand", "ValidZone$ Graveyard"),
        BACK.replace("Destination$ Hand", "Destination$ Exile"),
        BACK.replace("Optional$ True", "Optional$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
