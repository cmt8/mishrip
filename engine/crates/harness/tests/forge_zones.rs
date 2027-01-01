//! Continuous effects that reach cards outside the battlefield (decisions.md D-091).
//! Invented cards in Forge's script format, compiled the way real ones are and then played
//! through decisions; what each seat is told is read through `PlayerView` and `EventView`.
//! Rules text: docs/rules-notes/d091-zones.md.

use engine_core::client::{EventView, Seat};
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
};
use harness::forge_test_catalog;
use harness::script::Script;

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(cards, &[]), 31);
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn settle(s: &mut Script) {
    for _ in 0..5_000 {
        if s.next.is_none() || (s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority) {
            return;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..(*min).max(1)).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("did not settle");
}

fn lier() -> String {
    card(
        "Test Drowned Sage",
        "2 U",
        "Creature Human Wizard",
        "PT:1/1\nS:Mode$ Continuous | Affected$ Instant.YouOwn,Sorcery.YouOwn | AffectedZone$ Graveyard | AddKeyword$ Flashback | Description$ Text.",
        "Each instant and sorcery card in your graveyard has flashback. The flashback cost is equal to that card's mana cost.",
    )
}

fn jolt() -> String {
    card(
        "Test Jolt",
        "R",
        "Instant",
        "A:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.",
        "Test Jolt deals 2 damage to any target.",
    )
}

fn cast_with(s: &Script, card: engine_core::ids::ObjectId) -> bool {
    s.has(|_, o| matches!(o, OptionDesc::CastWith { card: c, .. } if *c == card))
}

// CR 702.34a (2026-11-06): flashback is "You may cast this card from your graveyard … by
// paying [cost] rather than paying its mana cost" and "If the flashback cost was paid, exile
// this card instead of putting it anywhere else any time it would leave the stack"; CR 702.1b
// / 701.24c example: a card that gained flashback and is cast with it is exiled. CR 611.3a–b:
// the static ability applies while its source is on the battlefield, to whatever it says now.
#[test]
fn flashback_given_to_cards_in_your_graveyard() {
    let mut sc = scenario(&[&lier(), &jolt()]);
    let sage = sc.card(P0, Zone::Battlefield, "Test Drowned Sage");
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    let bolt = sc.card(P0, Zone::Graveyard, "Test Jolt");
    let theirs = sc.card(P1, Zone::Graveyard, "Test Jolt");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    // Offered for my graveyard's card only, for its own mana cost.
    assert!(cast_with(&s, bolt));
    assert!(!cast_with(&s, theirs), "only cards you own");
    // Both seats see the given ability on the card in my graveyard (a public zone).
    for seat in [P0, P1] {
        let v = player_view(&s.st, seat);
        let g = v.players[0]
            .graveyard
            .iter()
            .find(|o| o.id == bolt)
            .unwrap();
        assert_eq!(g.granted.len(), 1, "{seat:?}");
    }
    s.pick(
        "flashback",
        |_, o| matches!(o, OptionDesc::CastWith { card, .. } if *card == bolt),
    );
    s.target_player(P1).pay();
    // On the stack it no longer has it (it's not in the graveyard, CR 400.7) ...
    let spell = s.st.stack.last().unwrap().id;
    assert!(chars(&s.st, spell).abilities.iter().all(|a| !a.granted));
    settle(&mut s);
    // ... and it is exiled all the same: the flashback cost was paid.
    assert!(s.find(P0, Zone::Exile, "Test Jolt").is_some());
    assert_eq!(s.st.player(P1).life, 38);
    assert_eq!(s.st.player(P0).life, 40);
    // The source leaves: the effect ends (CR 611.3b).
    let mut sc = scenario(&[&lier(), &jolt()]);
    sc.card(P0, Zone::Battlefield, "Test Drowned Sage");
    let bolt = sc.card(P0, Zone::Graveyard, "Test Jolt");
    sc.card(P0, Zone::Battlefield, "Mountain");
    let mut st = sc.build();
    let sage2 = st.zones.battlefield[0];
    engine_core::actions::move_object(
        &mut st,
        sage2,
        Zone::Graveyard,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    let s2 = Script::new(st);
    assert!(!cast_with(&s2, bolt));
    let _ = sage;
    // Nothing about it reaches the opponent's events but the public cast and move.
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(!seen.iter().any(|e| matches!(e, Event::MovedUnseen { .. })));
}

// CR 613.1, 611.3a: "creatures you control are artifacts in addition to their other types;
// the same is true for creature spells you control and creature cards you own that aren't on
// the battlefield": a creature card in a graveyard is an artifact card, which an ability
// that targets an artifact card there can target. CR 400.7: in the hand it is one too, on
// the stack a spell that is one, on the battlefield a permanent that is one.
#[test]
fn a_type_given_everywhere() {
    let fusion = card(
        "Test Fusion",
        "2 U",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ Artifact | Description$ Text.",
        "Creatures you control are artifacts in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
    );
    let raise = card(
        "Test Scrap Raise",
        "U",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Artifact.YouOwn | TgtPrompt$ Select target artifact card in your graveyard | SpellDescription$ Text.",
        "Return target artifact card from your graveyard to your hand.",
    );
    let bear = card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2", "");
    let mut sc = scenario(&[&fusion, &raise, &bear]);
    sc.cards(P0, Zone::Battlefield, &["Island", "Forest", "Forest"]);
    let ench = sc.card(P0, Zone::Battlefield, "Test Fusion");
    let dead = sc.card(P0, Zone::Graveyard, "Test Grizzly");
    let held = sc.card(P0, Zone::Hand, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Scrap Raise");
    let mut s = Script::new(sc.build());
    let artifact = |s: &Script, id| chars(&s.st, id).is(card_model::CardType::Artifact);
    assert!(artifact(&s, dead) && artifact(&s, held));
    // P0 sees it in their hand; P1 sees the graveyard card; P1 sees nothing of the hand.
    let mine = player_view(&s.st, P0);
    let h = mine.hand.iter().find(|o| o.id == held).unwrap();
    assert!(h.card_types.contains(&card_model::CardType::Artifact));
    let theirs = player_view(&s.st, P1);
    assert!(theirs.hand.is_empty());
    let g = theirs.players[0]
        .graveyard
        .iter()
        .find(|o| o.id == dead)
        .unwrap();
    assert!(g.card_types.contains(&card_model::CardType::Artifact));
    // Targetable as an artifact card.
    s.cast("Test Scrap Raise");
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(dead)
    }));
    s.target_object(dead).pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Hand, "Test Grizzly").is_some());
    // Cast: an artifact spell, then an artifact creature.
    s.cast("Test Grizzly").pay();
    let spell = s.st.stack.last().unwrap().id;
    assert!(artifact(&s, spell));
    settle(&mut s);
    let perm = s.find(P0, Zone::Battlefield, "Test Grizzly").unwrap();
    assert!(artifact(&s, perm));
    // The source leaves: nothing is an artifact any more.
    let mut st = s.st.clone();
    engine_core::actions::move_object(
        &mut st,
        ench,
        Zone::Graveyard,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    let s2 = Script::new(st);
    assert!(!artifact(&s2, perm));
    let in_hand = s2.find(P0, Zone::Hand, "Test Grizzly").unwrap();
    assert!(!artifact(&s2, in_hand));
}

// CR 611.3a with a zone named: "creature cards in your hand are artifacts" reaches the hand
// only; the spell on the stack is a new object (CR 400.7) the effect doesn't reach.
#[test]
fn a_type_given_in_the_hand_only() {
    let hand = card(
        "Test Hand Forge",
        "2 U",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouOwn | AffectedZone$ Hand | AddType$ Artifact | Description$ Text.",
        "Creature cards in your hand are artifacts in addition to their other types.",
    );
    let bear = card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2", "");
    let mut sc = scenario(&[&hand, &bear, &lier()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Test Hand Forge"],
    );
    let held = sc.card(P0, Zone::Hand, "Test Grizzly");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    assert!(chars(&s.st, held).is(card_model::CardType::Artifact));
    // Its owner sees it in their hand: an artifact Elf.
    let mine = player_view(&s.st, P0);
    let h = mine.hand.iter().find(|o| o.id == held).unwrap();
    assert!(h.card_types.contains(&card_model::CardType::Artifact));
    s.cast("Test Grizzly").pay();
    let spell = s.st.stack.last().unwrap().id;
    assert!(!chars(&s.st, spell).is(card_model::CardType::Artifact));
    // The opponent learns nothing about the card while it was in the hand.
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(
        !seen
            .iter()
            .any(|e| engine_core::client::object_ids(e).contains(&held))
    );
    let cat = forge_test_catalog(&[&hand], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Hand Forge").unwrap()));
    assert_eq!(
        text,
        ["Creature cards in your hand become artifacts in addition to their other types."]
    );
}

// ---------------------------------------------------------------------------------------
// What looks at spells sees the type an effect gives them (D-091 review).

fn fusion() -> String {
    card(
        "Test Fusion",
        "2 U",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ Artifact | Description$ Text.",
        "Creatures you control are artifacts in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
    )
}

fn grizzly() -> String {
    card("Test Grizzly", "1 G", "Creature Bear", "PT:2/2", "")
}

fn mutate(st: &mut engine_core::GameState, f: impl FnOnce(&mut engine_core::GameState)) {
    f(st);
    // A direct write (a situation the rules allow but no card here makes): the layer view
    // is computed again.
    st.generation += 1;
}

// CR 601.2a (2026-11-06): the card moves onto the stack and becomes the spell; CR 601.2f:
// the total cost is determined with cost reductions then; CR 601.2i / 603.2: "whenever you
// cast an artifact spell" looks at the spell as it is cast; CR 613.1 / 611.3a: an effect
// that makes creature spells you control artifacts makes this one an artifact spell. A
// spell "is" what it was when cast for "your second artifact spell this turn" (CR 603.2,
// 601.2i), whatever happened since; "counter target artifact spell" may target it (115.1).
#[test]
fn a_creature_spell_given_a_type_is_an_artifact_spell_for_everything_that_looks() {
    let coil = card(
        "Test Bio Coil",
        "2 B",
        "Enchantment",
        "T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Artifact | ValidActivatingPlayer$ You | Execute$ TrigLose | TriggerDescription$ Text.\nSVar:TrigLose:DB$ LoseLife | LifeAmount$ 1",
        "Whenever you cast an artifact spell, you lose 1 life.",
    );
    let discount = card(
        "Test Gear Discount",
        "2",
        "Artifact",
        "S:Mode$ ReduceCost | ValidCard$ Artifact | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.",
        "Artifact spells you cast cost {1} less to cast.",
    );
    let second = card(
        "Test Second Gear",
        "2 W",
        "Enchantment",
        "T:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Artifact | ValidActivatingPlayer$ You | ActivatorThisTurnCast$ EQ2 | Execute$ TrigGain | TriggerDescription$ Text.\nSVar:TrigGain:DB$ GainLife | LifeAmount$ 5",
        "Whenever you cast your second artifact spell each turn, you gain 5 life.",
    );
    let snare = card(
        "Test Artifact Snare",
        "U",
        "Instant",
        "A:SP$ Counter | TargetType$ Spell | ValidTgts$ Artifact | TgtPrompt$ Select target artifact spell | SpellDescription$ Text.",
        "Counter target artifact spell.",
    );
    let cog = card("Test Cog", "2", "Artifact", "", "");
    let mut sc = scenario(&[
        &fusion(),
        &coil,
        &discount,
        &second,
        &snare,
        &cog,
        &grizzly(),
    ]);
    let fusion_id = sc.card(P0, Zone::Battlefield, "Test Fusion");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Bio Coil", "Test Gear Discount", "Test Second Gear"],
    );
    let lands = sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Island", "Island"],
    );
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Grizzly", "Test Artifact Snare", "Test Cog"],
    );
    let mut s = Script::new(sc.build());
    let tapped = |s: &Script| lands.iter().filter(|l| s.st.object(**l).tapped).count();
    // The plain creature card is cast: {1}{G} less {1} (CR 601.2f).
    s.cast("Test Grizzly").pay();
    assert_eq!(tapped(&s), 1, "the artifact spell cost {{1}} less");
    let spell =
        s.st.stack
            .iter()
            .find(|o| s.name(o.id) == "Test Grizzly")
            .unwrap()
            .id;
    assert!(chars(&s.st, spell).is(card_model::CardType::Artifact));
    // "Whenever you cast an artifact spell" triggered (and the second-spell one did not).
    assert_eq!(s.st.stack.len(), 2, "the spell and one trigger");
    let noted = &s.st.player(P0).cast_this_turn;
    assert!(noted[0].chars.is(card_model::CardType::Artifact));
    // "Counter target artifact spell" can target it.
    s.cast("Test Artifact Snare");
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(spell)
    }));
    s.target_object(spell).pay();
    settle(&mut s);
    assert!(s.find(P0, Zone::Graveyard, "Test Grizzly").is_some());
    assert_eq!(s.st.player(P0).life, 39);
    // The effect ends; the Grizzly was an artifact spell when it was cast all the same:
    // the Cog is the second artifact spell this turn (the Snare was not one).
    let mut st = s.st.clone();
    engine_core::actions::move_object(
        &mut st,
        fusion_id,
        Zone::Graveyard,
        engine_core::zones::LibraryPosition::Top,
        None,
    );
    let mut s = Script::new(st);
    s.cast("Test Cog").pay();
    assert_eq!(tapped(&s), 3, "{{2}} less {{1}}");
    settle(&mut s);
    assert_eq!(s.st.player(P0).life, 39 - 1 + 5);
}

// CR 601.2f: the engine counts cost reductions as a spell is announced, against the card
// where it is; an effect that reaches spells but not the cards they are cast from would be
// missed there, so it doesn't compile.
#[test]
fn an_effect_on_spells_alone_does_not_compile() {
    let b = harness::forge_test_blockers(&card(
        "Test Spell Forge",
        "2 U",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ Stack | AddType$ Artifact | Description$ Text.",
        "Creature spells you control are artifacts in addition to their other types.",
    ));
    assert_eq!(
        b,
        ["AffectedZone:spells but not the cards they are cast from (CR 601.2f)"]
    );
}

// CR 108.4 / 108.4a (2026-11-06): a card that is not a permanent or a spell has no
// controller — its owner is who "you own" means; CR 110.2 / 112.2: a permanent's and a
// spell's controller. "Creatures you control … creature spells you control … creature cards
// you own": checked zone by zone.
#[test]
fn control_and_ownership_in_each_zone() {
    let borrow = card(
        "Test Borrow",
        "1 U",
        "Sorcery",
        "A:SP$ GainControl | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Text.",
        "Gain control of target creature.",
    );
    let mut sc = scenario(&[&fusion(), &grizzly(), &borrow]);
    sc.card(P0, Zone::Battlefield, "Test Fusion");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Forest", "Island", "Island"],
    );
    let their_dead = sc.card(P1, Zone::Graveyard, "Test Grizzly");
    let their_held = sc.card(P1, Zone::Hand, "Test Grizzly");
    let their_exiled = sc.card(P1, Zone::Exile, "Test Grizzly");
    let their_bear = sc.card(P1, Zone::Battlefield, "Test Grizzly");
    let my_bear = sc.card(P0, Zone::Battlefield, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Grizzly");
    sc.card(P0, Zone::Hand, "Test Borrow");
    let mut s = Script::new(sc.build());
    let artifact =
        |st: &engine_core::GameState, id| chars(st, id).is(card_model::CardType::Artifact);
    // (a) The opponent's cards in their graveyard, hand and exile: not "cards you own".
    for id in [their_dead, their_held, their_exiled] {
        assert!(!artifact(&s.st, id), "{:?}", s.st.object(id).zone);
    }
    // (c) On the battlefield: control, not ownership.
    assert!(artifact(&s.st, my_bear) && !artifact(&s.st, their_bear));
    s.cast("Test Borrow").target_object(their_bear).pay();
    settle(&mut s);
    assert_eq!(engine_core::layers::controller_of(&s.st, their_bear), P0);
    assert!(
        artifact(&s.st, their_bear),
        "their creature under my control"
    );
    let mut lent = s.st.clone();
    mutate(&mut lent, |st| {
        st.objects.get_mut(&my_bear).unwrap().controller = P1
    });
    assert_eq!(engine_core::layers::controller_of(&lent, my_bear), P1);
    assert!(!artifact(&lent, my_bear), "my creature under their control");
    // D-1765, CR 108.2 and 112.1. A spell represented by a card can
    // qualify through either clause. A copy requires control.
    s.cast("Test Grizzly").pay();
    let spell = s.st.stack.last().unwrap().id;
    assert!(artifact(&s.st, spell));
    let mut theirs_mine = s.st.clone();
    mutate(&mut theirs_mine, |st| {
        st.objects.get_mut(&spell).unwrap().owner = P1
    });
    assert!(
        artifact(&theirs_mine, spell),
        "a spell I control that they own"
    );
    let mut mine_theirs = s.st.clone();
    mutate(&mut mine_theirs, |st| {
        st.objects.get_mut(&spell).unwrap().controller = P1;
        st.stack.last_mut().unwrap().controller = P1;
    });
    assert!(
        artifact(&mine_theirs, spell),
        "a card I own off the battlefield, even as their spell"
    );
    for (mut game, included) in [(theirs_mine, true), (mine_theirs, false)] {
        mutate(&mut game, |st| {
            st.objects.get_mut(&spell).unwrap().spell_copy = true;
        });
        assert_eq!(artifact(&game, spell), included, "spell copy");
    }
}

// CR 607.2d / 205.3d: "creatures you control are the chosen type in addition to their other
// types; the same is true for … creature cards you own that aren't on the battlefield" — an
// effect that looks for an Elf card in a graveyard or a library finds one there (CR 701.23a).
// The owner's client sees the type on the card wherever the owner may see it; the opponent
// learns nothing about the owner's hand or library (CR 401.2, 402.3).
#[test]
fn the_chosen_type_in_the_graveyard_and_the_library() {
    let adaptation = card(
        "Test Adaptation",
        "2 U",
        "Enchantment",
        "K:ETBReplacement:Other:ChooseCT\nSVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | AILogic$ MostProminentInComputerDeck | SpellDescription$ As CARDNAME enters, choose a creature type.\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ ChosenType | Description$ Text.",
        "As this enchantment enters, choose a creature type.\\nCreatures you control are the chosen type in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
    );
    let recall = card(
        "Test Elf Recall",
        "G",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Elf.YouOwn | TgtPrompt$ Select target Elf card in your graveyard | SpellDescription$ Text.",
        "Return target Elf card from your graveyard to your hand.",
    );
    let search = card(
        "Test Elf Search",
        "G",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Elf | ChangeNum$ 1 | SpellDescription$ Text.",
        "Search your library for an Elf card, put it into your hand, then shuffle.",
    );
    let mut sc = scenario(&[&adaptation, &recall, &search, &grizzly()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Island", "Island", "Island", "Forest", "Forest"],
    );
    sc.card(P0, Zone::Hand, "Test Adaptation");
    sc.cards(P0, Zone::Hand, &["Test Elf Recall", "Test Elf Search"]);
    let held = sc.card(P0, Zone::Hand, "Test Grizzly");
    let dead = sc.card(P0, Zone::Graveyard, "Test Grizzly");
    let deep = sc.card(P0, Zone::Library, "Test Grizzly");
    let st0 = sc.build();
    let elf = |st: &engine_core::GameState, id| chars(st, id).has_subtype("Elf");
    assert!(!elf(&st0, dead) && !elf(&st0, deep));
    let theirs0 = player_view(&st0, P1);
    let mut s = Script::new(st0.clone());
    s.cast("Test Adaptation").pay().pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::Choose { .. }),
        "{:?}",
        s.kind()
    );
    s.pick(
        "choose Elf",
        |_, o| matches!(o, OptionDesc::CreatureType { name } if name.name() == "Elf"),
    );
    settle(&mut s);
    assert!(elf(&s.st, held) && elf(&s.st, dead) && elf(&s.st, deep));
    // The client: my hand and my graveyard show the type; the opponent sees the graveyard.
    let mine = player_view(&s.st, P0);
    let has_elf = |o: &engine_core::view::ObjectView| o.subtypes.iter().any(|t| t == "Elf");
    assert!(has_elf(mine.hand.iter().find(|o| o.id == held).unwrap()));
    let theirs = player_view(&s.st, P1);
    for v in [&mine, &theirs] {
        let g = v.players[0]
            .graveyard
            .iter()
            .find(|o| o.id == dead)
            .unwrap();
        assert!(has_elf(g) && g.subtypes.iter().any(|t| t == "Bear"));
    }
    // Nothing about my hand or library changed for the opponent: the same counts, no card
    // shown, and no event of theirs names one of those cards.
    assert_eq!(
        theirs.players[0].hand_size,
        theirs0.players[0].hand_size - 1
    );
    assert_eq!(
        theirs.players[0].library_size,
        theirs0.players[0].library_size
    );
    assert_eq!(
        theirs.players[0].library_top,
        theirs0.players[0].library_top
    );
    assert!(theirs.hand.is_empty() && theirs.revealed.is_empty());
    let hidden: Vec<_> = st0.zones.hands[0]
        .iter()
        .chain(&st0.zones.libraries[0])
        .copied()
        .filter(|id| s.name(*id) != "Test Adaptation")
        .collect();
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(!seen.iter().any(|e| {
        engine_core::client::object_ids(e)
            .iter()
            .any(|id| hidden.contains(id))
    }));
    // "Return target Elf card from your graveyard": the Bear is one.
    s.cast("Test Elf Recall");
    assert!(s.options().contains(&OptionDesc::Target {
        target: Target::Object(dead)
    }));
    s.target_object(dead).pay();
    settle(&mut s);
    assert_eq!(s.st.zones.graveyards[0].len(), 1, "only the Recall");
    // "Search your library for an Elf card": the Bear is offered, and shown to me as one.
    s.cast("Test Elf Search").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    let offered: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            _ => None,
        })
        .collect();
    assert_eq!(offered, [deep], "the Forests are no Elves");
    let mine = player_view(&s.st, P0);
    assert!(has_elf(
        mine.revealed.iter().find(|o| o.id == deep).unwrap()
    ));
    assert!(player_view(&s.st, P1).revealed.is_empty());
    let before = s.events.len();
    s.pick("the Bear", |_, o| *o == OptionDesc::Card { card: deep });
    settle(&mut s);
    assert_eq!(s.st.zones.hands[0].len(), 3, "two Bears and the one found");
    // The opponent sees a card move from my library to my hand, and not which.
    let seen = view.redact(&s.events[before..]);
    assert!(
        !seen
            .iter()
            .any(|e| engine_core::client::object_ids(e).contains(&deep))
    );
}

// ---------------------------------------------------------------------------------------
// Whole games with effects that reach other zones in play (speed; the layer audit).

/// "Creatures you control are `ty`s …; the same is true for … creature cards you own that
/// aren't on the battlefield", reaching `zone`.
fn wide(name: &str, ty: &str, zone: &str) -> String {
    let plural = if ty == "Artifact" {
        "artifacts".to_string()
    } else {
        format!("{ty}s")
    };
    card(
        name,
        "3",
        "Enchantment",
        &format!(
            "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ {zone} | AddType$ {ty} | Description$ Text."
        ),
        &format!(
            "Creatures you control are {plural} in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield."
        ),
    )
}

/// A four-player game of random agents on the m2 decks, each deck's first cards replaced by
/// `slots` and one of each of `in_play` put onto its owner's battlefield before the game
/// starts: (decisions, time, log hash). At most 20,000 decisions.
fn play_m2(
    cards: &[String],
    slots: &[&str],
    in_play: &[&str],
    seed: u64,
) -> (usize, std::time::Duration, u64) {
    use engine_core::agent::Agent;
    let base = harness::catalog();
    let names: Vec<String> = harness::deck("m2_mixed.ron")
        .iter()
        .map(|id| base.get(*id).name.clone())
        .collect();
    let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
    let cat = forge_test_catalog(&refs, &[]);
    let mut list: Vec<_> = names.iter().map(|n| cat.find(n).unwrap()).collect();
    for (i, name) in slots.iter().enumerate() {
        list[i] = cat.find(name).unwrap();
    }
    let decks = vec![list; 4];
    let mut st = engine_core::new_game(GameConfig::free_for_all(4), cat, &decks, seed).unwrap();
    for p in 0..4u8 {
        for name in in_play {
            let id = *st.zones.libraries[p as usize]
                .iter()
                .find(|id| st.card_def(**id).name == *name)
                .unwrap();
            engine_core::actions::move_object(
                &mut st,
                id,
                Zone::Battlefield,
                engine_core::zones::LibraryPosition::Top,
                Some(PlayerId(p)),
            );
        }
    }
    let mut agents: Vec<ai::RandomAgent> = (0..4)
        .map(|s| ai::RandomAgent::new(harness::agent_seed(seed, s)))
        .collect();
    let t = std::time::Instant::now();
    let mut out = engine_core::start(&mut st);
    let mut n = 0;
    while let Some(d) = out.next {
        if n >= 20_000 {
            break;
        }
        let view = player_view(&st, d.player);
        let r = agents[d.player.index()].decide(&view, &d);
        out = engine_core::step(&mut st, r).unwrap();
        n += 1;
    }
    (n, t.elapsed(), st.log_hash)
}

fn env_or(key: &str, default: u64) -> u64 {
    std::env::var(key)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

fn print_audit() {
    if let Some([a, b, walks, left]) = engine_core::layers::audit_counts() {
        println!(
            "layer audit: (a) partial dependency checks {a}, (b) pairs ruled out {b}, \
             (c) walks redone {walks} / objects left out {left}"
        );
    }
}

/// The worst case for speed (D-091): four players each with "creatures you control are
/// Wizards; the same is true for creature cards you own that aren't on the battlefield" in
/// play from the first turn, against the same permanent reaching the battlefield only. The
/// games are the same (no card in the deck cares about Wizards); only the layer walk
/// differs. `cargo test --release -p harness --test 'suite_*' forge_zones:: -- --ignored --nocapture`;
/// `APNAP_SPEED_TYPE=Artifact` for Biotransference's card type, `APNAP_SPEED_SEEDS=n`.
#[test]
#[ignore]
fn worst_case_speed() {
    let ty = std::env::var("APNAP_SPEED_TYPE").unwrap_or_else(|_| "Wizard".to_string());
    let (mut total, mut fast, mut slow) = (0, 0.0, 0.0);
    for seed in 1..=env_or("APNAP_SPEED_SEEDS", 20) {
        let w = "Test Wide Wizardry";
        let (n0, t0, h0) = play_m2(&[wide(w, &ty, "Battlefield")], &[w], &[w], seed);
        let (n1, t1, h1) = play_m2(&[wide(w, &ty, "All")], &[w], &[w], seed);
        assert_eq!((n0, h0), (n1, h1), "seed {seed}: the same game");
        total += n0;
        fast += t0.as_secs_f64();
        slow += t1.as_secs_f64();
    }
    println!(
        "{total} decisions: battlefield only {:.0}/s, every zone {:.0}/s ({:.2}x)",
        total as f64 / fast,
        total as f64 / slow,
        slow / fast
    );
    print_audit();
}

/// Games for the layer audit (D-091; run with `--features engine-core/layer-audit`, which
/// makes every walk check its shortcuts against the slow way and panic on a difference):
/// the Wizard and the Artifact worst cases, and decks mixing an Arcane Adaptation shape (a
/// chosen type, chosen as it is cast), a Biotransference shape (a card type, with its cast
/// trigger), a Wizard one and "gain control of target creature" (CR 613.8 dependency with
/// control changing, layer 2). `APNAP_AUDIT_SEEDS=n` games of each.
#[test]
#[ignore]
fn layer_audit_games() {
    let seeds = env_or("APNAP_AUDIT_SEEDS", 10);
    let w = "Test Wide Wizardry";
    let mut decisions = 0;
    for seed in 1..=seeds {
        for ty in ["Wizard", "Artifact"] {
            decisions += play_m2(&[wide(w, ty, "All")], &[w], &[w], seed).0;
        }
    }
    let adaptation = card(
        "Test Adaptation",
        "3",
        "Enchantment",
        "K:ETBReplacement:Other:ChooseCT\nSVar:ChooseCT:DB$ ChooseType | Defined$ You | Type$ Creature | AILogic$ MostProminentInComputerDeck | SpellDescription$ As CARDNAME enters, choose a creature type.\nS:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ ChosenType | Description$ Text.",
        "As this enchantment enters, choose a creature type.\\nCreatures you control are the chosen type in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.",
    );
    let bio = card(
        "Test Biotransfuser",
        "3",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AffectedZone$ All | AddType$ Artifact | Description$ Text.\nT:Mode$ SpellCast | TriggerZones$ Battlefield | ValidCard$ Artifact | ValidActivatingPlayer$ You | Execute$ TrigLose | TriggerDescription$ Text.\nSVar:TrigLose:DB$ LoseLife | LifeAmount$ 1",
        "Creatures you control are artifacts in addition to their other types. The same is true for creature spells you control and creature cards you own that aren't on the battlefield.\\nWhenever you cast an artifact spell, you lose 1 life.",
    );
    let borrow = card(
        "Test Borrow",
        "2",
        "Sorcery",
        "A:SP$ GainControl | ValidTgts$ Creature | TgtPrompt$ Select target creature | SpellDescription$ Text.",
        "Gain control of target creature.",
    );
    let cards = [adaptation, bio, borrow, wide(w, "Wizard", "All")];
    let slots = [
        "Test Adaptation",
        "Test Adaptation",
        "Test Adaptation",
        "Test Biotransfuser",
        "Test Biotransfuser",
        "Test Borrow",
        "Test Borrow",
        "Test Borrow",
        "Test Borrow",
        w,
    ];
    for seed in 1..=seeds {
        decisions += play_m2(
            &cards,
            &slots,
            &["Test Biotransfuser", "Test Adaptation"],
            seed,
        )
        .0;
    }
    // D-101: keyword counters in layer 6 (CR 613.1f, 613.7c) with ability-adding,
    // ability-removing and keyword-reading effects around them.
    let wing = card(
        "Test Wing Gift",
        "1",
        "Instant",
        "A:SP$ PutCounter | ValidTgts$ Creature | CounterTypes$ Flying,Trample | CounterNum$ 1 | SpellDescription$ Text.",
        "Put a flying counter and a trample counter on target creature.",
    );
    let feather = card(
        "Test Feather Bear",
        "2",
        "Creature Bear",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigPut | TriggerDescription$ Text.\nSVar:TrigPut:DB$ PutCounter | ValidTgts$ Creature | CounterType$ Deathtouch | CounterNum$ 1",
        "When this creature enters, put a deathtouch counter on target creature.",
    );
    let blank = card(
        "Test Blankness",
        "1",
        "Instant",
        "A:SP$ Animate | ValidTgts$ Creature | RemoveAllAbilities$ True | SpellDescription$ Text.",
        "Until end of turn, target creature loses all abilities.",
    );
    let sky = card(
        "Test Sky Banner",
        "2",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.withFlying | AddPower$ 1 | AddKeyword$ Vigilance | Description$ Text.",
        "Creatures with flying get +1/+0 and have vigilance.",
    );
    let cards = [wing, feather, blank, sky];
    let slots = [
        "Test Wing Gift",
        "Test Wing Gift",
        "Test Wing Gift",
        "Test Feather Bear",
        "Test Feather Bear",
        "Test Feather Bear",
        "Test Blankness",
        "Test Blankness",
        "Test Sky Banner",
        "Test Sky Banner",
    ];
    for seed in 1..=seeds {
        decisions += play_m2(&cards, &slots, &["Test Sky Banner"], seed).0;
    }
    println!("{decisions} decisions");
    print_audit();
}

// D-1475. CR 611.3, 702.34. The same source grants two
// mutually exclusive prices. Neither overrides timing.
fn sage_on_turn() -> String {
    card(
        "Test Sage of Ink",
        "2 U",
        "Creature Human Wizard",
        "PT:1/1\nS:Mode$ Continuous | Affected$ Instant.nonLesson+YouOwn,Sorcery.nonLesson+YouOwn | AffectedZone$ Graveyard | AddKeyword$ Flashback | Condition$ PlayerTurn | Description$ Text.\nS:Mode$ Continuous | Affected$ Lesson.YouOwn | AffectedZone$ Graveyard | AddKeyword$ Flashback:1 | Condition$ PlayerTurn | Description$ Text.",
        "Text.",
    )
}
fn lesson() -> String {
    card(
        "Test South Wind",
        "3 U",
        "Instant Lesson",
        "A:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.",
        "Text.",
    )
}
#[test]
fn turn_limited_flashback_uses_the_correct_cost_and_graveyard() {
    let mut sc = scenario(&[&sage_on_turn(), &lesson(), &jolt()]);
    let sage = sc.card(P0, Zone::Battlefield, "Test Sage of Ink");
    sc.card(P0, Zone::Battlefield, "Forest");
    let instant = sc.card(P0, Zone::Graveyard, "Test Jolt");
    let study = sc.card(P0, Zone::Graveyard, "Test South Wind");
    let other = sc.card(P1, Zone::Graveyard, "Test South Wind");
    let mut s = Script::new(sc.build());
    let text = card_model::describe::rules_text(s.st.card_def(sage)).join(" ");
    assert!(
        text.to_lowercase().contains("your turn") && text.to_lowercase().contains("flashback"),
        "{text}"
    );
    assert!(!cast_with(&s, instant));
    assert!(cast_with(&s, study));
    assert!(!cast_with(&s, other));
    for (id, count) in [(instant, 1), (study, 1), (other, 0)] {
        assert_eq!(
            chars(&s.st, id)
                .abilities
                .iter()
                .filter(|a| a.granted)
                .count(),
            count
        );
    }
    s.cast_with("Test South Wind");
    let mut saved = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
    for game in [&mut s, &mut saved] {
        game.pay();
        settle(game);
        assert!(game.find(P0, Zone::Exile, "Test South Wind").is_some());
        assert_eq!(game.st.player(P0).life, 43);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn grants_follow_the_active_player_even_during_upkeep() {
    for active in [P0, P1] {
        let mut sc = scenario(&[&sage_on_turn(), &lesson(), &jolt()]);
        sc.turn(active, Step::Upkeep);
        sc.card(P0, Zone::Battlefield, "Test Sage of Ink");
        sc.card(P0, Zone::Battlefield, "Mountain");
        let instant = sc.card(P0, Zone::Graveyard, "Test Jolt");
        let study = sc.card(P0, Zone::Graveyard, "Test South Wind");
        let mut s = Script::new(sc.build());
        if active == P1 {
            s.pass();
        }
        for id in [instant, study] {
            assert_eq!(cast_with(&s, id), active == P0);
            assert_eq!(
                chars(&s.st, id).abilities.iter().any(|a| a.granted),
                active == P0
            );
        }
        if active == P0 {
            s.cast_with("Test Jolt").target_player(P1).pay();
            settle(&mut s);
            assert_eq!(s.st.player(P1).life, 38);
            assert!(s.find(P0, Zone::Exile, "Test Jolt").is_some());
        }
    }
}
#[test]
fn unrelated_graveyard_effects_are_still_blocked() {
    let grant = sage_on_turn();
    for bad in [
        grant.replace("PlayerTurn", "NotPlayerTurn"),
        grant.replace("Flashback:1", "Vigilance"),
        grant.replace("Flashback:1", "Flashback:Unknown"),
    ] {
        assert!(!harness::forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
