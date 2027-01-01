//! D-574. See docs/rules-notes/d574-bestow.md.
use card_model::{AbilityDef, CardType, CounterKind, TargetFilter, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, PlayerId,
    actions::{GameAction, execute},
    layers::chars,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Leaf Spirit";
const LEAF: &str = "Name:Test Leaf Spirit\nManaCost:0\nTypes:Enchantment Creature Spirit\nPT:2/2\n\
K:Bestow:1\nK:etbCounter:P1P1:1\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | AddToughness$ 2 | Description$ Text.\n\
Oracle:Bestow {1}\\nTest Leaf Spirit enters with a +1/+1 counter on it.\\nEnchanted creature gets +2/+2.";
const HOST: &str = "Test Leaf Rider";
const RIDER: &str = "Name:Test Leaf Rider\nManaCost:0\nTypes:Creature Elf\nPT:3/3\nOracle:";
const TOWER: &str = "Name:Test Cedar Tower\nManaCost:0\nTypes:Artifact\n\
S:Mode$ Continuous | Affected$ Card.TopLibrary+YouCtrl | AffectedZone$ Library | MayLookAt$ You | Description$ Text.\n\
S:Mode$ Continuous | Affected$ Creature.TopLibrary+YouCtrl+nonLand | AffectedZone$ Library | MayPlay$ True | Description$ Text.\nOracle:Text.";
const DROP: &str = "Name:Test Felling\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
const MUTE: &str = "Name:Test Calm Woods\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Enchantment | RemoveAllAbilities$ True | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Second Leaf\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Permanent.YouCtrl | TargetType$ Spell | SpellDescription$ Text.\nOracle:Copy target permanent spell you control.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEAF, RIDER, TOWER, DROP, MUTE, ECHO], &[]),
        574,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.cards(
        A,
        Hand,
        &["Test Felling", "Test Calm Woods", "Test Second Leaf"],
    );
    sc
}
fn check(s: &Script, id: ObjectId, bestowed: bool) {
    let c = chars(&s.st, id);
    assert!(c.is(CardType::Enchantment));
    assert_eq!(c.is(CardType::Creature), !bestowed);
    assert_eq!(c.has_subtype("Spirit"), !bestowed);
    assert_eq!(c.has_subtype("Aura"), bestowed);
    assert_eq!(
        c.abilities.iter().any(|a| matches!(
            s.st.catalog.ability(*a),
            AbilityDef::Enchant(TargetFilter::Creature)
        )),
        bestowed
    );
    if bestowed {
        assert_eq!(c.power, None);
    }
}
#[test]
fn cr_702_103a_b_normal_cast_does_not_require_a_host() {
    let mut sc = scene();
    let leaf = sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(leaf)).join(" ");
    assert!(
        words.contains("Bestow {1}") && words.contains("Enchanted creature gets +2/+2"),
        "{words}"
    );
    assert!(!s.can_cast_with(NAME));
    s.cast(NAME).pay().pass_all();
    let permanent = s.find(A, Battlefield, NAME).unwrap();
    check(&s, permanent, false);
    assert_eq!(chars(&s.st, permanent).power, Some(3));
}
#[test]
fn cr_702_103d_creature_permission_does_not_allow_an_aura() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Cedar Tower");
    sc.card(B, Battlefield, HOST);
    sc.card(A, Library, NAME);
    let s = Script::new(sc.build());
    assert!(s.can_cast(NAME));
    assert!(!s.can_cast_with(NAME));
}
#[test]
fn cr_702_103e_legal_or_departed_host_including_reload() {
    for kill in [false, true] {
        let mut sc = scene();
        let host = sc.card(B, Battlefield, HOST);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).target_object(host).pay();
        let spell = s.st.stack[0].id;
        check(&s, spell, true);
        assert_eq!(chars(&s.st, spell).mana_value(), 0);
        if kill {
            s.cast("Test Felling").target_object(host).pay().pass_all();
        }
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pass_all();
            let leaf = g.find(A, Battlefield, NAME).unwrap();
            check(g, leaf, !kill);
            assert_eq!(g.st.object(leaf).attached_to, (!kill).then_some(host));
            assert_eq!(g.st.object(leaf).counters_of(CounterKind::PlusOne), 1);
            if !kill {
                assert_eq!(chars(&g.st, host).power, Some(5));
            }
            let v = player_view(&g.st, B);
            assert_eq!(
                v.battlefield
                    .iter()
                    .find(|o| o.id == leaf)
                    .unwrap()
                    .card_types
                    .contains(&CardType::Creature),
                kill
            );
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn cr_702_103f_g_same_object_and_counters_on_illegality_or_phase_in() {
    for route in 0..3 {
        let mut sc = scene();
        let host = sc.card(A, Battlefield, HOST);
        sc.card(A, Hand, NAME);
        let mut s = Script::new(sc.build());
        s.cast_with(NAME).target_object(host).pay().pass_all();
        let leaf = s.find(A, Battlefield, NAME).unwrap();
        if route == 2 {
            execute(
                &mut s.st,
                GameAction::PhaseOut {
                    objects: vec![leaf],
                },
            );
        }
        if route == 1 {
            s.cast("Test Calm Woods")
                .target_object(leaf)
                .pay()
                .pass_all();
        } else {
            s.cast("Test Felling").target_object(host).pay().pass_all();
        }
        if route == 2 {
            execute(
                &mut s.st,
                GameAction::PhaseIn {
                    objects: vec![leaf],
                },
            );
        }
        check(&s, leaf, false);
        assert_eq!(s.st.object(leaf).attached_to, None);
        assert_eq!(chars(&s.st, leaf).power, Some(3));
    }
}
#[test]
fn cr_702_103c_copy_spell_inherits_bestow() {
    let mut sc = scene();
    let host = sc.card(A, Battlefield, HOST);
    sc.card(A, Hand, NAME);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(host).pay();
    let spell = s.st.stack[0].id;
    s.cast("Test Second Leaf")
        .target_object(spell)
        .pay()
        .pass_all();
    assert_eq!(s.st.stack.len(), 2);
    check(&s, s.st.stack[1].id, true);
    s.pass_all().pass_all();
    assert_eq!(chars(&s.st, host).power, Some(7));
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.st.object(id).attached_to == Some(host))
            .count(),
        2
    );
}
#[test]
fn reject_bestow_on_an_ordinary_creature_or_with_unmodeled_costs() {
    for bad in [
        LEAF.replace("Enchantment Creature", "Creature"),
        LEAF.replace("Bestow:1", "Bestow:1:Extra"),
        LEAF.replace("Bestow:1", "Bestow:1 Sac<1/Creature>"),
        LEAF.replace("Bestow:1", "Bestow:X"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_107_3_and_702_103_x_is_retained_for_entry_counters() {
    let vine = "Name:Test Vine Spider\nManaCost:X G\nTypes:Enchantment Creature Spider\nPT:0/0\n\
K:Bestow:X G G\nK:etbCounter:P1P1:X\n\
S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ Y | AddToughness$ Y | Description$ Text.\n\
SVar:X:Count$xPaid\nSVar:Y:Count$CardCounters.P1P1\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[vine, RIDER, DROP], &[]),
        574,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.cards(A, Battlefield, &["Forest"; 4]);
    let host = sc.card(B, Battlefield, HOST);
    sc.cards(A, Hand, &["Test Vine Spider", "Test Felling"]);
    let mut s = Script::new(sc.build());
    s.cast_with("Test Vine Spider")
        .x(2)
        .target_object(host)
        .pay();
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 3);
    s.pass_all();
    let spider = s.find(A, Battlefield, "Test Vine Spider").unwrap();
    let text = rules_text(s.st.card_def(spider)).join(" ");
    assert!(
        text.contains("This permanent enters") && text.contains("counters on this permanent"),
        "{text}"
    );
    assert_eq!(s.st.object(spider).counters_of(CounterKind::PlusOne), 2);
    assert_eq!(chars(&s.st, host).power, Some(5));
    s.cast("Test Felling").target_object(host).pay().pass_all();
    assert_eq!(chars(&s.st, spider).power, Some(2));
}

#[test]
fn cr_707_2_copy_of_the_permanent_uses_its_creature_values() {
    let copy = "Name:Test Leaf Print\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LEAF, RIDER, copy], &[]),
        574,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    let host = sc.card(B, Battlefield, HOST);
    sc.cards(A, Hand, &[NAME, "Test Leaf Print"]);
    let mut s = Script::new(sc.build());
    s.cast_with(NAME).target_object(host).pay().pass_all();
    let leaf = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Leaf Print")
        .target_object(leaf)
        .pay()
        .pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    check(&s, leaf, true);
    check(&s, token, false);
    assert_eq!(s.st.object(token).attached_to, None);
    assert_eq!(chars(&s.st, token).power, Some(3));
}
