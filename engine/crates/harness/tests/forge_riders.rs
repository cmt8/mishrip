//! Riders of effects the engine already performs (decisions.md D-118): `AtEOT$` on a token, a
//! pump, an animation and a move ("… Sacrifice it at the beginning of the next end step"),
//! conditions on an instruction about one object, type-changing animations and keyword
//! actions that put counters. Invented cards in Forge's script format, compiled the way real
//! ones are, then played. Rules text: docs/rules-notes/d118-riders.md.

use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

const TOKENS: [(&str, &str); 2] = [
    (
        "r_3_1_test_imp_haste",
        "Name:Test Imp Token\nManaCost:no cost\nTypes:Creature Imp\nPT:3/1\nK:Haste\nOracle:Text.",
    ),
    (
        "g_1_1_test_squirrel",
        "Name:Test Squirrel Token\nManaCost:no cost\nTypes:Creature Squirrel\nPT:1/1\nOracle:Text.",
    ),
];

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

/// The same with Oracle text of its own (the compiler reads some words back).
fn card_saying(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn creature(name: &str, cost: &str, types: &str, pt: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:Creature {types}\nPT:{pt}\n{body}\nOracle:Text.")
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

fn text_of(card: &str) -> String {
    let cat = forge_test_catalog(&[card], &TOKENS);
    let name = card.lines().next().unwrap().trim_start_matches("Name:");
    let id = cat.find(name).unwrap();
    card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t))).join(" ")
}

/// Everyone passes until the stack is empty again.
fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        if s.st.stack.is_empty() {
            return;
        }
    }
    panic!("the stack did not empty");
}

/// The permanents with this name, whoever controls them.
fn named(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| chars(&s.st, id).name == name)
        .collect()
}

/// Answer everything with the least it allows until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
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

/// To the cleanup step of the current turn (every end-step trigger has resolved).
fn to_cleanup(s: &mut Script) {
    let turn = s.st.turn.turn_number;
    drive_until(s, |s| {
        s.st.turn.turn_number != turn || s.st.turn.step == Step::Cleanup
    });
}

// ---------------------------------------------------------------------------------------
// AtEOT$ (shape 2)

fn ox() -> String {
    creature("Test Ox", "2 G", "Ox", "3/3", "")
}

fn imps(at_eot: &str, amount: u32) -> String {
    card(
        "Test Imps",
        "R",
        "Sorcery",
        &format!(
            "A:SP$ Token | TokenAmount$ {amount} | TokenScript$ r_3_1_test_imp_haste | AtEOT$ {at_eot} | SpellDescription$ Text."
        ),
    )
}

// CR 603.7 (2026-11-06): a delayed triggered ability; CR 603.7c: it refers to the tokens the
// spell created; 603.7b: once. Forge: `Token | AtEOT$ Exile`.
#[test]
fn cr_603_7_tokens_are_exiled_at_the_beginning_of_the_next_end_step() {
    let c = imps("Exile", 2);
    let t = text_of(&c);
    assert!(
        t.contains("at the beginning of the next end step, exile"),
        "{t}"
    );
    let mut sc = scenario(&[c]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Imps");
    let mut s = Script::new(sc.build());
    s.cast("Test Imps").pay();
    settle(&mut s);
    let tokens = named(&s, "Test Imp Token");
    assert_eq!(tokens.len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, tokens);
    assert_eq!(
        s.st.delayed[0].controller, P0,
        "CR 603.7d: the spell's controller"
    );
    to_cleanup(&mut s);
    assert!(
        named(&s, "Test Imp Token").is_empty(),
        "exiled, not sacrificed"
    );
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    assert!(s.st.delayed.is_empty(), "CR 603.7b: once");
}

// The same with a sacrifice, for one token ("it"); CR 701.21a: a sacrifice is by the one who
// controls it — the ability's controller.
#[test]
fn cr_603_7_a_token_is_sacrificed_at_the_beginning_of_the_next_end_step() {
    let c = imps("Sacrifice", 1);
    let t = text_of(&c);
    assert!(
        t.contains("at the beginning of the next end step, sacrifice it"),
        "{t}"
    );
    let mut sc = scenario(&[c]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Imps");
    let mut s = Script::new(sc.build());
    s.cast("Test Imps").pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Imp Token").len(), 1);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Imp Token").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

// Forge: `AtEOT$ YourSacrificeUpkeep` — "sacrifice them at the beginning of your next
// upkeep": not at the end of this turn, and not at the opponent's upkeep (CR 603.7: the
// delayed ability's own event, "your").
#[test]
fn tokens_sacrificed_at_the_beginning_of_your_next_upkeep() {
    let c = imps("YourSacrificeUpkeep", 2);
    let t = text_of(&c);
    assert!(
        t.contains("at the beginning of your next upkeep, sacrifice"),
        "{t}"
    );
    let mut sc = scenario(&[c]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    sc.card(P0, Zone::Hand, "Test Imps");
    let mut s = Script::new(sc.build());
    s.cast("Test Imps").pay();
    settle(&mut s);
    let turn = s.st.turn.turn_number;
    // Through the opponent's whole turn (to my next turn's first decision): still here.
    drive_until(&mut s, |s| s.st.turn.turn_number == turn + 2);
    assert_eq!(s.st.turn.active, P0);
    assert_eq!(named(&s, "Test Imp Token").len(), 2);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
    // My next upkeep: the delayed ability triggers and resolves.
    drive_until(&mut s, |s| s.st.turn.step == Step::Draw);
    assert!(named(&s, "Test Imp Token").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
}

fn surge(at_eot: &str) -> String {
    card_saying(
        "Test Surge",
        "R",
        "Instant",
        &format!(
            "A:SP$ Pump | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control | NumAtt$ +3 | AtEOT$ {at_eot} | SpellDescription$ Text."
        ),
        &format!(
            "Target creature you control gets +3/+0 until end of turn. {at_eot} it at the beginning of the next end step."
        ),
    )
}

// Forge: `Pump | ValidTgts$ … | AtEOT$ Sacrifice` — the target, the one object the spell is
// about, is sacrificed at the beginning of the next end step (CR 603.7c); another creature
// that is just as big is left alone.
#[test]
fn cr_603_7c_the_pumped_creature_is_sacrificed_at_the_next_end_step() {
    let c = surge("Sacrifice");
    let t = text_of(&c);
    assert!(
        t.contains("Target creature you control gets +3/+0 until end of turn"),
        "{t}"
    );
    assert!(t.contains("sacrifice it"), "{t}");
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let first = sc.card(P0, Zone::Battlefield, "Test Ox");
    let second = sc.card(P0, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Surge");
    let mut s = Script::new(sc.build());
    s.cast("Test Surge").target_object(first).pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, first).power, Some(6));
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, vec![first]);
    to_cleanup(&mut s);
    assert_eq!(named(&s, "Test Ox"), vec![second]);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

// Forge: `AtEOT$ Destroy` — "destroy it": a destroy effect (CR 701.8), not a sacrifice.
#[test]
fn cr_701_8_a_pumped_creature_is_destroyed_at_the_next_end_step() {
    let c = surge("Destroy");
    let t = text_of(&c);
    assert!(t.contains("destroy it"), "{t}");
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let ox = sc.card(P0, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Surge");
    let mut s = Script::new(sc.build());
    s.cast("Test Surge").target_object(ox).pay();
    settle(&mut s);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Ox").is_empty());
    assert_eq!(
        s.count(|e| matches!(e, Event::Sacrificed { .. })),
        0,
        "destroyed, not sacrificed"
    );
    assert!(s.find(P0, Zone::Graveyard, "Test Ox").is_some());
}

// Forge: `Pump | Defined$ Self | AtEOT$ Sacrifice` on an activated ability: "this creature
// gets +1/+0 until end of turn. Sacrifice it at the beginning of the next end step."
#[test]
fn a_creature_that_pumps_itself_is_sacrificed_at_the_next_end_step() {
    let c = creature(
        "Test Flame Ox",
        "2 R",
        "Ox",
        "2/2",
        "A:AB$ Pump | Cost$ R | NumAtt$ +1 | AtEOT$ Sacrifice | SpellDescription$ Text.",
    );
    let t = text_of(&c);
    assert!(
        t.contains("This creature gets +1/+0 until end of turn"),
        "{t}"
    );
    let mut sc = scenario(&[c]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let ox = sc.card(P0, Zone::Battlefield, "Test Flame Ox");
    let mut s = Script::new(sc.build());
    s.activate("Test Flame Ox").pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, ox).power, Some(3));
    assert_eq!(s.st.delayed.len(), 1);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Flame Ox").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

// Forge: `Animate | ValidTgts$ … | AtEOT$ Hand` — "Return it to its owner's hand at the
// beginning of the next end step", about the permanent that was animated.
#[test]
fn an_animated_permanent_returns_to_hand_at_the_next_end_step() {
    let c = card_saying(
        "Test Awaken",
        "R",
        "Sorcery",
        "A:SP$ Animate | ValidTgts$ Artifact.YouCtrl | TgtPrompt$ Select target artifact you control | Types$ Creature | Power$ 3 | Toughness$ 3 | AtEOT$ Hand | SpellDescription$ Text.",
        "Target artifact you control becomes a 3/3 artifact creature until end of turn. Return it to its owner's hand at the beginning of the next end step.",
    );
    let gizmo = card("Test Gizmo", "1", "Artifact", "");
    let t = text_of(&c);
    assert!(t.contains("return it to its owner's hand"), "{t}");
    let mut sc = scenario(&[c, gizmo]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let gizmo = sc.card(P0, Zone::Battlefield, "Test Gizmo");
    sc.card(P0, Zone::Hand, "Test Awaken");
    let mut s = Script::new(sc.build());
    s.cast("Test Awaken").target_object(gizmo).pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, gizmo).power, Some(3));
    assert_eq!(s.st.delayed.len(), 1);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Gizmo").is_empty());
    assert!(s.find(P0, Zone::Hand, "Test Gizmo").is_some());
}

// Forge: `ChangeZone | Origin$ Graveyard | Destination$ Battlefield | AtEOT$ Sacrifice`:
// the card that came back is a new object (CR 400.7), the one the delayed ability is about
// (CR 603.7c) — not whatever else has the same name.
#[test]
fn a_creature_returned_from_the_graveyard_is_sacrificed_at_the_next_end_step() {
    let c = card_saying(
        "Test Rouse",
        "B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature card in your graveyard | AtEOT$ Sacrifice | SpellDescription$ Text.",
        "Return target creature card from your graveyard to the battlefield. Sacrifice that creature at the beginning of the next end step.",
    );
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    let alive = sc.card(P0, Zone::Battlefield, "Test Ox");
    let dead = sc.card(P0, Zone::Graveyard, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Rouse");
    let mut s = Script::new(sc.build());
    s.cast("Test Rouse").target_object(dead).pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Ox").len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    to_cleanup(&mut s);
    assert_eq!(named(&s, "Test Ox"), vec![alive]);
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
    assert!(s.find(P0, Zone::Graveyard, "Test Ox").is_some());
}

// Forge: a card put onto the battlefield from the hand ("you may put a creature card from your
// hand onto the battlefield. Sacrifice it at the beginning of the next end step"): the delayed
// ability is created only if a card was put there.
#[test]
fn a_creature_put_onto_the_battlefield_from_the_hand_is_sacrificed_at_the_next_end_step() {
    let ability = creature(
        "Test Ox Caller",
        "2 R",
        "Shaman",
        "1/3",
        "A:AB$ ChangeZone | Cost$ R | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.Ox | Optional$ True | AtEOT$ Sacrifice | SpellDescription$ Text.",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:{R}: You may put an Ox creature card from your hand onto the battlefield. Sacrifice it at the beginning of the next end step.",
    );
    let mut sc = scenario(&[ability, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Test Ox Caller"]);
    sc.card(P0, Zone::Hand, "Test Ox");
    let mut s = Script::new(sc.build());
    s.activate("Test Ox Caller").pay().pass_all();
    // A "may": yes, then the card.
    s.pick("accept", |_, o| matches!(o, OptionDesc::Accept));
    s.pick("the Ox", |_, o| matches!(o, OptionDesc::Card { .. }));
    settle(&mut s);
    assert_eq!(named(&s, "Test Ox").len(), 1);
    assert_eq!(s.st.delayed.len(), 1);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Ox").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

#[test]
fn at_eot_values_that_are_not_compiled_are_named() {
    // "Its controller sacrifices it": by whoever controls it, not the ability's controller.
    let b = forge_test_blockers(&surge("SacrificeCtrl"));
    assert!(
        b.contains(&"param:Pump.AtEOT SacrificeCtrl".to_string()),
        "{b:?}"
    );
    // Shuffle it into the library.
    let b = forge_test_blockers(&surge("Library"));
    assert!(b.contains(&"param:Pump.AtEOT Library".to_string()), "{b:?}");
    // A condition on the delayed ability.
    let b = forge_test_blockers(&card(
        "Test Conditional Surge",
        "R",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Creature | NumAtt$ +3 | AtEOT$ Sacrifice | AtEOTCondition$ X | SVar:X:Count$xPaid | SpellDescription$ Text.",
    ));
    assert!(
        b.contains(&"param:Pump.AtEOTCondition".to_string()),
        "{b:?}"
    );
    // Tokens another player creates are theirs to sacrifice, not "you".
    let b = forge_test_blockers(&card(
        "Test Gift Imps",
        "R",
        "Sorcery",
        "A:SP$ Token | TokenScript$ r_3_1_test_imp_haste | TokenOwner$ Player | AtEOT$ Sacrifice | SpellDescription$ Text.",
    ));
    assert!(
        b.contains(&"Token:AtEOT for tokens another player creates".to_string()),
        "{b:?}"
    );
}

// Declining the "may" puts nothing onto the battlefield, so there is nothing for the delayed
// ability to be about: none is created (CR 603.7c).
#[test]
fn declining_the_move_creates_no_delayed_ability() {
    let ability = creature(
        "Test Ox Caller",
        "2 R",
        "Shaman",
        "1/3",
        "A:AB$ ChangeZone | Cost$ R | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.Ox | Optional$ True | AtEOT$ Sacrifice | SpellDescription$ Text.",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:{R}: You may put an Ox creature card from your hand onto the battlefield. Sacrifice it at the beginning of the next end step.",
    );
    let mut sc = scenario(&[ability, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Test Ox Caller"]);
    sc.card(P0, Zone::Hand, "Test Ox");
    let mut s = Script::new(sc.build());
    s.activate("Test Ox Caller").pay().pass_all();
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
    settle(&mut s);
    assert!(named(&s, "Test Ox").is_empty());
    assert!(s.st.delayed.is_empty());
}

// Forge: `Effect | Triggers$ …` whose trigger creates tokens `AtEOT$ Sacrifice` ("whenever you
// attack this turn, create two … tokens tapped and attacking. Sacrifice them at the beginning
// of the next end step"): the delayed ability is made each time the trigger resolves, about
// the tokens that resolution made (CR 603.7c) — an ability inside an ability.
#[test]
fn tokens_made_by_a_lasting_trigger_are_sacrificed_at_the_next_end_step() {
    let c = card_saying(
        "Test Encampment",
        "2",
        "Artifact",
        "A:AB$ Effect | Cost$ 1 | Triggers$ Atk | SpellDescription$ Text.\n\
         SVar:Atk:Mode$ AttackersDeclared | AttackingPlayer$ You | Execute$ TrigToken | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
         SVar:TrigToken:DB$ Token | TokenAmount$ 2 | TokenScript$ g_1_1_test_squirrel | TokenTapped$ True | TokenAttacking$ True | TokenOwner$ You | AtEOT$ Sacrifice",
        "{1}: Whenever you attack this turn, create two 1/1 green Squirrel creature tokens that are tapped and attacking. Sacrifice them at the beginning of the next end step.",
    );
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Test Encampment"]);
    let attacker = sc.card(P0, Zone::Battlefield, "Test Ox");
    let mut s = Script::new(sc.build());
    s.activate("Test Encampment").pay();
    settle(&mut s);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let pick = if s
            .options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Attack { attacker: a, .. } if *a == attacker))
        {
            vec![0]
        } else {
            vec![]
        };
        s.respond(Response::Pick(pick));
    }
    // The trigger resolves: two tokens, attacking, and the delayed ability about them.
    for _ in 0..4 {
        if named(&s, "Test Squirrel Token").len() == 2 {
            break;
        }
        s.pass_all();
    }
    assert_eq!(named(&s, "Test Squirrel Token").len(), 2);
    // (The lasting "whenever you attack this turn" is one delayed ability too.)
    assert_eq!(
        s.st.delayed.iter().filter(|d| d.objects.len() == 2).count(),
        1
    );
    to_cleanup(&mut s);
    assert!(named(&s, "Test Squirrel Token").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 2);
    assert_eq!(named(&s, "Test Ox"), vec![attacker]);
}

// Forge: an Aura that gives "{T}: Create X … tokens. Exile them at the beginning of the next
// end step": the delayed ability belongs to the Aura's text, and is about the tokens made.
#[test]
fn a_granted_ability_makes_tokens_exiled_at_the_next_end_step() {
    let c = card_saying(
        "Test Squirrel Mantle",
        "1 G",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddAbility$ MakeTokens | Description$ Text.\n\
         SVar:MakeTokens:AB$ Token | Cost$ T | TokenScript$ g_1_1_test_squirrel | TokenAmount$ 2 | AtEOT$ Exile | SpellDescription$ Text.",
        "Enchant creature\\nEnchanted creature has \"{T}: Create two 1/1 green Squirrel creature tokens. Exile them at the beginning of the next end step.\"",
    );
    let mut sc = scenario(&[c, ox()]);
    let ox = sc.card(P0, Zone::Battlefield, "Test Ox");
    let aura = sc.card(P0, Zone::Battlefield, "Test Squirrel Mantle");
    sc.attach(aura, ox);
    let mut s = Script::new(sc.build());
    s.activate("Test Ox");
    settle(&mut s);
    assert_eq!(named(&s, "Test Squirrel Token").len(), 2);
    assert_eq!(s.st.delayed.len(), 1);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Squirrel Token").is_empty());
    assert_eq!(named(&s, "Test Ox"), vec![ox]);
}

// ---------------------------------------------------------------------------------------
// Keyword actions that put counters (shape 6)

fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id)
        .counters
        .get(&card_model::CounterKind::PlusOne)
        .copied()
        .unwrap_or(0)
}

fn adapter() -> String {
    card_saying(
        "Test Adapter",
        "1 G",
        "Creature Beast",
        "PT:2/2\nA:AB$ PutCounter | Cost$ 1 | Adapt$ 2 | SpellDescription$ Adapt 2.",
        "{1}: Adapt 2. (If this creature has no +1/+1 counters on it, put two +1/+1 counters on it.)",
    )
}

// CR 701.46a (2026-11-06): "'Adapt N' means 'If this permanent has no +1/+1 counters on it,
// put N +1/+1 counters on it.'" The condition is counted as the ability resolves: the second
// time, and when it already had a counter, nothing happens.
#[test]
fn cr_701_46a_adapt_puts_counters_only_if_there_are_none() {
    let t = text_of(&adapter());
    assert!(
        t.contains("If this creature has no +1/+1 counters on it, put two +1/+1 counters on"),
        "{t}"
    );
    let mut sc = scenario(&[adapter()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Mountain"]);
    let beast = sc.card(P0, Zone::Battlefield, "Test Adapter");
    let mut s = Script::new(sc.build());
    s.activate("Test Adapter").pay();
    settle(&mut s);
    assert_eq!(counters(&s, beast), 2);
    s.activate("Test Adapter").pay();
    settle(&mut s);
    assert_eq!(counters(&s, beast), 2, "it has counters now: no more");
}

#[test]
fn cr_701_46a_adapt_does_nothing_with_a_plus_one_counter_already_there() {
    let mut sc = scenario(&[adapter()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let beast = sc.card(P0, Zone::Battlefield, "Test Adapter");
    sc.counters(beast, card_model::CounterKind::PlusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Adapter").pay();
    settle(&mut s);
    assert_eq!(counters(&s, beast), 1);
}

// CR 701.46a: other kinds of counters don't count: "no +1/+1 counters". (Two +1/+1 counters
// are put on it and one pair annihilates with the -1/-1 counter, CR 704.5q.)
#[test]
fn cr_701_46a_adapt_ignores_other_counters() {
    let mut sc = scenario(&[adapter()]);
    sc.cards(P0, Zone::Battlefield, &["Mountain"]);
    let beast = sc.card(P0, Zone::Battlefield, "Test Adapter");
    sc.counters(beast, card_model::CounterKind::MinusOne, 1);
    let mut s = Script::new(sc.build());
    s.activate("Test Adapter").pay();
    settle(&mut s);
    assert_eq!(counters(&s, beast), 1);
    assert_eq!(
        s.st.object(beast)
            .counters
            .get(&card_model::CounterKind::MinusOne)
            .copied()
            .unwrap_or(0),
        0
    );
}

fn rallier() -> String {
    card_saying(
        "Test Rallier",
        "1 W",
        "Creature Soldier",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigPut | TriggerDescription$ When this creature enters, support 2.\n\
         SVar:TrigPut:DB$ PutCounter | Support$ 2",
        "When this creature enters, support 2. (Put a +1/+1 counter on each of up to two other target creatures.)",
    )
}

// CR 701.41a (2026-11-06): "'Support N' on a permanent means 'Put a +1/+1 counter on each of
// up to N other target creatures.'" Other: not the permanent itself; up to: fewer is fine.
#[test]
fn cr_701_41a_support_on_a_creature_targets_other_creatures() {
    let t = text_of(&rallier());
    assert!(
        t.contains("on each of up to two other target creatures"),
        "{t}"
    );
    let mut sc = scenario(&[rallier(), ox()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Ox");
    let b = sc.card(P1, Zone::Battlefield, "Test Ox");
    let c = sc.card(P1, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Rallier");
    let mut s = Script::new(sc.build());
    s.cast("Test Rallier").pay();
    s.pass_all();
    let me = s
        .find(P0, Zone::Battlefield, "Test Rallier")
        .expect("entered");
    assert!(
        !s.has(|_, o| matches!(
            o,
            OptionDesc::Target { target: engine_core::stack::Target::Object(t) } if *t == me
        )),
        "CR 701.41a: not itself"
    );
    s.target_object(a).target_object(b);
    settle(&mut s);
    assert_eq!(
        (counters(&s, a), counters(&s, b), counters(&s, c)),
        (1, 1, 0)
    );
    assert_eq!(counters(&s, me), 0);
}

// CR 701.41a: "up to": with one target, one counter.
#[test]
fn cr_701_41a_support_may_have_fewer_targets() {
    let mut sc = scenario(&[rallier(), ox()]);
    sc.cards(P0, Zone::Battlefield, &["Plains", "Plains"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Ox");
    let b = sc.card(P1, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Rallier");
    let mut s = Script::new(sc.build());
    s.cast("Test Rallier").pay();
    s.pass_all();
    s.target_object(a);
    // (The second slot is optional: choose nothing for it.)
    s.respond(Response::Pick(vec![]));
    settle(&mut s);
    assert_eq!((counters(&s, a), counters(&s, b)), (1, 0));
}

// "Support N" on a sorcery: "up to N target creatures" — no "other".
#[test]
fn cr_701_41a_support_on_a_spell_targets_any_creatures() {
    let c = card_saying(
        "Test Rally Cry",
        "W",
        "Sorcery",
        "A:SP$ PutCounter | Support$ 2 | SpellDescription$ Support 2.",
        "Support 2. (Put a +1/+1 counter on each of up to two target creatures.)",
    );
    let t = text_of(&c);
    assert!(t.contains("on each of up to two target creatures"), "{t}");
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let a = sc.card(P0, Zone::Battlefield, "Test Ox");
    let b = sc.card(P1, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Rally Cry");
    let mut s = Script::new(sc.build());
    s.cast("Test Rally Cry")
        .target_object(a)
        .target_object(b)
        .pay();
    settle(&mut s);
    assert_eq!((counters(&s, a), counters(&s, b)), (1, 1));
}

#[test]
fn counter_keyword_actions_not_compiled_are_named() {
    for (key, blocker) in [
        ("Bolster$ 0", "PutCounter:bolster with a zero count"),
        (
            "Monstrosity$ 3 | ValidTgts$ Creature",
            "param:PutCounter.ValidTgts",
        ),
        ("Support$ X", "PutCounter:Support amount"),
        ("Adapt$ X", "PutCounter:Adapt amount"),
    ] {
        let b = forge_test_blockers(&format!(
            "Name:Test Keyworder\nManaCost:1 G\nTypes:Creature Beast\nPT:2/2\n\
             A:AB$ PutCounter | Cost$ 1 | {key} | SpellDescription$ Text.\nOracle:Text."
        ));
        assert!(b.contains(&blocker.to_string()), "{key}: {b:?}");
    }
}

// Forge: a chain that remembers the card it returned ("It gains haste. Sacrifice it at the
// beginning of the next end step") — the delayed ability is about that card (CR 603.7c), the
// new object, and "it" says one.
#[test]
fn a_remembered_card_is_sacrificed_at_the_next_end_step() {
    let c = card_saying(
        "Test Rouse With Haste",
        "B",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature card in your graveyard | RememberChanged$ True | SubAbility$ DBHaste | SpellDescription$ Text.\n\
         SVar:DBHaste:DB$ Animate | Keywords$ Haste | Defined$ Remembered | Duration$ Permanent | AtEOT$ Sacrifice | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
        "Return target creature card from your graveyard to the battlefield. That creature gains haste. Sacrifice it at the beginning of the next end step.",
    );
    let t = text_of(&c);
    assert!(
        t.contains("at the beginning of the next end step, sacrifice it"),
        "{t}"
    );
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    let dead = sc.card(P0, Zone::Graveyard, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Rouse With Haste");
    let mut s = Script::new(sc.build());
    s.cast("Test Rouse With Haste").target_object(dead).pay();
    settle(&mut s);
    let back = named(&s, "Test Ox");
    assert_eq!(back.len(), 1);
    assert!(
        chars(&s.st, back[0])
            .keywords
            .contains(&card_model::Keyword::Haste)
    );
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, back);
    to_cleanup(&mut s);
    assert!(named(&s, "Test Ox").is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
}

/// Attack with `attacker` and get to the point where the trigger it made is on the stack.
fn attack_with(s: &mut Script, attacker: ObjectId) {
    drive_until(s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let pick = if s
            .options()
            .iter()
            .any(|o| matches!(o, OptionDesc::Attack { attacker: a, .. } if *a == attacker))
        {
            vec![0]
        } else {
            vec![]
        };
        s.respond(Response::Pick(pick));
    }
}

fn spurred_ox() -> String {
    creature(
        "Test Spurred Ox",
        "2 R",
        "Ox",
        "2/2",
        "T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigPump | OptionalDecider$ You | TriggerDescription$ Text.\n\
         SVar:TrigPump:DB$ Pump | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control | NumAtt$ +X | NumDef$ +X | AtEOT$ Sacrifice\n\
         SVar:X:Count$Valid Creature.YouCtrl",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:Whenever this creature attacks, you may have target creature you control get +X/+X until end of turn, where X is the number of creatures you control. If you do, sacrifice that creature at the beginning of the next end step.",
    )
}

// Forge: a trigger that is "you may" as a whole (`OptionalDecider$`) with `AtEOT$` on its pump:
// "you may have target creature get +X/+X … If you do, sacrifice it at the beginning of the
// next end step". The choice covers the whole: declining pumps nothing and creates no delayed
// ability; accepting does both, with X counted as it resolves (CR 608.2h).
#[test]
fn an_optional_pump_with_a_rider_is_all_or_nothing() {
    for accept in [true, false] {
        let mut sc = scenario(&[spurred_ox(), ox()]);
        let attacker = sc.card(P0, Zone::Battlefield, "Test Spurred Ox");
        let friend = sc.card(P0, Zone::Battlefield, "Test Ox");
        let mut s = Script::new(sc.build());
        attack_with(&mut s, attacker);
        // The trigger's target (a creature I control).
        s.target_object(friend);
        s.pass_all();
        s.pick(if accept { "accept" } else { "decline" }, |_, o| {
            if accept {
                matches!(o, OptionDesc::Accept)
            } else {
                matches!(o, OptionDesc::Decline)
            }
        });
        settle(&mut s);
        if accept {
            // X = the two creatures I control.
            assert_eq!(chars(&s.st, friend).power, Some(5));
            assert_eq!(s.st.delayed.len(), 1);
            assert_eq!(s.st.delayed[0].objects, vec![friend]);
            to_cleanup(&mut s);
            assert!(!s.st.zones.battlefield.contains(&friend));
            assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 1);
        } else {
            assert_eq!(chars(&s.st, friend).power, Some(3));
            assert!(s.st.delayed.is_empty());
            to_cleanup(&mut s);
            assert!(s.st.zones.battlefield.contains(&friend));
            assert_eq!(s.count(|e| matches!(e, Event::Sacrificed { .. })), 0);
        }
    }
}

// The same for the source itself: "whenever this creature attacks, you may have it get +4/+0.
// If you do, sacrifice it at the beginning of the next end step."
#[test]
fn an_optional_pump_of_the_source_with_a_rider() {
    let c = creature(
        "Test Box Ox",
        "3",
        "Ox",
        "2/4",
        "T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigPump | OptionalDecider$ You | TriggerDescription$ Text.\n\
         SVar:TrigPump:DB$ Pump | Defined$ Self | NumAtt$ +4 | AtEOT$ Sacrifice",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:Whenever this creature attacks, you may have it get +4/+0 until end of turn. If you do, sacrifice it at the beginning of the next end step.",
    );
    let mut sc = scenario(&[c]);
    let ox = sc.card(P0, Zone::Battlefield, "Test Box Ox");
    let mut s = Script::new(sc.build());
    attack_with(&mut s, ox);
    s.pass_all();
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
    settle(&mut s);
    assert_eq!(chars(&s.st, ox).power, Some(2));
    assert!(s.st.delayed.is_empty());
    to_cleanup(&mut s);
    assert!(s.st.zones.battlefield.contains(&ox), "declined: stays");
}

// `AtEOT$ Destroy` and the `Upkeep` suffix on a token copy ("create a token that's a copy of
// target creature you control. Destroy it at the beginning of the next end step").
#[test]
fn a_token_copy_is_destroyed_at_the_next_end_step() {
    let c = card_saying(
        "Test Twin Doom",
        "W",
        "Sorcery",
        "A:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control | AtEOT$ Destroy | SpellDescription$ Text.",
        "Create a token that's a copy of target creature you control. Destroy it at the beginning of the next end step.",
    );
    let t = text_of(&c);
    assert!(t.contains("destroy it"), "{t}");
    let mut sc = scenario(&[c, ox()]);
    sc.cards(P0, Zone::Battlefield, &["Plains"]);
    let orig = sc.card(P0, Zone::Battlefield, "Test Ox");
    sc.card(P0, Zone::Hand, "Test Twin Doom");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Doom").target_object(orig).pay();
    settle(&mut s);
    assert_eq!(named(&s, "Test Ox").len(), 2);
    to_cleanup(&mut s);
    assert_eq!(named(&s, "Test Ox"), vec![orig]);
    // Upkeep: read.
    let u = card_saying(
        "Test Twin Dusk",
        "W",
        "Sorcery",
        "A:SP$ CopyPermanent | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control | AtEOT$ YourSacrificeUpkeep | SpellDescription$ Text.",
        "Create a token that's a copy of target creature you control. Sacrifice it at the beginning of your next upkeep.",
    );
    let t = text_of(&u);
    assert!(
        t.contains("at the beginning of your next upkeep, sacrifice it"),
        "{t}"
    );
}
