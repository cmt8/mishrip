//! D-1410. Whose opponents cannot target is independent of who controls the permanent.
use card_model::{Keyword, OptionalCostKind, TargetFilter, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, layers::chars, stack::Target,
    targeting::is_legal, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BARRIER: &str = "Name:Test Distant Screen\nManaCost:0\nTypes:Instant\nK:Kicker:1\n\
A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +X | NumDef$ +X | SubAbility$ Protect | SpellDescription$ Text.\n\
SVar:Protect:DB$ Effect | Defined$ Targeted | RememberObjects$ Targeted | StaticAbilities$ Block | ExileOnMoved$ Battlefield\n\
SVar:Block:Mode$ CantTarget | ValidTarget$ Card.IsRemembered | Activator$ Player.Opponent | Description$ Text.\n\
SVar:X:Count$Kicked.2.0\nOracle:Text.";
const OWL: &str = "Name:Test Owl\nManaCost:1\nTypes:Creature Bird\nPT:1/2\nOracle:";
const BLESS: &str = "Name:Test Bless\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | NumAtt$ 1 | NumDef$ 1 | SpellDescription$ Text.\nOracle:Text.";
const LENS: &str = "Name:Test Lens\nManaCost:0\nTypes:Artifact\n\
S:Mode$ IgnoreHexproof | Activator$ You | ValidEntity$ Creature.OppCtrl | Description$ Text.\n\
A:AB$ Tap | Cost$ 1 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const BLINK: &str = "Name:Test Shift\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberChanged$ True | SubAbility$ Return | SpellDescription$ Text.\n\
SVar:Return:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const CHANGE: &str = "Name:Test Tile\nManaCost:0\nTypes:Instant\nA:SP$ Animate | ValidTgts$ Creature | Types$ Enchantment | RemoveCardTypes$ True | RemoveCreatureTypes$ True | Duration$ Permanent | SpellDescription$ Text.\nOracle:Text.";
fn setup(active: PlayerId) -> (Script, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BARRIER, OWL, BLESS, LENS, BLINK, CHANGE], &[]),
        1410,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Bless");
        sc.card(p, Battlefield, "Forest");
    }
    let shield = sc.card(A, Hand, "Test Distant Screen");
    sc.cards(A, Hand, &["Test Shift", "Test Tile"]);
    let id = sc.card(B, Battlefield, "Test Owl");
    sc.card(C, Battlefield, "Test Lens");
    let s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(shield)).join(" ");
    assert!(
        text.contains(
            "can't be the target of spells or abilities your opponents control this turn"
        ),
        "{text}"
    );
    (s, id)
}
fn cast(s: &mut Script, id: ObjectId, kick: bool) {
    s.cast("Test Distant Screen");
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::Kicker)
    );
    s.pick("kicker", |_, o| {
        if kick {
            matches!(o, OptionDesc::PayCost { .. })
        } else {
            *o == OptionDesc::Decline
        }
    });
    s.target_object(id).pay().pass_all();
}
fn legal(s: &Script, id: ObjectId, by: PlayerId) -> bool {
    is_legal(
        &s.st,
        &TargetFilter::Permanent(vec![Default::default()]),
        Target::Object(id),
        by,
        None,
        None,
    )
}
#[test]
fn the_controller_of_an_opposing_creature_cannot_target_it_either() {
    for kick in [false, true] {
        let (mut s, id) = setup(A);
        cast(&mut s, id, kick);
        let c = chars(&s.st, id);
        assert_eq!(c.power, Some(if kick { 3 } else { 1 }));
        assert!(!c.has(Keyword::Hexproof));
        assert!(legal(&s, id, A));
        assert!(!legal(&s, id, B));
        assert!(!legal(&s, id, C));
        s.cast("Test Bless").target_object(id).pass_all();
        s.pass();
        assert!(!s.can_cast("Test Bless"));
        s.pass();
        assert!(!s.can_cast("Test Bless"));
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    }
}
#[test]
fn already_targeting_spells_and_abilities_recheck_on_resolution() {
    for ability in [true, false] {
        let (mut s, id) = setup(C);
        if ability {
            s.activate("Test Lens");
        } else {
            s.cast("Test Bless");
        }
        s.target_object(id).pay().pass();
        cast(&mut s, id, false);
        let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            g.pass_all();
            assert_eq!(g.count(|e| matches!(e, Event::Fizzled { .. })), 1);
            assert_eq!(chars(&g.st, id).power, Some(1));
            assert!(!g.st.object(id).tapped);
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}
#[test]
fn the_rule_survives_type_changes_until_cleanup_but_not_a_zone_change() {
    let (mut s, id) = setup(A);
    cast(&mut s, id, false);
    s.cast("Test Tile").target_object(id).pass_all();
    assert!(!chars(&s.st, id).is(card_model::CardType::Creature));
    assert!(!legal(&s, id, B));
    s.pass_all().pass_all();
    assert_eq!(s.st.turn.active, B);
    assert!(legal(&s, id, B));
    let (mut s, id) = setup(A);
    cast(&mut s, id, false);
    s.cast("Test Shift").target_object(id).pass_all();
    let new = s.find(B, Battlefield, "Test Owl").unwrap();
    assert_ne!(id, new);
    assert!(legal(&s, new, B));
}
#[test]
fn reject_unrelated_sources_objects_or_durations() {
    for bad in [
        BARRIER.replace("Activator$ Player.Opponent", "Activator$ You"),
        BARRIER.replace("Card.IsRemembered", "Creature.YouCtrl"),
        BARRIER.replace("ExileOnMoved$ Battlefield", "Duration$ Permanent"),
        BARRIER.replace("Player.Opponent", "Player.Opponent | ValidSA$ Spell"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1341. The restriction is a static ability of the Aura.
const SHADE: &str = "Name:Test High Shade\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
 S:Mode$ CantBlockBy | ValidAttacker$ Creature.EnchantedBy | ValidBlocker$ Creature.withoutFlying+withoutReach | Description$ Text.\n\
 S:Mode$ CantTarget | ValidTarget$ Card.EnchantedBy | Activator$ Opponent | Description$ Text.\nOracle:Text.";
const TAKE: &str = "Name:Test Theft\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const REMOVE: &str = "Name:Test Light\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn attached() -> (Script, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SHADE, OWL, BLESS, LENS, TAKE, REMOVE], &[]),
        1341,
    );
    sc.turn(A, Step::PostcombatMain);
    let owl = sc.card(B, Battlefield, "Test Owl");
    let aura = sc.card(A, Battlefield, "Test High Shade");
    sc.attach(aura, owl);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
        sc.card(p, Hand, "Test Bless");
        sc.card(p, Battlefield, "Forest");
        sc.card(p, Battlefield, "Test Lens");
    }
    sc.cards(B, Hand, &["Test Theft", "Test Light"]);
    (Script::new(sc.build()), owl, aura)
}
#[test]
fn the_aura_restricts_both_opponents_including_the_hosts_controller() {
    let (mut s, owl, aura) = attached();
    let text = rules_text(s.st.card_def(aura)).join(" ");
    assert!(
        text.contains("your opponents control") && text.contains("flying"),
        "{text}"
    );
    assert!(!chars(&s.st, owl).has(Keyword::Hexproof));
    assert!(legal(&s, owl, A));
    assert!(s.can_cast("Test Bless"));
    assert!(s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    for p in [B, C] {
        s.pass();
        assert_eq!(s.who(), p);
        assert!(!legal(&s, owl, p));
        assert!(!s.can_cast("Test Bless"));
        assert!(!s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { .. })));
    }
}
#[test]
fn recheck_the_auras_controller_for_both_spells_and_abilities() {
    for ability in [false, true] {
        let (mut s, owl, aura) = attached();
        if ability {
            s.activate("Test Lens");
        } else {
            s.cast("Test Bless");
        }
        s.target_object(owl).pay().pass();
        s.cast("Test Theft").target_object(aura).pass_all();
        s.st = load_json(&save_json(&s.st)).unwrap();
        assert!(legal(&s, owl, B));
        assert!(!legal(&s, owl, A));
        assert!(!legal(&s, owl, C));
        s.pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
        assert_eq!(chars(&s.st, owl).power, Some(1));
        assert!(!s.st.object(owl).tapped);
    }
}
#[test]
fn the_host_remains_targetable_after_the_aura_leaves() {
    let (mut s, owl, aura) = attached();
    s.pass().cast("Test Light").target_object(aura).pass_all();
    assert!(s.find(A, Graveyard, "Test High Shade").is_some());
    for p in [A, B, C] {
        assert!(legal(&s, owl, p));
    }
}
#[test]
fn unsupported_aura_prohibitions_are_blocked() {
    for (x, y) in [
        ("Card.EnchantedBy", "Card.Self"),
        ("Activator$ Opponent", "Activator$ You"),
        (
            "Activator$ Opponent",
            "Activator$ Opponent | ValidSA$ Spell",
        ),
        ("K:Enchant:Creature", "K:Enchant:Artifact"),
    ] {
        assert!(
            !forge_test_blockers(&SHADE.replace(x, y)).is_empty(),
            "{x} -> {y}"
        );
    }
}
