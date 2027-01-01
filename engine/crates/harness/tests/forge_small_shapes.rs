//! Small compiler shapes (decisions.md D-097): `TokenTapped$` on a created token, the
//! `.StrictlyOther` filter property and `.Artifact` as a property (`.ThisTurnEntered` and two
//! card types at once: D-100).
//! Invented cards in Forge's script format, compiled the way real ones are, then played.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, PlayerId};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 3] = [
    (
        "b_4_1_test_skeleton",
        "Name:Test Skeleton Token\nManaCost:no cost\nTypes:Creature Skeleton\nPT:4/1\nOracle:Text.",
    ),
    (
        "g_1_1_test_squirrel",
        "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
    ),
    (
        "c_a_test_treasure",
        "Name:Test Treasure Token\nManaCost:no cost\nTypes:Artifact Treasure\nOracle:Text.",
    ),
];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn scenario(cards: &[String]) -> Scenario {
    let all: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&all, &TOKENS),
        31,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

/// Everyone passes until the stack is empty again.
fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all().keep_graveyard_order();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

/// The permanents `p` controls with this name.
fn named(s: &Script, p: PlayerId, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name && chars(&s.st, id).controller == p)
        .collect()
}

fn life(s: &Script, p: PlayerId) -> i32 {
    s.st.players[p.0 as usize].life
}

// ---------------------------------------------------------------------------------------
// TokenTapped$ True

fn muster() -> String {
    card(
        "Test Tapped Muster",
        "W",
        "Sorcery",
        "A:SP$ Token | TokenAmount$ 2 | TokenScript$ b_4_1_test_skeleton | TokenTapped$ True | TokenOwner$ You | SpellDescription$ Text.",
    )
}

fn lantern() -> String {
    card(
        "Test Tap Lantern",
        "1",
        "Artifact",
        "T:Mode$ Taps | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1",
    )
}

fn season() -> String {
    card(
        "Test Tapped Season",
        "2 G",
        "Enchantment",
        "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceToken | Type$ Amount",
    )
}

fn chatter() -> String {
    card(
        "Test Tapped Chatter",
        "2 B",
        "Enchantment",
        "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceToken | Type$ AddToken | TokenScript$ g_1_1_test_squirrel",
    )
}

// CR 110.5b (2026-11-06): "Permanents enter the battlefield untapped ... unless a spell or
// ability says otherwise" — "create a tapped token" says otherwise. Entering tapped is not
// tapping (CR 701.26a: to tap is to turn a permanent sideways), so "whenever a creature you
// control becomes tapped" does not trigger (D-080: only `GameAction::Tap` detects it).
#[test]
fn tapped_tokens_enter_tapped_and_are_not_tapped_by_anything() {
    let mut sc = scenario(&[muster(), lantern()]);
    sc.cards(P0, Zone::Battlefield, &["Test Tap Lantern", "Plains"]);
    sc.card(P0, Zone::Hand, "Test Tapped Muster");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Tapped Muster").pay();
    settle(&mut s);
    let skeletons = named(&s, P0, "Test Skeleton Token");
    assert_eq!(skeletons.len(), 2);
    assert!(skeletons.iter().all(|&id| s.st.object(id).tapped));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(life(&s, P0), before, "nothing became tapped");
}

// The same lantern does see a creature that is tapped (so the test above means something).
#[test]
fn the_lantern_sees_a_creature_being_tapped() {
    let freeze = card(
        "Test Freeze",
        "U",
        "Sorcery",
        "A:SP$ Tap | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Text.",
    );
    let bear = card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2");
    let mut sc = scenario(&[freeze, lantern(), bear]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Tap Lantern", "Test Grizzly", "Island"],
    );
    sc.card(P0, Zone::Hand, "Test Freeze");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Freeze").target("Test Grizzly").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 1);
}

// CR 614.1a, 614.5, 701.7b. Both replacements modify the same
// creation event. The original tapped instruction applies to both
// groups in either order (D-224, Chatterfang release notes).
#[test]
fn doubling_and_adding_tokens_preserve_the_tapped_instruction_in_either_order() {
    for first in [0, 1] {
        let mut sc = scenario(&[muster(), season(), chatter(), lantern()]);
        sc.cards(
            P0,
            Zone::Battlefield,
            &[
                "Test Tapped Season",
                "Test Tapped Chatter",
                "Test Tap Lantern",
                "Plains",
            ],
        );
        sc.card(P0, Zone::Hand, "Test Tapped Muster");
        let mut s = Script::new(sc.build());
        let before = life(&s, P0);
        s.cast("Test Tapped Muster").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        s.respond(engine_core::Response::Pick(vec![first]));
        settle(&mut s);
        for name in ["Test Skeleton Token", "Test Squirrel Token"] {
            let tokens = named(&s, P0, name);
            assert_eq!(tokens.len(), 4, "{name}, replacement {first} first");
            assert!(tokens.iter().all(|&id| s.st.object(id).tapped));
        }
        assert_eq!(
            life(&s, P0),
            before,
            "entering tapped did not trigger the lantern"
        );
    }
}

#[test]
fn the_text_of_a_tapped_token() {
    let cat = forge_test_catalog(&[&muster()], &TOKENS);
    let id = cat.find("Test Tapped Muster").unwrap();
    let text =
        card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
            .join(" ");
    assert!(
        text.starts_with("Create two tapped 4/1 colorless Skeleton creature tokens"),
        "{text}"
    );
}

// Tokens created attacking are built (D-107, forge_enters_attacking.rs); created blocking
// (CR 509.1: put onto the battlefield blocking) is not.
#[test]
fn tokens_created_blocking_stay_blocked() {
    let c = card(
        "Test Attacking Muster",
        "W",
        "Sorcery",
        "A:SP$ Token | TokenScript$ b_4_1_test_skeleton | TokenTapped$ True | TokenBlocking$ Remembered | SpellDescription$ Text.",
    );
    let blockers = forge_test_blockers(&c);
    assert!(
        blockers.iter().any(|b| b.contains("TokenBlocking")),
        "{blockers:?}"
    );
}

// ---------------------------------------------------------------------------------------
// .Artifact (a card type as a property, after a head that names no type)

fn gizmo() -> String {
    card("Test Cogwork Gizmo", "1", "Artifact", "")
}

fn golem() -> String {
    card(
        "Test Cogwork Golem",
        "3",
        "Artifact Creature Golem",
        "PT:2/2",
    )
}

// CR 205.2a, 300.1 (2026-11-06): the card types are artifact, creature, ...; an object has
// every type on its type line, so an artifact creature is an artifact (and a creature).
// "Card.Artifact+YouCtrl" is any card (here: any permanent, Count$Valid looks at the
// battlefield) of that type; whoever controls the creature that isn't one does not matter.
#[test]
fn a_card_type_as_a_property_counts_every_object_with_that_type() {
    let tally = card(
        "Test Tally",
        "U",
        "Sorcery",
        "A:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\n\
         SVar:X:Count$Valid Card.Artifact+YouCtrl",
    );
    let mut sc = scenario(&[tally, gizmo(), golem(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Island"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Cogwork Gizmo", "Test Cogwork Golem", "Test Grizzly"],
    );
    sc.cards(P1, Zone::Battlefield, &["Test Cogwork Gizmo"]);
    sc.card(P0, Zone::Hand, "Test Tally");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Tally").pay();
    settle(&mut s);
    assert_eq!(life(&s, P0), before + 2, "the Gizmo and the Golem");
}

// CR 205.2a (2026-11-06): "all artifacts" means every artifact whatever else it is: the
// Golem is destroyed, the Gizmo is, the Grizzly is not.
#[test]
fn destroy_all_with_a_card_type_property() {
    let wreck = card(
        "Test Wreck",
        "2",
        "Sorcery",
        "A:SP$ DestroyAll | ValidCards$ Permanent.Artifact | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[wreck, gizmo(), golem(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Cogwork Gizmo", "Test Cogwork Golem", "Test Grizzly"],
    );
    sc.card(P0, Zone::Hand, "Test Wreck");
    let mut s = Script::new(sc.build());
    s.cast("Test Wreck").pay();
    settle(&mut s);
    assert!(named(&s, P0, "Test Cogwork Gizmo").is_empty());
    assert!(named(&s, P0, "Test Cogwork Golem").is_empty());
    assert_eq!(named(&s, P0, "Test Grizzly").len(), 1);
}

// Two card types at once ("artifact creature") are built, D-100: `forge_two_types.rs`.

// `.ThisTurnEntered` is built, D-100: `forge_this_turn.rs`.

// ---------------------------------------------------------------------------------------
// .StrictlyOther

fn herald() -> String {
    card(
        "Test Banner Bearer",
        "W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigCounters | TriggerDescription$ Text.\n\
         SVar:TrigCounters:DB$ PutCounterAll | ValidCards$ Creature.StrictlyOther+YouCtrl | CounterType$ P1P1 | CounterNum$ 1 | SubAbility$ DBGain\n\
         SVar:DBGain:DB$ GainLife | LifeAmount$ X\n\
         SVar:X:Count$Valid Creature.StrictlyOther+YouCtrl",
    )
}

fn martyr() -> String {
    card(
        "Test Last Stand",
        "W",
        "Creature Human",
        "PT:1/1\n\
         T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Card.Self | Execute$ TrigCounters | TriggerDescription$ Text.\n\
         SVar:TrigCounters:DB$ PutCounterAll | ValidCards$ Creature.StrictlyOther | CounterType$ P1P1 | CounterNum$ 1",
    )
}

fn smite() -> String {
    card(
        "Test Smite",
        "1",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Text.",
    )
}

fn bear() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2")
}

fn power_of(s: &Script, id: ObjectId) -> i32 {
    chars(&s.st, id).power.expect("a creature")
}

// CR 400.7 (2026-11-06): an object that moves to a new zone becomes a new object. Forge's
// `Other` compares the card, `StrictlyOther` the object (`equalsWithGameTimestamp`); here an
// object is one incarnation with its own id, so "each other creature you control" is every
// creature but the one that is the source: the one on the battlefield, and nowhere else.
#[test]
fn each_other_creature_you_control_leaves_the_source_alone() {
    let mut sc = scenario(&[herald(), bear()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let mine = sc.card(P0, Zone::Battlefield, "Test Grizzly");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Banner Bearer");
    let mut s = Script::new(sc.build());
    let before = life(&s, P0);
    s.cast("Test Banner Bearer").pay();
    settle(&mut s);
    let herald = named(&s, P0, "Test Banner Bearer")[0];
    assert_eq!(power_of(&s, mine), 3, "another creature you control");
    assert_eq!(power_of(&s, theirs), 2, "not one you don't control");
    assert_eq!(power_of(&s, herald), 1, "not the source itself");
    assert_eq!(life(&s, P0), before + 1, "Count$Valid: one other creature");
}

// CR 603.10a, 400.7 (2026-11-06): a leaves-the-battlefield trigger looks back; the source is
// in the graveyard when "each other creature" is counted, as a new object, so every creature
// still on the battlefield, whoever controls it, gets the counter.
#[test]
fn each_other_creature_after_the_source_died() {
    let mut sc = scenario(&[martyr(), bear(), smite()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    sc.card(P0, Zone::Battlefield, "Test Last Stand");
    let mine = sc.card(P0, Zone::Battlefield, "Test Grizzly");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Smite");
    let mut s = Script::new(sc.build());
    s.cast("Test Smite").target("Test Last Stand").pay();
    settle(&mut s);
    assert!(named(&s, P0, "Test Last Stand").is_empty());
    assert_eq!(power_of(&s, mine), 3);
    assert_eq!(power_of(&s, theirs), 3);
}
