//! D-2705. CR 604.3, 613.4a, 702.1c, 702.167. See docs/rules-notes/d2705-craft-characteristics.md.
use card_model::{Color, CounterKind, Keyword, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRONT: &str = "Test Reed Loom";
const BACK: &str = "Test Reed Drake";
const LOOM: &str = "Name:Test Reed Loom\nManaCost:0\nTypes:Artifact\n\
 K:Craft:U XMin1 ExileCtrlOrGrave<X/Creature.Other>\nSVar:X:Count$xPaid\n\
 AlternateMode:DoubleFaced\nOracle:Craft with one or more creatures {U}\n\nALTERNATE\n\n\
 Name:Test Reed Drake\nManaCost:no cost\nColors:blue\nTypes:Creature Drake\nPT:*/*\n\
 S:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\n\
 SVar:X:ExiledWith$CardPower\n\
 S:Mode$ Continuous | EffectZone$ Battlefield | AffectedDefined$ Self | SharedKeywordsZone$ Exile | SharedRestrictions$ Card.ExiledWithSource | AddKeyword$ Flying & Haste & Protection & Hexproof | Description$ Text.\n\
 Oracle:Both stats use the total power of the exiled cards used to craft it.\\nThis has flying as long as an exiled card used to craft it has flying. The same is true for haste, protection, and hexproof.";
const BIRD: &str = "Name:Test Reed Bird\nManaCost:1 U\nTypes:Creature Bird\nPT:4/1\nK:Flying\nK:Lifelink\nK:Hexproof:Red\nK:Protection from green\nOracle:Text.";
const FOX: &str = "Name:Test Reed Fox\nManaCost:R\nTypes:Creature Fox\nPT:2/1\nK:Haste\nK:Protection from black\nOracle:Text.";
const SNAIL: &str = "Name:Test Reed Snail\nManaCost:1\nTypes:Creature Snail\nPT:-1/3\nOracle:Text.";
const TREE: &str = "Name:Test Reed Tree\nManaCost:G\nTypes:Creature Treefolk\nPT:*/*\nS:Mode$ Continuous | CharacteristicDefining$ True | SetPower$ X | SetToughness$ X | Description$ Text.\nSVar:X:Count$Valid Creature.YouCtrl\nOracle:Text.";
const RETRIEVE: &str = "Name:Test Reed Cache\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card.faceUp | Origin$ Exile | ChangeNum$ 1 | Destination$ Graveyard | SpellDescription$ Text.\nOracle:Text.";
const RECALL: &str = "Name:Test Reed Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BANISH: &str = "Name:Test Reed Feast\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | ValidTgts$ Card | Origin$ Graveyard | Destination$ Exile | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Reed Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[LOOM, BIRD, FOX, SNAIL, TREE, RETRIEVE, RECALL, BANISH, COPY],
            &[],
        ),
        2705,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 8);
    }
    sc.card(A, Battlefield, FRONT);
    sc.cards(A, Battlefield, &["Island", "Island"]);
    sc
}
fn start(s: &mut Script, max: usize) {
    s.activate(FRONT).pay();
    assert_eq!(s.kind(), ChoiceKind::CraftMaterials);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max });
}
fn stats(s: &Script, id: ObjectId, n: i32) {
    let c = chars(&s.st, id);
    assert_eq!((c.power, c.toughness), (Some(n), Some(n)));
}

#[test]
fn mix_zones_sum_signed_exiled_power_and_share_only_listed_abilities() {
    let mut sc = setup();
    let bird = sc.card(A, Battlefield, "Test Reed Bird");
    sc.counters(bird, CounterKind::PlusOne, 3);
    sc.cards(
        A,
        Graveyard,
        &["Test Reed Fox", "Test Reed Snail", "Island"],
    );
    sc.card(B, Battlefield, "Test Reed Bird");
    sc.card(B, Graveyard, "Test Reed Fox");
    sc.cards(A, Hand, &["Test Reed Cache", "Test Reed Feast"]);
    let mut s = Script::new(sc.build());
    let front = s.find(A, Battlefield, FRONT).unwrap();
    let text = rules_text(s.st.card_def(front)).join(" ");
    assert!(text.contains("Craft with one or more creatures {U}"));
    assert!(text.contains("Exile one or more other creatures"));
    start(&mut s, 3);
    s.respond(Response::Pick(vec![0, 1, 2]));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        let drake = g.find(A, Battlefield, BACK).unwrap();
        stats(g, drake, 5);
        let c = chars(&g.st, drake);
        for kw in [
            Keyword::Flying,
            Keyword::Haste,
            Keyword::HexproofFrom(Quality::Color(Color::Red)),
            Keyword::Protection(Quality::Color(Color::Black)),
            Keyword::Protection(Quality::Color(Color::Green)),
        ] {
            assert!(c.keywords.contains(&kw), "{kw:?}");
        }
        assert!(!c.keywords.contains(&Keyword::Hexproof));
        assert!(!c.has(Keyword::Lifelink));
        g.cast("Test Reed Cache")
            .target("Test Reed Bird")
            .pay()
            .pass_all();
        stats(g, drake, 1);
        let c = chars(&g.st, drake);
        assert!(!c.has(Keyword::Flying));
        assert!(c.has(Keyword::Haste));
        assert!(!c.has(Keyword::Protection(Quality::Color(Color::Green))));
        g.cast("Test Reed Feast")
            .target("Test Reed Bird")
            .pay()
            .pass_all();
        stats(g, drake, 1);
        assert!(!chars(&g.st, drake).has(Keyword::Flying));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_materials_own_characteristic_defining_ability_is_live_in_exile() {
    let mut sc = setup();
    sc.card(A, Graveyard, "Test Reed Tree");
    sc.card(A, Hand, "Test Reed Fox");
    sc.card(A, Battlefield, "Mountain");
    let mut s = Script::new(sc.build());
    start(&mut s, 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    let id = s.find(A, Battlefield, BACK).unwrap();
    stats(&s, id, 1);
    s.cast("Test Reed Fox").pay().pass_all();
    stats(&s, id, 2);
    assert!(!chars(&s.st, id).has(Keyword::Haste));
}

#[test]
fn a_new_craft_uses_only_its_own_materials_and_a_copy_has_none() {
    let mut sc = setup();
    let bird = sc.card(A, Graveyard, "Test Reed Bird");
    sc.card(A, Graveyard, "Test Reed Fox");
    sc.cards(A, Hand, &["Test Reed Recall", "Test Reed Echo"]);
    let mut s = Script::new(sc.build());
    start(&mut s, 2);
    s.pick("bird", |_, o| *o == OptionDesc::Card { card: bird })
        .pass_all();
    let first = s.find(A, Battlefield, BACK).unwrap();
    stats(&s, first, 4);
    s.cast("Test Reed Echo")
        .target_object(first)
        .pay()
        .pass_all();
    assert!(
        s.events
            .iter()
            .any(|e| matches!(e, Event::TokenCreated { .. }))
    );
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == BACK)
            .count(),
        1,
        "a zero-toughness copy dies"
    );
    s.cast("Test Reed Recall")
        .target_object(first)
        .pay()
        .pass_all();
    s.cast(FRONT).pay().pass_all();
    start(&mut s, 1);
    s.respond(Response::Pick(vec![0])).pass_all();
    let second = s.find(A, Battlefield, BACK).unwrap();
    stats(&s, second, 2);
    assert!(s.find(A, Exile, "Test Reed Bird").is_some());
    assert!(!chars(&s.st, second).has(Keyword::Flying));
    assert!(chars(&s.st, second).has(Keyword::Haste));
}
#[test]
fn unsupported_links_counts_and_keyword_lists_stay_blocked() {
    for (old, new) in [
        ("XMin1", "XMin2"),
        ("Creature.Other", "Artifact.Other"),
        ("ExiledWith$CardPower", "ExiledWith$CardToughness"),
        ("Card.ExiledWithSource", "Creature.YouCtrl"),
        ("SharedKeywordsZone$ Exile", "SharedKeywordsZone$ Graveyard"),
        ("Flying & Haste", "Mystery & Haste"),
        ("SetToughness$ X", "SetToughness$ 2"),
        ("the exiled cards used to craft it", "your hand"),
        ("an exiled card used to craft it", "a token"),
        ("AffectedDefined$ Self", "AffectedDefined$ You"),
    ] {
        let card = LOOM.replace(old, new);
        assert!(!forge_test_blockers(&card).is_empty(), "{old}");
    }
}

#[test]
fn a_token_can_pay_but_does_not_supply_power_or_abilities() {
    let mut sc = setup();
    let bird = sc.card(B, Battlefield, "Test Reed Bird");
    sc.card(A, Hand, "Test Reed Echo");
    sc.card(A, Graveyard, "Test Reed Fox");
    let mut s = Script::new(sc.build());
    s.cast("Test Reed Echo")
        .target_object(bird)
        .pay()
        .pass_all();
    let copy = s.find(A, Battlefield, "Test Reed Bird").unwrap();
    assert!(s.st.object(copy).is_token);
    start(&mut s, 2);
    s.respond(Response::Pick(vec![0, 1]));
    assert_eq!(s.st.stack.last().unwrap().crafted_with.len(), 1);
    s.pass_all();
    let id = s.find(A, Battlefield, BACK).unwrap();
    stats(&s, id, 2);
    assert!(!chars(&s.st, id).has(Keyword::Flying));
}
