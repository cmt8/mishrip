//! Rules about what players may cast and activate, and when (D-109): "your opponents can't
//! cast spells during your turn", "each player can't cast more than one spell each turn",
//! "you may cast spells as though they had flash", "activated abilities of artifacts can't
//! be activated" — on permanents and carried by resolved spells for a while. Invented cards
//! in Forge's format. Rules text: docs/rules-notes/d109-cast-and-activation-rules.md (CR
//! 101.2, 117.1a, 304.5, 307.5, 601.2, 601.3, 601.3a–e, 602.5, 605.1a, 605.3, 606.3, 608.2g,
//! 609.4, 702.8a, 702.34a, 707.10, 903.8).

use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

/// A permanent with one static line.
fn rule(name: &str, types: &str, line: &str) -> String {
    let pt = if types.contains("Creature") {
        "PT:2/2\n"
    } else {
        ""
    };
    card(name, "W", types, &format!("{pt}S:{line}"), "Text.")
}

fn instant() -> String {
    card(
        "Test Quick Study",
        "U",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    )
}

fn sorcery() -> String {
    card(
        "Test Slow Study",
        "U",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    )
}

fn bear() -> String {
    card("Test Bear", "G", "Creature Bear", "PT:2/2", "")
}

fn mana_elf() -> String {
    card(
        "Test Mana Elf",
        "G",
        "Creature Elf",
        "PT:1/1\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Add {G}.",
        "{T}: Add {G}.",
    )
}

fn mind_stone() -> String {
    card(
        "Test Mind Stone",
        "2",
        "Artifact",
        "A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.\n\
         A:AB$ Draw | Cost$ 1 T Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Draw a card.",
        "{T}: Add {C}.\\n{1}, {T}, Sacrifice this artifact: Draw a card.",
    )
}

fn scenario(players: u8, cards: &[&str], seed: u64) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(cards, &[]),
        seed,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc
}

fn named_cast(s: &Script, name: &str) -> bool {
    s.has(|s, o| match o {
        OptionDesc::CastSpell { card } => s.name(*card) == name,
        OptionDesc::CastFace { card, face } | OptionDesc::CastWith { card, face, .. } => {
            s.face_name(*card, *face) == name
        }
        _ => false,
    })
}

fn can_tap(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::TapForMana { source, .. } if *source == id))
}

fn can_activate(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == id))
}

fn text(cat: &card_model::CardCatalog, name: &str) -> String {
    card_model::describe::rules_text(cat.get(cat.find(name).expect(name))).join(" / ")
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// Until `p` has priority in `step` of their own turn with the stack empty.
fn until_step_of(s: &mut Script, p: PlayerId, step: Step) {
    drive_until(s, |s| {
        s.st.turn.active == p
            && s.st.turn.step == step
            && s.kind() == ChoiceKind::Priority
            && s.who() == p
            && s.st.stack.is_empty()
    });
}

const ABOLISHER: &str = "Name:Test Abolisher\nManaCost:W W\nTypes:Creature Human Cleric\nPT:2/2\n\
    S:Mode$ CantBeCast | ValidCard$ Card | Condition$ PlayerTurn | Caster$ Opponent | Description$ Text.\n\
    S:Mode$ CantBeActivated | ValidCard$ Artifact,Creature,Enchantment | AffectedZone$ Battlefield | Condition$ PlayerTurn | Activator$ Opponent\n\
    Oracle:During your turn, your opponents can't cast spells or activate abilities of artifacts, creatures, or enchantments.";

// CR 601.3 (2026-11-06): "A player can begin to cast a spell only if … no rule or effect
// prohibits that player from casting it"; CR 602.5: "A player can't begin to activate an
// ability that's prohibited from being activated"; CR 605.3: a mana ability is activated
// like any other (so "abilities of creatures" includes a creature's mana ability). Three
// players: both opponents are stopped during the controller's turn, and only then; a land
// is neither an artifact, a creature nor an enchantment.
#[test]
fn cr_601_3_602_5_during_your_turn_your_opponents_cant() {
    let cards = [ABOLISHER.to_string(), instant(), mana_elf()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(3, &cards, 71);
    sc.card(P0, Zone::Battlefield, "Test Abolisher");
    let mut elves = Vec::new();
    for p in [P0, P1, P2] {
        sc.card(p, Zone::Battlefield, "Island");
        sc.card(p, Zone::Hand, "Test Quick Study");
        elves.push(sc.card(p, Zone::Battlefield, "Test Mana Elf"));
    }
    sc.turn(P0, Step::PrecombatMain);
    let cat = sc.build();
    let mut s = Script::new(cat);
    assert!(named_cast(&s, "Test Quick Study"), "its controller may");
    assert!(can_tap(&s, elves[0]));
    for (i, p) in [P1, P2].into_iter().enumerate() {
        s.pass();
        assert_eq!(s.who(), p);
        assert!(!named_cast(&s, "Test Quick Study"), "{p:?} can't cast");
        assert!(
            !can_tap(&s, elves[i + 1]),
            "{p:?} can't tap a creature for mana"
        );
        let island =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| s.name(id) == "Island" && s.st.object(id).controller == p)
                .unwrap();
        assert!(can_tap(&s, island), "a land is none of those");
    }
    // In P1's turn, P1 may again.
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(named_cast(&s, "Test Quick Study"));
    assert!(can_tap(&s, elves[1]));
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Abolisher"),
        "Your opponents can't cast spells during your turn. / Your opponents can't activate \
         abilities of artifacts, creatures or enchantments during your turn."
    );
}

// CR 307.5: "only any time they could cast a sorcery" means "the player must have priority,
// it must be during the main phase of their turn, and the stack must be empty"; CR 101.2: a
// permission to cast spells as though they had flash (CR 609.4) doesn't lift it. An
// instant is held to it too. On their own main phase, stack empty, they may.
#[test]
fn cr_307_5_101_2_only_any_time_they_could_cast_a_sorcery() {
    let raveler = rule(
        "Test Raveler",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.",
    );
    let orrery = rule(
        "Test Orrery",
        "Artifact",
        "Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.",
    );
    let cards = [raveler, orrery, instant(), sorcery()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 72);
    sc.card(P0, Zone::Battlefield, "Test Raveler");
    sc.card(P1, Zone::Battlefield, "Test Orrery");
    sc.cards(P1, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P1, Zone::Hand, &["Test Quick Study", "Test Slow Study"]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Quick Study"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), P1);
    assert!(!named_cast(&s, "Test Quick Study"), "not in another's turn");
    assert!(!named_cast(&s, "Test Slow Study"), "flash doesn't lift it");
    // Their own turn: in the upkeep not, in the main phase yes, with the stack empty only.
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(!named_cast(&s, "Test Quick Study") && !named_cast(&s, "Test Slow Study"));
    until_step_of(&mut s, P1, Step::PrecombatMain);
    assert!(named_cast(&s, "Test Quick Study") && named_cast(&s, "Test Slow Study"));
    s.cast("Test Slow Study").pay();
    assert_eq!(s.who(), P1);
    assert!(
        !named_cast(&s, "Test Quick Study"),
        "with a spell on the stack, no sorcery could be cast"
    );
    // Its controller is not an opponent.
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Raveler"),
        "Each opponent can cast spells only any time they could cast a sorcery."
    );
}

// CR 117.1a: "A player may cast a noninstant spell during their main phase any time they
// have priority and the stack is empty"; CR 702.8a / 609.4: "you may cast spells as though
// they had flash" — a sorcery, a creature and a spell cast for an alternative cost (CR
// 118.9: its flashback, CR 702.34a) in another player's turn. Only the controller ("you").
#[test]
fn cr_702_8a_you_may_cast_spells_as_though_they_had_flash() {
    let orrery = rule(
        "Test Orrery",
        "Artifact",
        "Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.",
    );
    let looting = "Name:Test Looting\nManaCost:R\nTypes:Sorcery\n\
        K:Flashback:R\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
        Oracle:Draw a card.\\nFlashback {R}";
    let cards = [orrery, sorcery(), bear(), looting.to_string()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let build = |with: bool| {
        let mut sc = scenario(2, &cards, 73);
        if with {
            sc.card(P1, Zone::Battlefield, "Test Orrery");
        }
        sc.cards(P1, Zone::Battlefield, &["Island", "Forest", "Mountain"]);
        sc.cards(P1, Zone::Hand, &["Test Slow Study", "Test Bear"]);
        sc.card(P1, Zone::Graveyard, "Test Looting");
        sc.cards(P0, Zone::Hand, &["Test Slow Study"]);
        sc.cards(P0, Zone::Battlefield, &["Island"]);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.pass();
        assert_eq!(s.who(), P1);
        s
    };
    let s = build(false);
    assert!(!named_cast(&s, "Test Slow Study") && !named_cast(&s, "Test Bear"));
    assert!(!named_cast(&s, "Test Looting"));
    let mut s = build(true);
    assert!(named_cast(&s, "Test Slow Study"), "a sorcery");
    assert!(named_cast(&s, "Test Bear"), "a creature");
    assert!(
        named_cast(&s, "Test Looting"),
        "flashback, an alternative cost"
    );
    s.cast_with("Test Looting").pay();
    assert!(s.st.stack.iter().any(|o| s.name(o.id) == "Test Looting"));
    // The opponent (P0) has no such permission: in P1's turn P0 waits for its own.
    until_step_of(&mut s, P1, Step::PrecombatMain);
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(!named_cast(&s, "Test Slow Study"));
}

// CR 601.3e: a rule about spells with certain qualities is judged by the face being cast —
// a modal double-faced card's front sorcery is a noncreature spell, its back an artifact
// creature spell (CR 712.8b). "Can't cast noncreature spells" stops only the front; "you
// may cast creature spells as though they had flash" lets only the back be cast in another
// player's turn.
#[test]
fn cr_601_3e_judged_by_the_face_being_cast() {
    const KILN: &str = "Name:Test Kiln Blast\n\
        ManaCost:R\n\
        Types:Sorcery\n\
        A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\n\
        AlternateMode:Modal\n\
        Oracle:Text.\n\
        \n\
        ALTERNATE\n\
        \n\
        Name:Test Kiln Golem\n\
        ManaCost:1 R\n\
        Types:Artifact Creature Golem\n\
        PT:3/3\n\
        Oracle:";
    let gag = rule(
        "Test Gag",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | Description$ Text.",
    );
    let flash = rule(
        "Test Quick Hands",
        "Enchantment",
        "Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | Description$ Text.",
    );
    let cards = [KILN.to_string(), gag, flash];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 74);
    sc.card(P1, Zone::Battlefield, "Test Gag");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Kiln Blast");
    sc.turn(P0, Step::PrecombatMain);
    let s = Script::new(sc.build());
    assert!(!named_cast(&s, "Test Kiln Blast"), "the noncreature front");
    assert!(named_cast(&s, "Test Kiln Golem"), "the creature back");
    // Flash for creature spells: in P1's turn, only the back face.
    let mut sc = scenario(2, &cards, 74);
    sc.card(P0, Zone::Battlefield, "Test Quick Hands");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.card(P0, Zone::Hand, "Test Kiln Blast");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(!named_cast(&s, "Test Kiln Blast"));
    assert!(named_cast(&s, "Test Kiln Golem"));
}

// CR 601.3 with 903.8, 702.34a and 601.2: "can't cast spells from anywhere other than their
// hands" — not a commander from the command zone, not a flashback card from the graveyard;
// from the hand, yes. The controller's own commander is unaffected ("your opponents").
#[test]
fn cr_601_3_from_anywhere_other_than_their_hands() {
    let magistrate = rule(
        "Test Magistrate",
        "Creature Human Wizard",
        "Mode$ CantBeCast | ValidCard$ Card.!wasCastFromTheirHand | Caster$ Opponent | Description$ Text.",
    );
    let looting = "Name:Test Looting\nManaCost:R\nTypes:Sorcery\n\
        K:Flashback:R\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
        Oracle:Draw a card.\\nFlashback {R}";
    let captain = card(
        "Test Goblin Chief",
        "R",
        "Legendary Creature Goblin",
        "PT:1/1",
        "",
    );
    let cards = [magistrate, looting.to_string(), captain, bear()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let build = |with: bool, active: PlayerId| {
        let mut sc = scenario(2, &cards, 75);
        if with {
            sc.card(P0, Zone::Battlefield, "Test Magistrate");
        }
        for p in [P0, P1] {
            sc.cards(p, Zone::Battlefield, &["Mountain", "Mountain", "Forest"]);
            sc.commander(p, Zone::Command, "Test Goblin Chief");
        }
        sc.card(P1, Zone::Graveyard, "Test Looting");
        sc.card(P1, Zone::Hand, "Test Bear");
        sc.turn(active, Step::PrecombatMain);
        Script::new(sc.build())
    };
    let s = build(false, P1);
    assert!(named_cast(&s, "Test Goblin Chief") && named_cast(&s, "Test Looting"));
    let s = build(true, P1);
    assert!(
        !named_cast(&s, "Test Goblin Chief"),
        "not from the command zone"
    );
    assert!(!named_cast(&s, "Test Looting"), "not with flashback");
    assert!(named_cast(&s, "Test Bear"), "from the hand");
    let s = build(true, P0);
    assert!(
        named_cast(&s, "Test Goblin Chief"),
        "its controller's own commander"
    );
    assert_eq!(
        text(&s.st.catalog, "Test Magistrate"),
        "Your opponents can't cast spells from anywhere other than their hands."
    );
}

const EXPERTISE: &str = "Name:Test Expertise\nManaCost:1 U\nTypes:Instant\n\
    A:SP$ Draw | NumCards$ 1 | SubAbility$ DBPlay | SpellDescription$ Text.\n\
    SVar:DBPlay:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLE2 | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Controller$ You | Optional$ True\n\
    Oracle:Draw a card. You may cast a spell with mana value 2 or less from your hand without paying its mana cost.";

/// P0 casts Test Expertise in P1's turn (P0 has `rules` on its side, P1 `theirs`); the
/// cards P0 is offered to cast as it resolves.
fn offered_while_resolving(rules: &[&str], theirs: &[&str]) -> Vec<String> {
    let golem = rule(
        "Test Steel Golem",
        "Artifact Creature Golem",
        "Mode$ CantBeCast | ValidCard$ Creature | Caster$ You | Description$ Text.",
    );
    let raveler = rule(
        "Test Raveler",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.",
    );
    let cards = [EXPERTISE.to_string(), golem, raveler, bear(), sorcery()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 76);
    for r in rules {
        sc.card(P0, Zone::Battlefield, r);
    }
    for r in theirs {
        sc.card(P1, Zone::Battlefield, r);
    }
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Expertise", "Test Bear", "Test Slow Study"],
    );
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), P0);
    s.cast("Test Expertise").pay().pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { .. }),
        "{:?}",
        s.kind()
    );
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(s.name(*card)),
            _ => None,
        })
        .collect()
}

// CR 608.2g: a spell cast while another resolves is cast "by following the steps in rules
// 601.2a–i" — so CR 601.3's prohibitions apply to it ("you can't cast creature spells"); and
// nobody has priority during a resolution, so no player "could cast a sorcery" then (CR
// 307.5): "can cast spells only any time they could cast a sorcery" forbids every such cast.
#[test]
fn cr_608_2g_a_spell_cast_while_another_resolves_is_cast() {
    let mut free = offered_while_resolving(&[], &[]);
    free.sort();
    assert_eq!(free, ["Test Bear", "Test Slow Study"]);
    assert_eq!(
        offered_while_resolving(&["Test Steel Golem"], &[]),
        ["Test Slow Study"],
        "not the creature"
    );
    // (Asked only when something could be cast: here nothing.)
    let golem = rule(
        "Test Steel Golem",
        "Artifact Creature Golem",
        "Mode$ CantBeCast | ValidCard$ Creature | Caster$ You | Description$ Text.",
    );
    let raveler = rule(
        "Test Raveler",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | OnlySorcerySpeed$ True | Description$ Text.",
    );
    let cards = [EXPERTISE.to_string(), golem, raveler, bear(), sorcery()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 76);
    sc.card(P1, Zone::Battlefield, "Test Raveler");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Expertise", "Test Bear", "Test Slow Study"],
    );
    // P0's own main phase: Test Expertise may be cast (a sorcery could be), but as it
    // resolves nothing is offered.
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Expertise").pay().pass_all();
    assert!(
        !matches!(s.kind(), ChoiceKind::PlayNow { .. }),
        "nothing may be cast while it resolves"
    );
    assert!(s.find(P0, Zone::Hand, "Test Bear").is_some());
    assert!(s.find(P0, Zone::Hand, "Test Slow Study").is_some());
}

const COUNTER: &str = "Name:Test Denial\nManaCost:U\nTypes:Instant\n\
    A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | Destination$ Graveyard | SpellDescription$ Counter target spell.\n\
    Oracle:Counter target spell.";

// CR 601.3, 608.2i (look-backs use the actions as they were), and the parallel of 305.2a
// (written down in the notes): "each player can't cast more than one spell each turn"
// counts the spells cast this turn — also the one cast before the permanent arrived, and a
// countered one; a copy is not cast (CR 707.10) and doesn't count. "More than one
// noncreature spell" leaves creature spells alone.
#[test]
fn cr_601_3_more_than_one_spell_each_turn() {
    let archon = card(
        "Test Archon",
        "U",
        "Creature Archon",
        "PT:1/1\nK:Flash\nS:Mode$ CantBeCast | ValidCard$ Card | Caster$ Player | NumLimitEachTurn$ 1 | Description$ Text.",
        "Flash\\nEach player can't cast more than one spell each turn.",
    );
    let silence = rule(
        "Test Hush",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card.nonCreature | Caster$ Player | NumLimitEachTurn$ 1 | Description$ Text.",
    );
    let cards = [archon, silence, instant(), bear(), COUNTER.to_string()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    // P0 casts an instant; in response P1 flashes in the Archon. Both cast one this turn.
    let mut sc = scenario(2, &cards, 77);
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Forest"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Quick Study", "Test Quick Study", "Test Bear"],
    );
    sc.cards(P1, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P1, Zone::Hand, &["Test Archon", "Test Quick Study"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Quick Study").pay().pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Archon").pay().pass_all();
    assert!(s.find(P1, Zone::Battlefield, "Test Archon").is_some());
    assert_eq!(s.who(), P0);
    assert!(!named_cast(&s, "Test Quick Study") && !named_cast(&s, "Test Bear"));
    s.pass();
    assert_eq!(s.who(), P1);
    assert!(!named_cast(&s, "Test Quick Study"), "P1 cast the Archon");
    s.pass();
    // The next turn starts the count again.
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(named_cast(&s, "Test Quick Study"));

    // A countered spell was cast.
    let mut sc = scenario(2, &cards, 77);
    sc.card(P1, Zone::Battlefield, "Test Archon");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Quick Study", "Test Quick Study"]);
    sc.cards(P1, Zone::Battlefield, &["Island"]);
    sc.cards(P1, Zone::Hand, &["Test Denial"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Quick Study").pay().pass();
    s.cast("Test Denial")
        .target("Test Quick Study")
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.who(), P0);
    assert!(
        !named_cast(&s, "Test Quick Study"),
        "the countered one counts"
    );

    // "More than one noncreature spell": the creature is still fine.
    let mut sc = scenario(2, &cards, 77);
    sc.card(P1, Zone::Battlefield, "Test Hush");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Forest"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Quick Study", "Test Quick Study", "Test Bear"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(named_cast(&s, "Test Quick Study"));
    s.cast("Test Quick Study").pay().pass_all();
    assert!(!named_cast(&s, "Test Quick Study"));
    assert!(named_cast(&s, "Test Bear"));
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Archon"),
        "Flash / Each player can't cast more than one spell each turn."
    );
    assert_eq!(
        text(cat, "Test Hush"),
        "Each player can't cast more than one noncreature spell each turn."
    );
}

// CR 707.10: "a copy of a spell isn't cast" — a spell copied by a trigger isn't counted by
// "can't cast more than two spells each turn".
#[test]
fn cr_707_10_a_copy_is_not_counted() {
    let limit = rule(
        "Test Two Rule",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Caster$ Player | NumLimitEachTurn$ 2 | Description$ Text.",
    );
    let echo = card(
        "Test Echo Mage",
        "U",
        "Creature Human Wizard",
        "PT:1/1\nT:Mode$ SpellCast | ValidCard$ Instant | ValidActivatingPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigCopy | TriggerDescription$ Text.\n\
         SVar:TrigCopy:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility",
        "Whenever you cast an instant spell, copy that spell.",
    );
    let cards = [limit, echo, instant()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 78);
    sc.card(P0, Zone::Battlefield, "Test Two Rule");
    sc.card(P0, Zone::Battlefield, "Test Echo Mage");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Quick Study"; 3]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Quick Study").pay();
    drive_until(&mut s, |s| s.st.stack.is_empty() && s.who() == P0);
    // Two Test Quick Study left, and two cards drawn: the spell and its copy.
    assert_eq!(s.st.zones.hands[0].len(), 4, "copied");
    assert!(named_cast(&s, "Test Quick Study"), "one cast, one copy");
    s.cast("Test Quick Study").pay();
    drive_until(&mut s, |s| s.st.stack.is_empty() && s.who() == P0);
    assert!(!named_cast(&s, "Test Quick Study"), "two cast");
}

// CR 602.5, 605.1a, 605.3a: a mana ability of an artifact under "activated abilities of
// artifacts can't be activated" can't be activated — with priority or during a payment — so
// the payment planner doesn't count it, and a spell only that mana could pay for isn't
// offered (it would dead-end). A land's intrinsic ability (CR 305.6) of an artifact land is
// one too. "… unless they're mana abilities" leaves the mana abilities and stops the rest.
#[test]
fn cr_602_5_a_forbidden_mana_ability_pays_for_nothing() {
    let ouphe = rule(
        "Test Ouphe",
        "Creature Ouphe",
        "Mode$ CantBeActivated | Activator$ Player | AffectedZone$ Battlefield | ValidCard$ Artifact | ValidSA$ Activated | Description$ Text.",
    );
    let matrix = rule(
        "Test Matrix",
        "Artifact",
        "Mode$ CantBeActivated | ValidCard$ Artifact,Creature | ValidSA$ Activated.!ManaAbility | AffectedZone$ Battlefield | Description$ Text.",
    );
    let vault = card("Test Tree Vault", "no cost", "Artifact Land Forest", "", "");
    let two = card(
        "Test Two Drop",
        "2",
        "Artifact",
        "A:AB$ Draw | Cost$ T | NumCards$ 1 | SpellDescription$ Draw a card.",
        "{T}: Draw a card.",
    );
    let cards = [ouphe, matrix, vault, two, mind_stone()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let build = |rule: Option<&str>| {
        let mut sc = scenario(2, &cards, 79);
        if let Some(r) = rule {
            sc.card(P1, Zone::Battlefield, r);
        }
        let stone = sc.card(P0, Zone::Battlefield, "Test Mind Stone");
        let vault = sc.card(P0, Zone::Battlefield, "Test Tree Vault");
        sc.card(P0, Zone::Hand, "Test Two Drop");
        sc.turn(P0, Step::PrecombatMain);
        (Script::new(sc.build()), stone, vault)
    };
    let (s, stone, vault) = build(None);
    assert!(can_tap(&s, stone) && can_tap(&s, vault));
    assert!(
        named_cast(&s, "Test Two Drop"),
        "two mana from two artifacts"
    );
    assert!(can_activate(&s, stone));
    let (s, stone, vault) = build(Some("Test Ouphe"));
    assert!(!can_tap(&s, stone), "the rock's mana ability");
    assert!(
        !can_tap(&s, vault),
        "the artifact land's intrinsic mana ability"
    );
    assert!(!named_cast(&s, "Test Two Drop"), "no mana to pay with");
    assert!(!can_activate(&s, stone));
    let (s, stone, vault) = build(Some("Test Matrix"));
    assert!(
        can_tap(&s, stone) && can_tap(&s, vault),
        "mana abilities are fine"
    );
    assert!(named_cast(&s, "Test Two Drop"));
    assert!(!can_activate(&s, stone), "the rest can't be activated");
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Ouphe"),
        "Activated abilities of artifacts can't be activated."
    );
    assert_eq!(
        text(cat, "Test Matrix"),
        "Activated abilities of artifacts or creatures can't be activated unless they're mana \
         abilities."
    );
}

// CR 602.5 with 113.6 / 702.29a: an ability that works from a hand or a graveyard is
// stopped only where the rule reaches: "activated abilities of cards in graveyards" stops a
// graveyard ability, not cycling from the hand; "your opponents can't activate loyalty
// abilities" (CR 606.3) stops a planeswalker's loyalty abilities, not its other ones.
#[test]
fn cr_602_5_where_the_rule_reaches() {
    let ashes = rule(
        "Test Ashes",
        "Enchantment",
        "Mode$ CantBeActivated | ValidCard$ Card | AffectedZone$ Graveyard | Description$ Text.",
    );
    let quiet = rule(
        "Test Quiet Walker",
        "Enchantment",
        "Mode$ CantBeActivated | Activator$ Opponent | ValidCard$ Planeswalker | ValidSA$ Activated.Loyalty | Description$ Text.",
    );
    let cycler = card(
        "Test Dune Beast",
        "5 R",
        "Creature Beast",
        "PT:4/4\nK:Cycling:1",
        "Cycling {1}",
    );
    let ghoul = card(
        "Test Grave Ghoul",
        "B",
        "Creature Zombie",
        "PT:1/1\nA:AB$ GainLife | Cost$ 1 ExileFromGrave<1/CARDNAME> | ActivationZone$ Graveyard | LifeAmount$ 3 | SpellDescription$ Text.",
        "{1}, Exile this card from your graveyard: You gain 3 life.",
    );
    let walker = "Name:Test Sage Walker\nManaCost:2 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
        A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ You gain 2 life.\n\
        A:AB$ Draw | Cost$ 3 | NumCards$ 1 | SpellDescription$ Draw a card.\n\
        Oracle:[+1]: You gain 2 life.\\n{3}: Draw a card.";
    let cards = [ashes, quiet, cycler, ghoul, walker.to_string()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let build = |rule: Option<(PlayerId, &str)>| {
        let mut sc = scenario(2, &cards, 80);
        if let Some((p, r)) = rule {
            sc.card(p, Zone::Battlefield, r);
        }
        sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp", "Swamp"]);
        let beast = sc.card(P0, Zone::Hand, "Test Dune Beast");
        let ghoul = sc.card(P0, Zone::Graveyard, "Test Grave Ghoul");
        let walker = sc.card(P0, Zone::Battlefield, "Test Sage Walker");
        sc.turn(P0, Step::PrecombatMain);
        let mut st = sc.build();
        st.objects
            .get_mut(&walker)
            .unwrap()
            .counters
            .insert(card_model::CounterKind::LOYALTY, 3);
        (Script::new(st), beast, ghoul, walker)
    };
    let loyalty = |s: &Script, walker: ObjectId| {
        s.options()
            .iter()
            .filter(
                |o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == walker),
            )
            .count()
    };
    let (s, beast, ghoul, walker) = build(None);
    assert!(can_activate(&s, beast) && can_activate(&s, ghoul));
    assert_eq!(loyalty(&s, walker), 2);
    let (s, beast, ghoul, walker) = build(Some((P1, "Test Ashes")));
    assert!(can_activate(&s, beast), "cycling from the hand");
    assert!(!can_activate(&s, ghoul), "not from the graveyard");
    assert_eq!(loyalty(&s, walker), 2);
    let (s, beast, ghoul, walker) = build(Some((P1, "Test Quiet Walker")));
    assert!(can_activate(&s, beast) && can_activate(&s, ghoul));
    assert_eq!(loyalty(&s, walker), 1, "only the {{3}} ability");
    // Its controller isn't an opponent.
    let (s, _, _, walker) = build(Some((P0, "Test Quiet Walker")));
    assert_eq!(loyalty(&s, walker), 2);
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Ashes"),
        "Activated abilities of cards in graveyards can't be activated."
    );
    assert_eq!(
        text(cat, "Test Quiet Walker"),
        "Your opponents can't activate loyalty abilities of planeswalkers."
    );
}

// CR 602.5, 508.1c, 509.1b: "Enchanted creature can't attack or block, and its activated
// abilities can't be activated" — one Forge line of three modes; the mana ability of the
// enchanted creature included (CR 605.3).
#[test]
fn cr_602_5_its_activated_abilities_cant_be_activated() {
    let arrest = "Name:Test Arrest\nManaCost:2 W\nTypes:Enchantment Aura\n\
        K:Enchant:Creature\n\
        S:Mode$ CantAttack,CantBlock,CantBeActivated | ValidCard$ Creature.EnchantedBy | Description$ Text.\n\
        Oracle:Enchant creature\\nEnchanted creature can't attack or block, and its activated abilities can't be activated.";
    let cards = [arrest.to_string(), mana_elf()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 81);
    let elf = sc.card(P0, Zone::Battlefield, "Test Mana Elf");
    let other = sc.card(P0, Zone::Battlefield, "Test Mana Elf");
    let aura = sc.card(P1, Zone::Battlefield, "Test Arrest");
    sc.attach(aura, elf);
    sc.turn(P0, Step::PrecombatMain);
    let s = Script::new(sc.build());
    assert!(!can_tap(&s, elf), "the enchanted one");
    assert!(can_tap(&s, other));
    assert_eq!(
        text(&s.st.catalog, "Test Arrest"),
        "Enchant creature / Enchanted creature can't attack. / Enchanted creature can't \
         block. / Activated abilities of enchanted creature can't be activated."
    );
    // (Its combat rules are the ordinary ones.)
    let def = s.st.catalog.get(s.st.catalog.find("Test Arrest").unwrap());
    assert_eq!(
        def.abilities
            .iter()
            .filter(|a| matches!(a, card_model::AbilityDef::CombatRule { .. }))
            .count(),
        2
    );
}

// CR 611.2a, 514.2 (a resolved effect lasts as long as it says), CR 601.3 and 602.5:
// "Your opponents can't cast spells this turn"; "tap target permanent; its activated
// abilities can't be activated this turn"; "you may cast spells this turn as though they
// had flash" — each over at the cleanup step. Every seat sees the lasting effects in its
// view.
#[test]
fn cr_611_2a_for_a_while() {
    let silence = card(
        "Test Silencing",
        "W",
        "Instant",
        "A:SP$ Effect | StaticAbilities$ STCantBeCast | SpellDescription$ Text.\n\
         SVar:STCantBeCast:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | Description$ Text.",
        "Your opponents can't cast spells this turn.",
    );
    let coil = card(
        "Test Coil",
        "U",
        "Instant",
        "A:SP$ Tap | ValidTgts$ Permanent | SubAbility$ DBEffect | SpellDescription$ Text.\n\
         SVar:DBEffect:DB$ Effect | RememberObjects$ ParentTarget | StaticAbilities$ DBCant | ForgetOnMoved$ Battlefield\n\
         SVar:DBCant:Mode$ CantBeActivated | ValidCard$ Card.IsRemembered | Description$ Text.",
        "Tap target permanent. Its activated abilities can't be activated this turn.",
    );
    let refuge = card(
        "Test Refuge",
        "U",
        "Instant",
        "A:SP$ Effect | StaticAbilities$ QuickSpell | SpellDescription$ Text.\n\
         SVar:QuickSpell:Mode$ CastWithFlash | ValidCard$ Card | ValidSA$ Spell | Caster$ You | Description$ Text.",
        "You may cast spells this turn as though they had flash.",
    );
    let cards = [silence, coil, refuge, instant(), sorcery(), mind_stone()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 82);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Plains", "Island", "Island", "Island"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &[
            "Test Silencing",
            "Test Coil",
            "Test Refuge",
            "Test Slow Study",
        ],
    );
    let stone = sc.card(P1, Zone::Battlefield, "Test Mind Stone");
    sc.cards(P1, Zone::Battlefield, &["Island"]);
    sc.card(P1, Zone::Hand, "Test Quick Study");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Silencing").pay().pass_all();
    s.cast("Test Coil").target_object(stone).pay().pass_all();
    s.cast("Test Refuge").pay().pass_all();
    assert_eq!(s.st.lasting.len(), 3);
    // Every seat's view shows them.
    for p in [P0, P1] {
        assert_eq!(player_view(&s.st, p).lasting.len(), 3);
    }
    // The sorcery at instant speed: in the beginning of combat step.
    until_step_of(&mut s, P0, Step::BeginningOfCombat);
    assert!(named_cast(&s, "Test Slow Study"), "as though it had flash");
    s.pass();
    assert_eq!(s.who(), P1);
    assert!(
        !named_cast(&s, "Test Quick Study"),
        "they can't cast spells"
    );
    // The stone is untapped by nothing, but its abilities are forbidden anyway.
    assert!(!can_activate(&s, stone) && !can_tap(&s, stone));
    s.pass();
    // P1's turn: all over.
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(s.st.lasting.is_empty(), "ended at the cleanup step");
    assert!(named_cast(&s, "Test Quick Study"));
    assert!(can_tap(&s, stone));
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Silencing"),
        "Your opponents can't cast spells this turn."
    );
    assert_eq!(
        text(cat, "Test Coil"),
        "Tap target permanent. Then activated abilities of that permanent can't be activated \
         this turn."
    );
    assert_eq!(
        text(cat, "Test Refuge"),
        "You may cast spells as though they had flash this turn."
    );
}

// What isn't built stays a named blocker (CLAUDE.md invariant 15).
#[test]
fn shapes_left_blocked() {
    let blocked = |line: &str| forge_test_blockers(&rule("Test Blocked", "Enchantment", line));
    let has = |v: Vec<String>, b: &str| {
        assert!(v.iter().any(|x| x == b), "{b} not in {v:?}");
    };
    // CR 601.3a. The standalone upper bound is supported. A combined filter still needs proposal support.
    has(
        blocked(
            "Mode$ CantBeCast | ValidCard$ Card.Creature+cmcLE3 | Caster$ Opponent | Description$ Text.",
        ),
        "static:CantBeCast by mana value (CR 601.3a)",
    );
    // "This spell can't be cast unless …": about the card itself.
    has(
        blocked("Mode$ CantBeCast | ValidCard$ Card.Self | EffectZone$ All | Description$ Text."),
        "static:CantBeCast of this card",
    );
    // D-1674. A partial combat range still needs its own condition.
    has(
        blocked(
            "Mode$ CantBeCast | ValidCard$ Card | Phases$ BeginCombat->DeclareBlockers | Description$ Text.",
        ),
        "param:static CantBeCast.Phases",
    );
    // D-2017. The inverse nonactive-player restriction is
    // supported. Blocking the active player is a different rule.
    has(
        blocked("Mode$ CantBeCast | ValidCard$ Card | Caster$ Player.Active | Description$ Text."),
        "Caster:Player.Active",
    );
    // D-525 and D-1177 allow the source and a granted emblem.
    // A permanent applying to all planeswalkers remains unsupported.
    has(
        blocked(
            "Mode$ CastWithFlash | ValidCard$ Planeswalker.YouCtrl | ValidSA$ Activated.Loyalty | Caster$ You | Description$ Text.",
        ),
        "static:loyalty source",
    );
    has(
        blocked(
            "Mode$ CastWithFlash | ValidCard$ Card.Self | ValidSA$ Activated.Loyalty | Caster$ Opponent | Description$ Text.",
        ),
        "static:loyalty timing",
    );
    // "Activated abilities of artifacts" in every zone (Forge's default).
    has(
        blocked("Mode$ CantBeActivated | ValidCard$ Artifact | Description$ Text."),
        "static:CantBeActivated of cards in every zone",
    );
    has(
        blocked(
            "Mode$ CantBeActivated | ValidCard$ Card | ValidSA$ Activated.Cycling | Description$ Text.",
        ),
        "static:CantBeActivated abilities Activated.Cycling",
    );
    // D-1788. There is no linked choice of a name as this enters.
    has(
        blocked("Mode$ CantBeActivated | ValidCard$ Card.NamedCard | Description$ Text."),
        "invalid:an entry card name needs a printed linked restriction or tax",
    );
}

/// "Until your next turn, your opponents can't cast spells." and "Until your next turn, you
/// may cast sorcery spells as though they had flash." (Forge: `Duration$ UntilYourNextTurn`.)
fn until_your_next_turn() -> [String; 2] {
    [
        card(
            "Test Long Hush",
            "W",
            "Instant",
            "A:SP$ Effect | StaticAbilities$ STCantBeCast | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
             SVar:STCantBeCast:Mode$ CantBeCast | ValidCard$ Card | Caster$ Opponent | Description$ Text.",
            "Until your next turn, your opponents can't cast spells.",
        ),
        card(
            "Test Time Bend",
            "U",
            "Instant",
            "A:SP$ Effect | StaticAbilities$ STPlay | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
             SVar:STPlay:Mode$ CastWithFlash | ValidCard$ Sorcery | ValidSA$ Spell | Caster$ You | Description$ Text.",
            "Until your next turn, you may cast sorcery spells as though they had flash.",
        ),
    ]
}

// CR 611.2a and 500.4 ("As a step or phase begins, if there are effects that last until
// that step or phase, those effects expire"): "until your next turn" lasts through this
// turn's cleanup and every other player's turn, and ends as its controller's next turn
// begins. Three players.
#[test]
fn cr_500_4_until_your_next_turn() {
    let [hush, bend] = until_your_next_turn();
    let cards = [hush, bend, instant(), sorcery()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(3, &cards, 83);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Island", "Island"]);
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Long Hush", "Test Time Bend", "Test Slow Study"],
    );
    for p in [P1, P2] {
        sc.card(p, Zone::Battlefield, "Island");
        sc.card(p, Zone::Hand, "Test Quick Study");
    }
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Long Hush").pay().pass_all();
    s.cast("Test Time Bend").pay().pass_all();
    let views = player_view(&s.st, P1).lasting;
    assert!(
        views.len() == 2
            && views
                .iter()
                .all(|l| l.until_your_turn_begins && !l.until_end_of_turn)
    );
    for p in [P1, P2] {
        until_step_of(&mut s, p, Step::Upkeep);
        assert!(!named_cast(&s, "Test Quick Study"), "{p:?} still can't");
        // P0 may cast the sorcery in their turn.
        while s.who() != P0 {
            s.pass();
        }
        assert!(named_cast(&s, "Test Slow Study"), "as though it had flash");
        s.pass();
    }
    until_step_of(&mut s, P0, Step::Upkeep);
    assert!(s.st.lasting.is_empty(), "ended as P0's turn began");
    assert!(
        !named_cast(&s, "Test Slow Study"),
        "the upkeep: sorcery timing again"
    );
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(named_cast(&s, "Test Quick Study"));
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Long Hush"),
        "Until your next turn, your opponents can't cast spells."
    );
    assert_eq!(
        text(cat, "Test Time Bend"),
        "Until your next turn, you may cast sorcery spells as though they had flash."
    );
}

// CR 800.4m: "When a player leaves the game, any continuous effects with durations that last
// until that player's next turn … will last until that turn would have begun. They neither
// expire immediately nor last indefinitely." P0 leaves in P1's turn: the effect holds in
// P2's turn and ends as P1's next turn begins (P0's would have come between).
#[test]
fn cr_800_4m_until_the_turn_would_have_begun() {
    let [hush, bend] = until_your_next_turn();
    let cards = [hush, bend, instant()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(3, &cards, 84);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    sc.cards(P0, Zone::Hand, &["Test Long Hush"]);
    for p in [P1, P2] {
        sc.card(p, Zone::Battlefield, "Island");
        sc.card(p, Zone::Hand, "Test Quick Study");
    }
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Long Hush").pay().pass_all();
    until_step_of(&mut s, P1, Step::Upkeep);
    // P0 loses (CR 704.5a) at the next state check.
    s.st.players[0].life = 0;
    s.pass();
    assert!(s.st.player(P0).has_lost);
    assert_eq!(s.st.lasting.len(), 1, "it doesn't end as they leave");
    until_step_of(&mut s, P2, Step::Upkeep);
    assert!(!named_cast(&s, "Test Quick Study"), "P2 still can't");
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(s.st.lasting.is_empty(), "P0's turn would have begun");
    assert!(named_cast(&s, "Test Quick Study"));
}

// CR 601.3 with 702.34a: "players can't cast spells from graveyards" (Forge `Origin$
// Graveyard`) stops flashback and leaves the hand alone; `Origin$ Hand` the other way round.
#[test]
fn cr_601_3_cant_cast_spells_from_a_zone() {
    let looting = "Name:Test Looting\nManaCost:R\nTypes:Sorcery\n\
        K:Flashback:R\n\
        A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.\n\
        Oracle:Draw a card.\\nFlashback {R}";
    let graves = rule(
        "Test Grave Lock",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Origin$ Graveyard | Description$ Text.",
    );
    let hands = rule(
        "Test Hand Lock",
        "Enchantment",
        "Mode$ CantBeCast | ValidCard$ Card | Origin$ Hand | Description$ Text.",
    );
    let cards = [looting.to_string(), graves, hands, bear()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let build = |lock: &str| {
        let mut sc = scenario(2, &cards, 85);
        sc.card(P1, Zone::Battlefield, lock);
        sc.cards(P0, Zone::Battlefield, &["Mountain", "Forest"]);
        sc.card(P0, Zone::Graveyard, "Test Looting");
        sc.card(P0, Zone::Hand, "Test Bear");
        sc.turn(P0, Step::PrecombatMain);
        Script::new(sc.build())
    };
    let s = build("Test Grave Lock");
    assert!(!named_cast(&s, "Test Looting") && named_cast(&s, "Test Bear"));
    let s = build("Test Hand Lock");
    assert!(named_cast(&s, "Test Looting") && !named_cast(&s, "Test Bear"));
    let cat = &s.st.catalog;
    assert_eq!(
        text(cat, "Test Grave Lock"),
        "Players can't cast spells from graveyards."
    );
    assert_eq!(
        text(cat, "Test Hand Lock"),
        "Players can't cast spells from hands."
    );
}

// CR 602.5, 508.1c, 611.2a: one Forge line of three modes carried by an effect — "target
// creature can't attack or block this turn, and its activated abilities can't be activated
// this turn" — is all three rules about that creature; and "this creature's activated
// abilities can't be activated" (`ValidCard$ Card.Self`) is about its source only.
#[test]
fn cr_602_5_three_rules_for_a_while_and_about_itself() {
    let detain = card(
        "Test Detain",
        "W",
        "Instant",
        "A:SP$ Effect | ValidTgts$ Creature | RememberObjects$ Targeted | ForgetOnMoved$ Battlefield | StaticAbilities$ DBCant | SpellDescription$ Text.\n\
         SVar:DBCant:Mode$ CantAttack,CantBlock,CantBeActivated | ValidCard$ Card.IsRemembered | Description$ Text.",
        "Until end of turn, target creature can't attack or block, and its activated abilities can't be activated.",
    );
    let sulky = card(
        "Test Sulky Elf",
        "G",
        "Creature Elf",
        "PT:1/1\nA:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Add {G}.\n\
         S:Mode$ CantBeActivated | ValidCard$ Card.Self | Description$ Text.",
        "{T}: Add {G}.\\nThis creature's activated abilities can't be activated.",
    );
    let cards = [detain, sulky, mana_elf()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 86);
    let sulky = sc.card(P0, Zone::Battlefield, "Test Sulky Elf");
    let elf = sc.card(P0, Zone::Battlefield, "Test Mana Elf");
    let other = sc.card(P0, Zone::Battlefield, "Test Mana Elf");
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P0, Zone::Hand, "Test Detain");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert!(!can_tap(&s, sulky), "its own ability");
    assert!(can_tap(&s, elf) && can_tap(&s, other));
    s.cast("Test Detain")
        .target_object(elf)
        .tap("Plains", card_model::ManaType::White)
        .pass_all();
    assert!(!can_tap(&s, elf), "the target's");
    assert!(can_tap(&s, other));
    let def = s.st.catalog.get(s.st.catalog.find("Test Detain").unwrap());
    assert_eq!(def.granted.len(), 3, "three rules: {:?}", def.granted);
    // It can't attack this turn; the other one can.
    until_step_of(&mut s, P0, Step::BeginningOfCombat);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers, "{:?}", s.kind());
    let attacks = |s: &Script, c: ObjectId| {
        s.has(|_, o| matches!(o, OptionDesc::Attack { attacker, .. } if *attacker == c))
    };
    assert!(!attacks(&s, elf));
    assert!(attacks(&s, other) || attacks(&s, sulky));
    assert_eq!(
        text(&s.st.catalog, "Test Sulky Elf"),
        "{T}: Add {G}. / Activated abilities of this creature can't be activated."
    );
}

const FADE: &str = "Name:Test Fade\nManaCost:U\nTypes:Instant\n\
    A:SP$ Phases | ValidTgts$ Creature | TgtPrompt$ Text | SpellDescription$ Text.\n\
    Oracle:Target creature phases out.";

// CR 702.26b (D-108: "treated as though it doesn't exist"): a phased-out permanent's rules
// about casting and activating don't hold — "your opponents can't cast sorcery spells",
// "activated abilities of artifacts can't be activated", "you may cast sorcery spells as
// though they had flash" — and hold again when it phases in (CR 702.26c, its controller's
// untap step). A lasting "until your next turn" its ability made (CR 611.2a) is not on it
// and doesn't care.
#[test]
fn cr_702_26b_a_phased_out_permanents_rules_dont_hold() {
    let gag = card(
        "Test Gag Bear",
        "G",
        "Creature Bear",
        "PT:2/2\n\
         S:Mode$ CantBeCast | ValidCard$ Sorcery | Caster$ Opponent | Description$ Text.\n\
         S:Mode$ CantBeActivated | ValidCard$ Artifact | AffectedZone$ Battlefield | Description$ Text.\n\
         S:Mode$ CastWithFlash | ValidCard$ Sorcery | ValidSA$ Spell | Caster$ You | Description$ Text.",
        "Your opponents can't cast sorcery spells.\\nActivated abilities of artifacts can't be activated.\\nYou may cast sorcery spells as though they had flash.",
    );
    let mage = card(
        "Test Hush Mage",
        "U",
        "Creature Human Wizard",
        "PT:1/1\nA:AB$ Effect | Cost$ T | StaticAbilities$ STHush | Duration$ UntilYourNextTurn | SpellDescription$ Text.\n\
         SVar:STHush:Mode$ CantBeCast | ValidCard$ Instant | Caster$ Opponent | Description$ Text.",
        "{T}: Until your next turn, your opponents can't cast instant spells.",
    );
    let cards = [
        gag,
        mage,
        FADE.to_string(),
        instant(),
        sorcery(),
        mind_stone(),
    ];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 87);
    let bear = sc.card(P1, Zone::Battlefield, "Test Gag Bear");
    let mage = sc.card(P1, Zone::Battlefield, "Test Hush Mage");
    sc.cards(P1, Zone::Battlefield, &["Island", "Island", "Island"]);
    sc.cards(
        P1,
        Zone::Hand,
        &["Test Fade", "Test Fade", "Test Slow Study"],
    );
    let stone = sc.card(P0, Zone::Battlefield, "Test Mind Stone");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Slow Study", "Test Quick Study"]);
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    // While both are there: P0 can't tap the Stone.
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(!can_tap(&s, stone));
    s.pass();
    s.pick(
        "the Mage's ability",
        |_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == mage),
    );
    s.pass_all();
    s.cast("Test Fade").target_object(bear).pay().pass_all();
    s.cast("Test Fade").target_object(mage).pay().pass_all();
    assert!(s.st.zones.phased_out.contains(&bear) && s.st.zones.phased_out.contains(&mage));
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(can_tap(&s, stone), "the artifact rule doesn't hold");
    assert!(can_activate(&s, stone));
    assert!(
        !named_cast(&s, "Test Quick Study"),
        "the lasting effect holds with its source phased out"
    );
    // P0's turn: the sorcery may be cast; P1 may no longer cast one at instant speed.
    until_step_of(&mut s, P0, Step::PrecombatMain);
    assert!(named_cast(&s, "Test Slow Study"));
    s.pass();
    assert_eq!(s.who(), P1);
    assert!(!named_cast(&s, "Test Slow Study"), "no flash permission");
    // P1's turn: both phase in; the rules hold again, the lasting effect is over.
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(s.st.zones.battlefield.contains(&bear));
    assert!(
        named_cast(&s, "Test Slow Study"),
        "flash again, in the upkeep"
    );
    s.pass();
    assert_eq!(s.who(), P0);
    assert!(!can_tap(&s, stone), "the artifact rule holds again");
    assert!(
        named_cast(&s, "Test Quick Study"),
        "until P1's next turn: over"
    );
}

// CR 702.26b with 602.5 and 605.3a: a phased-out permanent's mana ability is no way to pay
// (the payment planner and `forbids_activation` look only at what is on the battlefield).
#[test]
fn cr_702_26b_a_phased_out_mana_source_pays_for_nothing() {
    let golem = card(
        "Test Mana Golem",
        "2",
        "Artifact Creature Golem",
        "PT:1/1\nA:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Add {C}.",
        "{T}: Add {C}.",
    );
    let two = card(
        "Test Two Spell",
        "1 U",
        "Instant",
        "A:SP$ Draw | NumCards$ 1 | SpellDescription$ Draw a card.",
        "Draw a card.",
    );
    let cards = [golem, two, FADE.to_string()];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 88);
    let golem = sc.card(P0, Zone::Battlefield, "Test Mana Golem");
    sc.cards(P0, Zone::Battlefield, &["Island", "Island"]);
    sc.cards(P0, Zone::Hand, &["Test Fade", "Test Two Spell"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Fade")
        .target_object(golem)
        .tap("Island", card_model::ManaType::Blue)
        .pass_all();
    assert!(s.st.zones.phased_out.contains(&golem));
    assert!(!can_tap(&s, golem));
    assert!(!named_cast(&s, "Test Two Spell"), "one Island and no Golem");
}

// D-108 + D-109: "you gain protection from everything until your next turn" (Forge `Pump |
// Defined$ You | Duration$ UntilYourNextTurn | KW$ Protection from everything`): a lasting
// rule about the player (CR 702.16b: no spell of an opponent may target them) through the
// other players' turns, ended as their next turn begins (CR 500.4).
#[test]
fn cr_702_16b_protection_until_your_next_turn() {
    let ring = card(
        "Test Ring Ward",
        "W",
        "Instant",
        "A:SP$ Pump | Defined$ You | Duration$ UntilYourNextTurn | KW$ Protection from everything | SpellDescription$ Text.",
        "You gain protection from everything until your next turn.",
    );
    let bolt = card(
        "Test Bolt",
        "R",
        "Instant",
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 3 | SpellDescription$ Text.",
        "Test Bolt deals 3 damage to any target.",
    );
    let cards = [ring, bolt];
    let cards: Vec<&str> = cards.iter().map(String::as_str).collect();
    let mut sc = scenario(2, &cards, 89);
    sc.card(P0, Zone::Battlefield, "Plains");
    sc.card(P0, Zone::Hand, "Test Ring Ward");
    sc.cards(P1, Zone::Battlefield, &["Mountain", "Mountain"]);
    sc.cards(P1, Zone::Hand, &["Test Bolt", "Test Bolt"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Ring Ward").pay().pass_all();
    let targets = |s: &Script| -> Vec<engine_core::stack::Target> {
        s.options()
            .iter()
            .filter_map(|o| match o {
                OptionDesc::Target { target } => Some(*target),
                _ => None,
            })
            .collect()
    };
    let p0 = engine_core::stack::Target::Player(P0);
    until_step_of(&mut s, P1, Step::PrecombatMain);
    assert!(
        player_view(&s.st, P1).lasting[0].until_your_turn_begins,
        "a lasting effect until P0's next turn"
    );
    s.cast("Test Bolt");
    assert!(!targets(&s).contains(&p0), "protection from everything");
    s.target_player(P1).pay().pass_all();
    until_step_of(&mut s, P0, Step::Upkeep);
    assert!(s.st.lasting.is_empty(), "ended as P0's turn began");
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Bolt");
    assert!(targets(&s).contains(&p0));
    assert_eq!(
        text(&s.st.catalog, "Test Ring Ward"),
        "Until your next turn, you have protection from everything."
    );
}
// D-2017. The active player need not control the restricting source.
#[test]
fn only_the_player_taking_the_turn_may_cast_or_activate_as_specified() {
    use engine_core::players::{CastTime, may_begin_to_cast};
    for stop_abilities in [false, true] {
        let mut limits = String::from(
            "Mode$ CantBeCast | Caster$ Player.!Active | ValidCard$ Card | Description$ Text.",
        );
        if stop_abilities {
            limits.push_str(
                "\nS:Mode$ CantBeActivated | Activator$ Player.!Active | ValidCard$ Card",
            );
        }
        let law = rule("Test Quiet Vault", "Enchantment", &limits);
        let cycle = card("Test Vault Lens", "2", "Artifact", "K:Cycling:0", "Text.");
        let mut sc = scenario(3, &[&law, &cycle, &instant(), &mind_stone()], 2017);
        sc.turn(P0, Step::PrecombatMain);
        sc.card(P1, Zone::Battlefield, "Test Quiet Vault");
        let assets = [P0, P1, P2].map(|p| {
            [
                sc.card(p, Zone::Battlefield, "Island"),
                sc.card(p, Zone::Battlefield, "Test Mind Stone"),
                sc.card(p, Zone::Hand, "Test Vault Lens"),
                sc.card(p, Zone::Hand, "Test Quick Study"),
            ]
        });
        let mut s = Script::new(sc.build());
        let description = text(&s.st.catalog, "Test Quiet Vault");
        assert!(
            description.contains("cast spells only during their own turns"),
            "{description}"
        );
        assert_eq!(
            description.contains("activate abilities only"),
            stop_abilities
        );
        for (n, [island, stone, lens, spell]) in assets.iter().copied().enumerate() {
            let p = PlayerId(n as u8);
            assert_eq!(s.who(), p);
            assert_eq!(named_cast(&s, "Test Quick Study"), p == P0);
            assert_eq!(
                may_begin_to_cast(&s.st, p, spell, 0, CastTime::Resolving),
                p == P0
            );
            let activates = p == P0 || !stop_abilities;
            assert_eq!(can_tap(&s, island), activates);
            assert_eq!(can_tap(&s, stone), activates);
            assert_eq!(can_activate(&s, stone), activates);
            assert_eq!(can_activate(&s, lens), activates);
            s.pass();
        }
        until_step_of(&mut s, P2, Step::Upkeep);
        assert!(named_cast(&s, "Test Quick Study"));
        assert!(can_tap(&s, assets[2][0]));
        s.pass();
        assert!(!named_cast(&s, "Test Quick Study"));
        assert_eq!(can_tap(&s, assets[0][0]), !stop_abilities);
    }
}

#[test]
fn a_personal_restriction_leaves_other_nonactive_players_alone() {
    let law = rule(
        "Test Closed Ledger",
        "Artifact",
        "Mode$ CantBeCast | Caster$ You.!Active | Description$ Text.",
    );
    let mut sc = scenario(3, &[&law, &instant()], 2017);
    sc.turn(P0, Step::PrecombatMain);
    sc.card(P1, Zone::Battlefield, "Test Closed Ledger");
    for p in [P1, P2] {
        sc.card(p, Zone::Battlefield, "Island");
        sc.card(p, Zone::Hand, "Test Quick Study");
    }
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!named_cast(&s, "Test Quick Study"));
    s.pass();
    assert!(named_cast(&s, "Test Quick Study"));
    until_step_of(&mut s, P1, Step::Upkeep);
    assert!(named_cast(&s, "Test Quick Study"));
    for bad in [
        law.replace("You.!Active", "You.!Active | Origin$ Exile"),
        law.replace("You.!Active", "You.!Active | ValidCard$ Sorcery"),
        law.replace("You.!Active", "You.!Active | Condition$ PlayerTurn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2501. CR 303.4b, 602.5, 605. The host, not every member of
// the Aura's enchant filter, is subject to the restriction.
#[test]
fn an_aura_with_several_legal_host_types_stops_only_the_enchanted_one() {
    let aura = "Name:Test Bronze Lock\nManaCost:0\nTypes:Enchantment Aura\n\
        K:Enchant:Artifact,Creature,Planeswalker\n\
        S:Mode$ CantAttack,CantBlock,CantBeActivated | ValidCard$ Card.EnchantedBy | Description$ Text.\nOracle:Text.";
    let walker = "Name:Test Bronze Guide\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
        A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for (name, allow_mana) in [
        ("Test Bronze Guide", false),
        ("Test Mind Stone", false),
        ("Test Mind Stone", true),
    ] {
        let text_aura = if allow_mana {
            aura.replace(
                " | Description$",
                " | ValidSA$ Activated.!ManaAbility | Description$",
            )
        } else {
            aura.into()
        };
        let stone = mind_stone();
        let mut sc = scenario(2, &[&text_aura, walker, &stone], 2501);
        let host = sc.card(P0, Zone::Battlefield, name);
        if name == "Test Bronze Guide" {
            sc.counters(host, card_model::CounterKind::LOYALTY, 3);
        }
        let other = sc.card(P0, Zone::Battlefield, "Test Mind Stone");
        sc.card(P0, Zone::Battlefield, "Forest");
        sc.card(P0, Zone::Hand, "Test Bronze Lock");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        assert!(can_activate(&s, host), "{name}");
        s.cast("Test Bronze Lock")
            .target_object(host)
            .pay()
            .pass_all();
        assert!(!can_activate(&s, host));
        assert_eq!(can_tap(&s, host), allow_mana);
        assert!(can_tap(&s, other) && can_activate(&s, other));
        let line = text(&s.st.catalog, "Test Bronze Lock");
        assert!(
            line.contains("Enchanted permanent can't attack")
                && line.contains("of enchanted permanent"),
            "{line}"
        );
    }
    for bad in [
        aura.replace("Artifact,Creature,Planeswalker", "Player"),
        aura.replace("Artifact,Creature,Planeswalker", "Creature.inZoneGraveyard"),
        aura.replace("Card.EnchantedBy", "Creature.EnchantedBy"),
    ] {
        assert!(!harness::forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2395. An explicit all-zone timing rule and the underlying permission
// to cast a card have separate jobs (CR 601.3, 609.4, 702.8a).
#[test]
fn flash_from_every_casting_zone_still_needs_permission_and_expires_at_cleanup() {
    let land = card(
        "Test Fast Trail",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T | Produced$ C | SpellDescription$ Text.\n\
         A:AB$ Effect | Cost$ 2 T | StaticAbilities$ Rush | SpellDescription$ Text.\n\
         SVar:Rush:Mode$ CastWithFlash | ValidCard$ Creature | ValidSA$ Spell | Caster$ You | AffectedZone$ Exile,Graveyard,Hand,Library,Command | Description$ Text.",
        "Text.",
    );
    let captain = card(
        "Test Swift Captain",
        "G",
        "Legendary Creature Soldier",
        "PT:2/2",
        "",
    );
    let relic = card("Test Fallen Pilot", "G", "Creature Pilot", "PT:1/1", "");
    let mut sc = scenario(2, &[&land, &captain, &relic, &bear(), &sorcery()], 2395);
    sc.turn(P1, Step::Upkeep);
    sc.commander(P0, Zone::Command, "Test Swift Captain");
    sc.cards(
        P0,
        Zone::Battlefield,
        &[
            "Test Fast Trail",
            "Forest",
            "Forest",
            "Forest",
            "Forest",
            "Island",
        ],
    );
    sc.cards(P0, Zone::Hand, &["Test Bear", "Test Slow Study"]);
    sc.card(P0, Zone::Graveyard, "Test Fallen Pilot");
    sc.card(P0, Zone::Exile, "Test Fallen Pilot");
    sc.card(P1, Zone::Hand, "Test Bear");
    sc.card(P1, Zone::Battlefield, "Forest");
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!named_cast(&s, "Test Bear"));
    assert!(!named_cast(&s, "Test Swift Captain"));
    s.activate("Test Fast Trail").pay().pass_all();
    assert_eq!(s.who(), P1);
    assert!(!named_cast(&s, "Test Bear"));
    s.pass();
    assert!(named_cast(&s, "Test Bear"));
    assert!(!named_cast(&s, "Test Slow Study"));
    assert!(!named_cast(&s, "Test Fallen Pilot"));
    s.cast("Test Swift Captain").pay().pass_all();
    assert!(
        s.find(P0, Zone::Battlefield, "Test Swift Captain")
            .is_some()
    );
    until_step_of(&mut s, P0, Step::Upkeep);
    assert!(!named_cast(&s, "Test Bear"));
    for zones in [
        "Hand",
        "Exile,Graveyard,Hand,Library",
        "Exile,Graveyard,Hand,Library,Command,Foo",
    ] {
        let partial = land.replace("Exile,Graveyard,Hand,Library,Command", zones);
        assert!(
            forge_test_blockers(&partial)
                .iter()
                .any(|b| b.starts_with("static:CastWithFlash in "))
        );
    }
}
