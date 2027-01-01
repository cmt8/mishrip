//! D-792. One targeted player, any number of untargeted copy models.
use card_model::{CounterKind, Keyword, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId, layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Parade";
const SPELL: &str = "Name:Test Parade\nManaCost:0\nTypes:Sorcery\nA:SP$ CopyPermanent | ValidTgts$ Player | Defined$ Valid Creature.TargetedPlayerCtrl | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str =
    "Name:Test Veiled Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nK:Shroud\nOracle:Shroud";
const CAT: &str = "Name:Test Clear Cat\nManaCost:3\nTypes:Creature Cat\nPT:3/2\nOracle:";
const TAKE: &str = "Name:Test Parade Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
fn setup(target: PlayerId) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, FOX, CAT, TAKE], &[]),
        792,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 5);
        sc.card(p, Battlefield, "Forest");
    }
    let spell = sc.card(A, Hand, NAME);
    sc.card(A, Hand, "Test Parade Theft");
    sc.card(A, Battlefield, "Test Clear Cat");
    let fox = sc.card(B, Battlefield, "Test Veiled Fox");
    sc.counters(fox, CounterKind::PlusOne, 4);
    let cat = sc.card(B, Battlefield, "Test Clear Cat");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("each creature target player controls"),
        "{text}"
    );
    s.cast(NAME).target_player(target);
    (s, cat)
}
fn tokens(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}
#[test]
fn use_current_control_and_copiable_values_even_for_untargetable_creatures() {
    for stole in [false, true] {
        let (mut s, cat) = setup(B);
        if stole {
            s.cast("Test Parade Theft").target_object(cat).pass_all();
        }
        let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut loaded] {
            g.pass_all();
            let copies = tokens(g);
            assert_eq!(copies.len(), if stole { 1 } else { 2 });
            assert!(
                copies
                    .iter()
                    .all(|&id| chars(&g.st, id).controller == A && g.st.object(id).owner == A)
            );
            let fox = copies
                .iter()
                .map(|&id| chars(&g.st, id))
                .find(|c| c.has_subtype("Fox"))
                .unwrap();
            assert!(fox.has(Keyword::Shroud));
            assert_eq!(fox.power, Some(1));
        }
        assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    }
}
#[test]
fn targeting_yourself_or_someone_with_no_creatures_is_legal() {
    for player in [A, C] {
        let (mut s, _) = setup(player);
        s.pass_all();
        assert_eq!(tokens(&s).len(), usize::from(player == A));
    }
}
#[test]
fn reject_unrelated_target_and_selection_pairs() {
    assert!(forge_test_blockers(SPELL).is_empty());
    for bad in [
        SPELL.replace("ValidTgts$ Player", "ValidTgts$ Creature"),
        SPELL.replace("TargetedPlayerCtrl", "YouCtrl"),
        SPELL.replace("ValidTgts$ Player", "ValidTgts$ Player | TargetMax$ 2"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn multiple_copies_each_get_the_exception() {
    let many = SPELL.replace(
        "ValidTgts$ Player | Defined$ Valid Creature.TargetedPlayerCtrl",
        "ValidTgts$ Creature | NumCopies$ 2 | AddKeywords$ Flying",
    );
    let catalog = forge_test_catalog(&[&many], &[]);
    let text = rules_text(catalog.get(catalog.find(NAME).unwrap())).join(" ");
    assert!(text.contains("each token has flying"), "{text}");
}
