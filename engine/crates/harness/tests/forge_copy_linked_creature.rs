//! D-2038. See docs/rules-notes/d2038-copy-linked-creature.md.
use card_model::{CardType, Color, Keyword, Supertype, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId,
    layers::chars,
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield as Field, Exile, Graveyard, Hand},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LENS: &str = "Name:Test Meadow Lens\nManaCost:2\nTypes:Artifact\n\
 A:AB$ ChangeZone | Cost$ 0 | Origin$ Graveyard | Destination$ Exile | Imprint$ True | ValidTgts$ Creature | SorcerySpeed$ True | SpellDescription$ Text.\n\
 A:AB$ CopyPermanent | Cost$ 0 | ValidTgts$ Creature.IsImprinted+ExiledWithSource | TgtZone$ Exile | Defined$ Targeted | SetPower$ 3 | SetToughness$ 4 | AddTypes$ Creature & Bird | RemoveCardTypes$ True | RemoveSubTypes$ True | SetColor$ Blue | AddKeywords$ Flying | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Text.";
const FOX: &str = "Name:Test Meadow Fox\nManaCost:G\nTypes:Legendary Artifact Creature Food Shapeshifter\nPT:1/1\nK:Changeling\nK:Vigilance\nOracle:Text.";
const DUSK: &str = "Name:Test Meadow Moon\nManaCost:2\nTypes:Creature Cat\nPT:2/1\n\
 A:AB$ SetState | Cost$ 0 | Mode$ Transform | Defined$ Self | SpellDescription$ Text.\n\
 AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
 Name:Test Meadow Sun\nManaCost:no cost\nColors:white\nTypes:Creature Bear\nPT:4/5\nK:Vigilance\nOracle:Text.";
const BLINK: &str = "Name:Test Meadow Trip\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact | RememberChanged$ True | SubAbility$ Home | SpellDescription$ Text.\n\
 SVar:Home:DB$ ChangeZone | Origin$ Exile | Destination$ Battlefield | Defined$ Remembered | SubAbility$ Done\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const COPY: &str = "Name:Test Meadow Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[LENS, FOX, DUSK, BLINK, COPY], &[]),
        2038,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 6);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
fn ability(o: &OptionDesc, src: ObjectId, i: u16) -> bool {
    matches!(o, OptionDesc::ActivateAbility{source,ability} if *source==src && ability.index==i)
}
fn activate(s: &mut Script, src: ObjectId, i: u16) {
    s.pick("lens ability", |_, o| ability(o, src, i));
}
fn store(s: &mut Script, src: ObjectId, card: ObjectId) -> ObjectId {
    activate(s, src, 0);
    s.target_object(card).pay().pass_all();
    *s.st.zones.exile.last().unwrap()
}
fn check(s: &Script, token: ObjectId) {
    let c = chars(&s.st, token);
    assert_eq!(c.controller, A);
    assert_eq!(s.st.object(token).owner, A);
    assert!(s.st.object(token).is_token);
    assert_eq!(c.card_types, [CardType::Creature]);
    assert_eq!(c.colors, [Color::Blue]);
    assert_eq!((c.power, c.toughness), (Some(3), Some(4)));
    assert!(!c.all_creature_types && c.has_subtype("Bird"));
    assert!(c.has(Keyword::Flying));
}

#[test]
fn activated_copy_targets_one_of_its_own_cards_preserving_the_link_and_supertype() {
    let mut sc = scene();
    let lenses = sc.cards(A, Field, &["Test Meadow Lens"; 2]);
    let fox = sc.card(B, Graveyard, "Test Meadow Fox");
    let moons = sc.cards(A, Graveyard, &["Test Meadow Moon"; 2]);
    let unrelated = sc.card(A, Exile, "Test Meadow Fox");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(lenses[0])).join(" ");
    assert!(
        text.contains("target creature card exiled with this artifact")
            && text.contains("3/4 blue Bird creature with flying"),
        "{text}"
    );
    assert!(!s.has(|_, o| ability(o, lenses[0], 1)));
    let first = store(&mut s, lenses[0], fox);
    let second = store(&mut s, lenses[0], moons[0]);
    let other = store(&mut s, lenses[1], moons[1]);
    activate(&mut s, lenses[0], 1);
    for (card, valid) in [
        (first, true),
        (second, true),
        (other, false),
        (unrelated, false),
    ] {
        assert_eq!(
            s.has(|_, o| matches!(o,OptionDesc::Target{target:Target::Object(t)} if *t==card)),
            valid
        );
    }
    s.target_object(first).pay();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.find(B, Exile, "Test Meadow Fox"), Some(first));
        let token = g.find(A, Field, "Test Meadow Fox").unwrap();
        check(g, token);
        let c = chars(&g.st, token);
        assert!(!c.has_subtype("Shapeshifter") && !c.has_subtype("Food"));
        assert!(c.supertypes.contains(&Supertype::Legendary) && c.has(Keyword::Vigilance));
        activate(g, lenses[0], 1);
        g.target_object(second).pay().pass_all();
        check(g, g.find(A, Field, "Test Meadow Moon").unwrap());
    }
}

#[test]
fn returned_lens_has_a_new_link_but_original_activation_still_resolves() {
    let mut sc = scene();
    let lens = sc.card(A, Field, "Test Meadow Lens");
    let fox = sc.card(B, Graveyard, "Test Meadow Fox");
    sc.card(A, Hand, "Test Meadow Trip");
    let mut s = Script::new(sc.build());
    let model = store(&mut s, lens, fox);
    activate(&mut s, lens, 1);
    s.target_object(model)
        .pay()
        .cast("Test Meadow Trip")
        .target_object(lens)
        .pay()
        .pass_all()
        .pass_all();
    check(&s, s.find(A, Field, "Test Meadow Fox").unwrap());
    let new = s.find(A, Field, "Test Meadow Lens").unwrap();
    assert_ne!(lens, new);
    assert!(!s.has(|_, o| ability(o, new, 1)));
}

#[test]
fn copy_exceptions_survive_another_copy_and_transform() {
    let mut sc = scene();
    let lens = sc.card(A, Field, "Test Meadow Lens");
    let moon = sc.card(A, Graveyard, "Test Meadow Moon");
    sc.card(A, Hand, "Test Meadow Echo");
    let mut s = Script::new(sc.build());
    let model = store(&mut s, lens, moon);
    activate(&mut s, lens, 1);
    s.target_object(model).pay().pass_all();
    let token = s.find(A, Field, "Test Meadow Moon").unwrap();
    s.cast("Test Meadow Echo")
        .target_object(token)
        .pay()
        .pass_all();
    let echo = *s.st.zones.battlefield.last().unwrap();
    assert_ne!(token, echo);
    check(&s, echo);
    activate(&mut s, token, 0);
    s.pay().pass_all();
    check(&s, token);
    let sun = chars(&s.st, token);
    assert_eq!(sun.name, "Test Meadow Sun");
    assert!(sun.has(Keyword::Vigilance) && !sun.has_subtype("Bear"));
}

#[test]
fn incomplete_or_ambiguous_links_and_unhandled_exceptions_stay_blocked() {
    let exile = LENS
        .lines()
        .find(|l| l.starts_with("A:AB$ ChangeZone "))
        .unwrap();
    let copy = LENS
        .lines()
        .find(|l| l.starts_with("A:AB$ CopyPermanent "))
        .unwrap();
    for card in [
        LENS.replace(exile, ""),
        LENS.replace(exile, &format!("{exile}\n{exile}")),
        LENS.replace(copy, &format!("{copy}\n{copy}")),
        LENS.replace("Imprint$ True | ", ""),
        LENS.replace("IsImprinted", "IsRemembered"),
        LENS.replace("Defined$ Targeted", "Defined$ Self"),
        LENS.replace("TgtZone$ Exile", "TgtZone$ Graveyard"),
        LENS.replace("RemoveSubTypes$ True | ", ""),
        LENS.replace("SetColor$ Blue", "SetColor$ Blue | FutureConstraint$ True"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}
