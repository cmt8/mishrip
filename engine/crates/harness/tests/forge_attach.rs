//! Attaching by an effect (D-114, CR 701.3): "attach this Equipment to target creature you
//! control", "attach target Equipment you control to target creature", "you may attach it
//! to that creature", living weapon and For Mirrodin! (702.92a, 702.163a), equip with a
//! quality (702.6c) — what may be attached to what is judged in one place
//! (`engine_core::attach`). Invented cards in Forge's format, compiled and played. Rules
//! text: docs/rules-notes/d114-attach.md.

use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::layers::chars;
use engine_core::stack::Target;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    // (The Oracle text is one line: its line breaks are written `\n`, as in Forge's files.)
    let oracle = oracle.replace('\n', "\\n");
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn creature(name: &str, types: &str, pt: &str, body: &str) -> String {
    card(
        name,
        "1",
        &format!("Creature {types}"),
        &format!("PT:{pt}\n{body}"),
        "Text.",
    )
}

/// An Equipment with "Equipped creature gets +1/+1" and `body`.
fn equipment(name: &str, cost: &str, body: &str, oracle: &str) -> String {
    card(
        name,
        cost,
        "Artifact Equipment",
        &format!(
            "{body}\nS:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | AddToughness$ 1 | Description$ Text."
        ),
        oracle,
    )
}

const GERM: (&str, &str) = (
    "b_0_0_phyrexian_germ",
    "Name:Phyrexian Germ Token\nManaCost:no cost\nColors:black\nTypes:Creature Phyrexian Germ\nPT:0/0\nOracle:",
);
const REBEL: (&str, &str) = (
    "r_2_2_rebel",
    "Name:Rebel Token\nManaCost:no cost\nColors:red\nTypes:Creature Rebel\nPT:2/2\nOracle:",
);
const SOLDIER: (&str, &str) = (
    "w_1_1_test_soldier",
    "Name:Test Soldier Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:",
);
const FOOD: (&str, &str) = (
    "c_a_test_food",
    "Name:Test Food Token\nManaCost:no cost\nTypes:Artifact Food\nOracle:",
);
const ANGEL: (&str, &str) = (
    "w_4_4_test_angel",
    "Name:Test Angel Token\nManaCost:no cost\nColors:white\nTypes:Creature Angel\nPT:4/4\nOracle:",
);

/// The creatures most tests use: two bears and a legendary knight.
fn base() -> Vec<String> {
    vec![
        creature("Test Bear", "Bear", "2/2", ""),
        creature("Test Other Bear", "Bear", "2/2", ""),
        card(
            "Test Lord",
            "1",
            "Legendary Creature Knight",
            "PT:2/2",
            "Text.",
        ),
    ]
}

fn scenario(extra: &[String]) -> Scenario {
    let mut all = base();
    all.extend(extra.iter().cloned());
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&refs, &[GERM, REBEL, SOLDIER, FOOD, ANGEL]),
        114,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn on_battlefield(s: &Script, name: &str) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == name)
        .collect()
}

fn attached(s: &Script, id: ObjectId) -> Option<ObjectId> {
    s.st.objects.get(&id).and_then(|o| o.attached_to)
}

fn attach_events(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::Attached { .. }))
}

/// The objects the decision being asked offers as targets.
fn offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target {
                target: Target::Object(id),
            } => Some(*id),
            _ => None,
        })
        .collect()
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
            Primitive::Allocate { total, per_min, .. } => {
                let mut a = per_min.clone();
                a[0] += total - per_min.iter().sum::<u32>();
                Response::Allocate(a)
            }
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("drive_until did not converge");
}

/// Resolve the stack (everyone passes) until it is empty.
fn resolve_all(s: &mut Script) {
    drive_until(s, |s| {
        s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority
    });
}

fn lands(sc: &mut Scenario, p: PlayerId, n: usize) {
    sc.cards(p, Zone::Battlefield, &vec!["Plains"; n]);
}

// ---------------------------------------------------------------------------------------
// Attach effects (701.3).

const KITE: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigAttach | TriggerDescription$ Text.\n\
    SVar:TrigAttach:DB$ Attach | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control";

// CR 701.3a (2026-11-06): "To attach an Aura, Equipment, or Fortification to an object or
// player means to take it from where it currently is and put it onto that object or
// player." CR 701.3c: "Attaching an Aura, Equipment, or Fortification on the battlefield to
// a different object or player causes the Aura, Equipment, or Fortification to receive a
// new timestamp." "When this Equipment enters, attach it to target creature you control":
// its target is a creature you control (an opponent's is not offered); it is attached, with
// a new timestamp, and every seat is told (`Event::Attached`).
#[test]
fn cr_701_3a_attach_this_equipment_to_target_creature_you_control() {
    let kite = equipment(
        "Test Kite",
        "1",
        KITE,
        "When this Equipment enters, attach it to target creature you control.",
    );
    let mut sc = scenario(&[kite]);
    lands(&mut sc, P0, 1);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Other Bear");
    sc.card(P0, Zone::Hand, "Test Kite");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Kite").pay().pass_all();
    drive_until(&mut s, |s| {
        matches!(s.kind(), ChoiceKind::ChooseTargets { .. })
    });
    let t = offered(&s);
    assert!(t.contains(&bear));
    assert!(!t.contains(&theirs), "a creature you control");
    s.target_object(bear);
    let kite = on_battlefield(&s, "Test Kite")[0];
    let before = s.st.object(kite).timestamp;
    resolve_all(&mut s);
    assert_eq!(attached(&s, kite), Some(bear));
    assert!(s.st.object(kite).timestamp > before, "701.3c");
    assert_eq!(chars(&s.st, bear).power, Some(3));
    // Not a zone change: one Attached event, which the opponent sees too.
    let mut view = EventView::new(&st0, Seat::Player(P1));
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e,
        Event::Attached { aura, to } if *aura == kite && *to == bear
    )));
}

// CR 701.3b: "If an effect tries to attach an Aura, Equipment, or Fortification to an
// object or player it can't be attached to, the Aura, Equipment, or Fortification doesn't
// move." CR 301.5b: "Spells and other abilities may also attach an Equipment to a creature."
// "Whenever a creature enters, you may attach this Equipment to it": a creature with
// protection from artifacts can't be equipped by it (702.16d) — the Equipment stays on the
// creature it was on; another creature, an opponent's included, gets it (an effect may put
// it on a creature you don't control; it stays yours, 301.5d).
#[test]
fn cr_701_3b_an_equipment_doesnt_move_to_what_it_cant_equip() {
    let rig = equipment(
        "Test Rig",
        "1",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature | TriggerZones$ Battlefield | Execute$ TrigAttach | OptionalDecider$ You | TriggerDescription$ Text.\n\
         SVar:TrigAttach:DB$ Attach | Defined$ TriggeredCardLKICopy",
        "Whenever a creature enters, you may attach this Equipment to it.",
    );
    let warded = card(
        "Test Rust Warden",
        "1",
        "Creature Soldier",
        "PT:2/2\nK:Protection:Artifact:artifacts",
        "Protection from artifacts",
    );
    let mut sc = scenario(&[rig, warded]);
    lands(&mut sc, P0, 2);
    sc.cards(P1, Zone::Battlefield, &["Plains"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let rig = sc.card(P0, Zone::Battlefield, "Test Rig");
    sc.attach(rig, bear);
    sc.card(P0, Zone::Hand, "Test Rust Warden");
    sc.card(P0, Zone::Hand, "Test Other Bear");
    let mut s = Script::new(sc.build());
    s.cast("Test Rust Warden").pay().pass_all();
    drive_until(&mut s, |s| s.kind() == ChoiceKind::MayAbility);
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    resolve_all(&mut s);
    assert_eq!(attached(&s, rig), Some(bear), "it doesn't move");
    assert_eq!(attach_events(&s), 0);
    s.cast("Test Other Bear").pay().pass_all();
    drive_until(&mut s, |s| s.kind() == ChoiceKind::MayAbility);
    s.pick("yes", |_, o| *o == OptionDesc::Accept);
    resolve_all(&mut s);
    let other = on_battlefield(&s, "Test Other Bear")[0];
    assert_eq!(attached(&s, rig), Some(other));
    assert_eq!(chars(&s.st, rig).controller, P0);
}

// CR 701.3b: "If an effect tries to attach an Aura, Equipment, or Fortification to the
// object or player it's already attached to, the effect does nothing." "{1}: Attach this
// Equipment to target creature you control" aimed at the creature it is on: no event, no new
// timestamp.
#[test]
fn cr_701_3b_attaching_to_what_it_is_already_on_does_nothing() {
    let plate = equipment(
        "Test Plate",
        "1",
        "A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature.YouCtrl | SpellDescription$ Text.",
        "{1}: Attach this Equipment to target creature you control.",
    );
    let mut sc = scenario(&[plate]);
    lands(&mut sc, P0, 1);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let plate = sc.card(P0, Zone::Battlefield, "Test Plate");
    sc.attach(plate, bear);
    let mut s = Script::new(sc.build());
    let before = s.st.object(plate).timestamp;
    s.activate("Test Plate").target_object(bear).pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, plate), Some(bear));
    assert_eq!(attach_events(&s), 0);
    assert_eq!(s.st.object(plate).timestamp, before);
}

// CR 701.3b: "If an effect tries to attach an object that isn't an Aura, Equipment, or
// Fortification to another object or player, the effect does nothing and the first object
// doesn't move." "Whenever an enchantment you control enters, create a 1/1 Soldier token,
// then attach that enchantment to it": an Aura moves onto the token; an enchantment that
// isn't one stays where it is.
#[test]
fn cr_701_3b_only_an_aura_or_equipment_is_attached() {
    let chosen = creature(
        "Test Chosen",
        "Cat",
        "3/3",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Enchantment.YouCtrl | TriggerZones$ Battlefield | Execute$ TrigToken | TriggerDescription$ Text.\n\
         SVar:TrigToken:DB$ Token | TokenScript$ w_1_1_test_soldier | TokenOwner$ You | RememberTokens$ True | SubAbility$ DBAttach\n\
         SVar:DBAttach:DB$ Attach | Object$ TriggeredCardLKICopy | Defined$ Remembered | SubAbility$ DBCleanup\n\
         SVar:DBCleanup:DB$ Cleanup | ClearRemembered$ True",
    );
    let aura = card(
        "Test Blessing",
        "W",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.",
        "Enchant creature",
    );
    let plain = card("Test Altar", "W", "Enchantment", "", "Text.");
    let mut sc = scenario(&[chosen, aura, plain]);
    lands(&mut sc, P0, 2);
    sc.card(P0, Zone::Battlefield, "Test Chosen");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Blessing", "Test Altar"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Blessing").target_object(bear).pay();
    resolve_all(&mut s);
    let blessing = on_battlefield(&s, "Test Blessing")[0];
    let tokens = on_battlefield(&s, "Test Soldier Token");
    assert_eq!(tokens.len(), 1);
    assert_eq!(
        attached(&s, blessing),
        Some(tokens[0]),
        "moved onto the token"
    );
    assert_eq!(chars(&s.st, tokens[0]).power, Some(3));
    s.cast("Test Altar").pay();
    resolve_all(&mut s);
    let altar = on_battlefield(&s, "Test Altar")[0];
    assert_eq!(on_battlefield(&s, "Test Soldier Token").len(), 2);
    assert_eq!(attached(&s, altar), None, "not an Aura: it doesn't move");
    assert_eq!(
        s.count(|e| matches!(e, Event::Attached { aura, .. } if *aura == altar)),
        0,
        "never attached, not even for a moment"
    );
}

// CR 303.4j: "If an effect attempts to attach an Aura on the battlefield to an object or
// player it can't legally enchant, the Aura doesn't move." CR 702.5a: the enchant ability
// "restricts … what an Aura can enchant". "Enchant creature you control" with "{1}: Attach
// this Aura to target creature": to an opponent's creature it doesn't move; to another
// creature you control it does.
#[test]
fn cr_303_4j_an_aura_moves_only_to_what_it_can_enchant() {
    let aura = card(
        "Test Mantle",
        "W",
        "Enchantment Aura",
        "K:Enchant:Creature.YouCtrl:creature you control\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.\n\
         A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature | SpellDescription$ Text.",
        "Enchant creature you control\n{1}: Attach this Aura to target creature.",
    );
    let mut sc = scenario(&[aura]);
    lands(&mut sc, P0, 2);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let lord = sc.card(P0, Zone::Battlefield, "Test Lord");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Other Bear");
    let mantle = sc.card(P0, Zone::Battlefield, "Test Mantle");
    sc.attach(mantle, bear);
    let mut s = Script::new(sc.build());
    s.activate("Test Mantle").target_object(theirs).pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, mantle), Some(bear), "303.4j");
    s.activate("Test Mantle").target_object(lord).pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, mantle), Some(lord));
    assert_eq!(chars(&s.st, lord).power, Some(4));
    assert_eq!(chars(&s.st, bear).power, Some(2));
}

// CR 115.10a: "Just because an object or player is being affected by a spell or ability
// doesn't make that object or player a target of that spell or ability." CR 115.1b: "An
// Aura permanent doesn't target anything." "Whenever a creature an opponent controls
// enters, attach this Aura to it": a creature with hexproof and ward gets it — hexproof
// stops only targeting, and ward (a "becomes the target" trigger) doesn't trigger.
#[test]
fn cr_115_10a_an_untargeted_attach_ignores_hexproof_and_ward() {
    let aura = card(
        "Test Prison",
        "W",
        "Enchantment Aura",
        "K:Enchant:Creature\n\
         S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ -1 | Description$ Text.\n\
         T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Creature.OppCtrl | TriggerZones$ Battlefield | Execute$ TrigAttach | TriggerDescription$ Text.\n\
         SVar:TrigAttach:DB$ Attach | Defined$ TriggeredCardLKICopy",
        "Enchant creature\nWhenever a creature an opponent controls enters, attach this Aura to that creature.",
    );
    let warded = card(
        "Test Warded Ghost",
        "1",
        "Creature Spirit",
        "PT:2/2\nK:Hexproof\nK:Ward:2",
        "Hexproof\nWard {2}",
    );
    let mut sc = scenario(&[aura, warded]);
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let prison = sc.card(P0, Zone::Battlefield, "Test Prison");
    sc.attach(prison, bear);
    sc.cards(P1, Zone::Battlefield, &["Plains"]);
    sc.card(P1, Zone::Hand, "Test Warded Ghost");
    sc.turn(P1, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Warded Ghost").pay();
    resolve_all(&mut s);
    let ghost = on_battlefield(&s, "Test Warded Ghost")[0];
    assert_eq!(attached(&s, prison), Some(ghost));
    assert_eq!(
        s.count(|e| matches!(e, Event::Triggered { source, .. } if *source == ghost)),
        0,
        "ward doesn't trigger"
    );
}

// CR 702.92a: "Living weapon … means 'When this Equipment enters, create a 0/0 black
// Phyrexian Germ creature token, then attach this Equipment to it.'" The 0/0 Germ is
// equipped before the state-based actions see it (it gets +1/+1 and lives).
#[test]
fn cr_702_92a_living_weapon() {
    let husk = equipment(
        "Test Husk",
        "1",
        "K:Living Weapon\nK:Equip:2",
        "Living weapon\nEquip {2}",
    );
    let mut sc = scenario(&[husk]);
    lands(&mut sc, P0, 1);
    sc.card(P0, Zone::Hand, "Test Husk");
    let mut s = Script::new(sc.build());
    s.cast("Test Husk").pay();
    resolve_all(&mut s);
    let husk = on_battlefield(&s, "Test Husk")[0];
    let germs = on_battlefield(&s, "Phyrexian Germ Token");
    assert_eq!(germs.len(), 1, "it lives");
    assert_eq!(attached(&s, husk), Some(germs[0]));
    assert_eq!(chars(&s.st, germs[0]).power, Some(1));
}

// CR 702.163a: "For Mirrodin! … means 'When this Equipment enters, create a 2/2 red Rebel
// creature token, then attach this Equipment to it.'"
#[test]
fn cr_702_163a_for_mirrodin() {
    let blade = equipment(
        "Test Rebel Blade",
        "1",
        "K:For Mirrodin\nK:Equip:2",
        "For Mirrodin!\nEquip {2}",
    );
    let mut sc = scenario(&[blade]);
    lands(&mut sc, P0, 1);
    sc.card(P0, Zone::Hand, "Test Rebel Blade");
    let mut s = Script::new(sc.build());
    s.cast("Test Rebel Blade").pay();
    resolve_all(&mut s);
    let blade = on_battlefield(&s, "Test Rebel Blade")[0];
    let rebels = on_battlefield(&s, "Rebel Token");
    assert_eq!(rebels.len(), 1);
    assert_eq!(attached(&s, blade), Some(rebels[0]));
    assert_eq!(chars(&s.st, rebels[0]).power, Some(3));
}

// CR 301.5c: "An Equipment can't equip more than one creature. If a spell or ability would
// cause an Equipment to equip more than one creature, the Equipment's controller chooses
// which creature it equips." Living weapon under a token doubler makes two Germs: the
// Equipment's controller chooses (`ChoiceKind::AuraHost`, the Germs offered); the other Germ
// dies (CR 704.5f).
#[test]
fn cr_301_5c_one_of_two_germs_is_chosen() {
    let husk = equipment("Test Husk", "1", "K:Living Weapon", "Living weapon");
    let doubler = card(
        "Test Doubling Season",
        "1",
        "Enchantment",
        "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceToken | Type$ Amount",
        "Text.",
    );
    let mut sc = scenario(&[husk, doubler]);
    lands(&mut sc, P0, 1);
    sc.card(P0, Zone::Battlefield, "Test Doubling Season");
    sc.card(P0, Zone::Hand, "Test Husk");
    let mut s = Script::new(sc.build());
    s.cast("Test Husk").pay();
    drive_until(&mut s, |s| s.kind() == ChoiceKind::AuraHost);
    assert_eq!(s.who(), P0);
    let germs = on_battlefield(&s, "Phyrexian Germ Token");
    assert_eq!(germs.len(), 2);
    let offered: Vec<ObjectId> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            _ => None,
        })
        .collect();
    assert_eq!(offered, germs);
    let second = germs[1];
    s.pick("the second Germ", |_, o| {
        *o == OptionDesc::Card { card: second }
    });
    resolve_all(&mut s);
    let husk = on_battlefield(&s, "Test Husk")[0];
    assert_eq!(attached(&s, husk), Some(second));
    assert_eq!(on_battlefield(&s, "Phyrexian Germ Token"), vec![second]);
}

/// A token replacement effect of an enchantment (D-073): `R:` parameters, then the
/// `ReplaceWith$` record.
fn token_effect(name: &str, valid: &str, with: &str) -> String {
    card(
        name,
        "1",
        "Enchantment",
        &format!(
            "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ {valid} | ReplaceWith$ Repl | Description$ Text.\n\
             SVar:Repl:{with}"
        ),
        "Text.",
    )
}

/// The cards the pending host choice offers.
fn hosts_offered(s: &Script) -> Vec<ObjectId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            _ => None,
        })
        .collect()
}

/// Cast Test Husk (living weapon) with the cards `effects` in the catalog and the permanents
/// `names` on the battlefield.
fn husk_with(effects: &[String], names: &[&str]) -> Script {
    let husk = equipment("Test Husk", "1", "K:Living Weapon", "Living weapon");
    let mut all = vec![husk];
    all.extend(effects.iter().cloned());
    let mut sc = scenario(&all);
    lands(&mut sc, P0, 1);
    for n in names {
        sc.card(P0, Zone::Battlefield, n);
    }
    sc.card(P0, Zone::Hand, "Test Husk");
    let mut s = Script::new(sc.build());
    s.cast("Test Husk").pay();
    s
}

// CR 701.3a: "An Aura, Equipment, or Fortification can't be attached to an object or player
// it couldn't enchant, equip, or fortify." Only the objects it may be attached to are
// offered (D-114). Living weapon with "create those tokens plus a Food" (D-073): the Germ and
// the Food are "it", only the Germ can be equipped — no question, the Germ gets it.
#[test]
fn cr_701_3a_one_legal_host_among_those_named_is_no_question() {
    let took = token_effect(
        "Test Took",
        "Card.YouCtrl",
        "DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ c_a_test_food",
    );
    let mut s = husk_with(&[took], &["Test Took"]);
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::AuraHost
            || (s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority)
    });
    assert_ne!(s.kind(), ChoiceKind::AuraHost, "nothing to choose");
    let husk = on_battlefield(&s, "Test Husk")[0];
    let germs = on_battlefield(&s, "Phyrexian Germ Token");
    assert_eq!(on_battlefield(&s, "Test Food Token").len(), 1);
    assert_eq!(germs.len(), 1);
    assert_eq!(attached(&s, husk), Some(germs[0]));
}

// CR 301.5c with some of the named objects illegal: two Germs and a Food (a doubler and "plus
// a Food"): the question offers the two Germs only.
#[test]
fn cr_301_5c_the_question_offers_only_legal_hosts() {
    let took = token_effect(
        "Test Took",
        "Card.YouCtrl",
        "DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ c_a_test_food",
    );
    let doubler = token_effect(
        "Test Doubling Season",
        "Card.YouCtrl",
        "DB$ ReplaceToken | Type$ Amount",
    );
    let mut s = husk_with(&[took, doubler], &["Test Took", "Test Doubling Season"]);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::AuraHost);
    let germs = on_battlefield(&s, "Phyrexian Germ Token");
    assert_eq!(germs.len(), 2);
    assert!(!on_battlefield(&s, "Test Food Token").is_empty());
    assert_eq!(hosts_offered(&s), germs, "the Germs, not the Food");
    let first = germs[0];
    s.pick("a Germ", |_, o| *o == OptionDesc::Card { card: first });
    resolve_all(&mut s);
    let husk = on_battlefield(&s, "Test Husk")[0];
    assert_eq!(attached(&s, husk), Some(first));
}

// CR 701.3b: with nothing it may be attached to, nothing is asked and it doesn't move.
// CR 614.6 / D-073: the Germ's creation replaced by a Food's — "it" is the token really
// created (the Food), which an Equipment can't equip.
#[test]
fn cr_701_3b_no_legal_host_nothing_is_asked() {
    let fooder = token_effect(
        "Test Fooding",
        "Card.YouCtrl",
        "DB$ ReplaceToken | Type$ ReplaceToken | TokenScript$ c_a_test_food",
    );
    let took = token_effect(
        "Test Took",
        "Card.YouCtrl",
        "DB$ ReplaceToken | Type$ AddToken | Amount$ 1 | TokenScript$ c_a_test_food",
    );
    // Two objects named (two Foods), neither legal.
    let mut s = husk_with(&[fooder, took], &["Test Fooding", "Test Took"]);
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::AuraHost
            || (s.st.stack.is_empty() && s.kind() == ChoiceKind::Priority)
    });
    assert_ne!(s.kind(), ChoiceKind::AuraHost);
    assert!(on_battlefield(&s, "Phyrexian Germ Token").is_empty());
    assert_eq!(on_battlefield(&s, "Test Food Token").len(), 2);
    let husk = on_battlefield(&s, "Test Husk")[0];
    assert_eq!(attached(&s, husk), None);
    assert_eq!(attach_events(&s), 0);
}

// CR 614.6: "If an event is replaced, it never happens. A modified event occurs instead."
// Living weapon whose Germ is replaced by a 4/4 Angel (D-073 `ReplaceTokens`): the
// instruction created the Angel, so "attach this Equipment to it" attaches it to the Angel.
#[test]
fn cr_614_6_a_replaced_germ_attach_goes_to_the_token_created() {
    let visitation = token_effect(
        "Test Visitation",
        "Creature.YouCtrl",
        "DB$ ReplaceToken | Type$ ReplaceToken | TokenScript$ w_4_4_test_angel",
    );
    let mut s = husk_with(&[visitation], &["Test Visitation"]);
    resolve_all(&mut s);
    assert!(on_battlefield(&s, "Phyrexian Germ Token").is_empty());
    let angels = on_battlefield(&s, "Test Angel Token");
    assert_eq!(angels.len(), 1);
    let husk = on_battlefield(&s, "Test Husk")[0];
    assert_eq!(attached(&s, husk), Some(angels[0]));
}

// CR 701.3a with two targets: "Attach target Equipment you control to target creature you
// control" (Forge: a `Pump` that pumps nothing carries the first target, the `Attach` names
// it `Object$ ParentTarget`). CR 301.5d: control of the Equipment doesn't change.
#[test]
fn cr_701_3a_attach_target_equipment_to_target_creature() {
    let windwalker = creature(
        "Test Windwalker",
        "Human Wizard",
        "2/3",
        "A:AB$ Pump | Cost$ T | ValidTgts$ Equipment.YouCtrl | TgtPrompt$ Select target Equipment you control | SubAbility$ DBAttach | StackDescription$ None | SpellDescription$ Text.\n\
         SVar:DBAttach:DB$ Attach | Object$ ParentTarget | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Select target creature you control",
    );
    let windwalker = windwalker.replace(
        "Oracle:Text.",
        "Oracle:{T}: Attach target Equipment you control to target creature you control.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:3", "Equip {3}");
    let mut sc = scenario(&[windwalker, plate]);
    sc.card(P0, Zone::Battlefield, "Test Windwalker");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let lord = sc.card(P0, Zone::Battlefield, "Test Lord");
    let plate = sc.card(P0, Zone::Battlefield, "Test Plate");
    sc.attach(plate, bear);
    let mut s = Script::new(sc.build());
    let text =
        card_model::describe::rules_text(s.st.card_def(on_battlefield(&s, "Test Windwalker")[0]));
    assert_eq!(
        text[0],
        "{T}: Attach target Equipment you control to target creature you control."
    );
    s.activate("Test Windwalker")
        .target_object(plate)
        .target_object(lord);
    resolve_all(&mut s);
    assert_eq!(attached(&s, plate), Some(lord));
    assert_eq!(chars(&s.st, plate).controller, P0);
}

// "Whenever an Equipment you control enters, you may attach it to target creature you
// control" (Forge: `Object$ TriggeredCardLKICopy`): declined, it stays unattached;
// accepted, it is attached.
#[test]
fn you_may_attach_the_entering_equipment_to_target_creature() {
    let aid = card(
        "Test Aid",
        "W",
        "Enchantment",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Equipment+YouCtrl | TriggerZones$ Battlefield | Execute$ TrigAttach | OptionalDecider$ You | TriggerDescription$ Text.\n\
         SVar:TrigAttach:DB$ Attach | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Target creature you control | Object$ TriggeredCardLKICopy",
        "Whenever an Equipment you control enters, you may attach it to target creature you control.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:3", "Equip {3}");
    for accept in [false, true] {
        let mut sc = scenario(&[aid.clone(), plate.clone()]);
        lands(&mut sc, P0, 1);
        sc.card(P0, Zone::Battlefield, "Test Aid");
        let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
        sc.card(P0, Zone::Hand, "Test Plate");
        let mut s = Script::new(sc.build());
        s.cast("Test Plate").pay().pass_all();
        drive_until(&mut s, |s| {
            matches!(
                s.kind(),
                ChoiceKind::ChooseTargets { .. } | ChoiceKind::MayAbility
            )
        });
        if matches!(s.kind(), ChoiceKind::ChooseTargets { .. }) {
            s.target_object(bear);
        }
        drive_until(&mut s, |s| s.kind() == ChoiceKind::MayAbility);
        let answer = if accept {
            OptionDesc::Accept
        } else {
            OptionDesc::Decline
        };
        s.pick("may", |_, o| *o == answer);
        resolve_all(&mut s);
        let plate = on_battlefield(&s, "Test Plate")[0];
        assert_eq!(
            attached(&s, plate),
            accept.then_some(bear),
            "accept: {accept}"
        );
    }
}

// "You may return target Equipment card from your graveyard to the battlefield. If you do,
// you may attach it to this creature" (Forge: `Object$ Targeted | Defined$ Self |
// Optional$ True` after the move): the card that returned is "it" (CR 400.7j).
#[test]
fn attach_the_returned_equipment_to_this_creature() {
    let survivor = creature(
        "Test Survivor",
        "Human Soldier",
        "4/6",
        "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigChangeZone | OptionalDecider$ You | TriggerDescription$ Text.\n\
         SVar:TrigChangeZone:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | ValidTgts$ Equipment.YouCtrl | SubAbility$ DBAttach\n\
         SVar:DBAttach:DB$ Attach | Object$ Targeted | Defined$ Self | Optional$ True",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:When this creature enters, you may return target Equipment card from your graveyard to the battlefield. If you do, you may attach it to this creature.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:3", "Equip {3}");
    // The second "may" (`Optional$`) accepted or declined.
    for attach in [true, false] {
        let mut sc = scenario(&[survivor.clone(), plate.clone()]);
        lands(&mut sc, P0, 1);
        let card = sc.card(P0, Zone::Graveyard, "Test Plate");
        sc.card(P0, Zone::Hand, "Test Survivor");
        let mut s = Script::new(sc.build());
        s.cast("Test Survivor").pay().pass_all();
        drive_until(&mut s, |s| {
            matches!(s.kind(), ChoiceKind::ChooseTargets { .. })
        });
        s.target_object(card);
        for answer in [
            OptionDesc::Accept,
            if attach {
                OptionDesc::Accept
            } else {
                OptionDesc::Decline
            },
        ] {
            drive_until(&mut s, |s| s.kind() == ChoiceKind::MayAbility);
            s.pick("may", |_, o| *o == answer);
        }
        resolve_all(&mut s);
        let plate = on_battlefield(&s, "Test Plate")[0];
        let survivor = on_battlefield(&s, "Test Survivor")[0];
        assert_eq!(
            attached(&s, plate),
            attach.then_some(survivor),
            "attach: {attach}"
        );
    }
}

// Forge's `AttachEffect`: with `Defined$`, the record's own targets are what is attached
// (`ValidTgts$ Equipment.YouCtrl | Object$ Targeted | Defined$ Self`: "{0}: Attach target
// Equipment you control to this creature") — not what it is attached to.
#[test]
fn the_targets_are_the_attachments_when_defined_names_the_host() {
    let collector = creature(
        "Test Collector",
        "Ogre Warrior",
        "3/2",
        "A:AB$ Attach | Cost$ 0 | ValidTgts$ Equipment.YouCtrl | TgtPrompt$ Select target Equipment you control | Object$ Targeted | Defined$ Self | SorcerySpeed$ True | SpellDescription$ Text.",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:{0}: Attach target Equipment you control to this creature. Activate only as a sorcery.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:3", "Equip {3}");
    let mut sc = scenario(&[collector, plate]);
    let collector = sc.card(P0, Zone::Battlefield, "Test Collector");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let plate = sc.card(P0, Zone::Battlefield, "Test Plate");
    sc.attach(plate, bear);
    let mut s = Script::new(sc.build());
    assert_eq!(
        card_model::describe::rules_text(s.st.card_def(collector))[0],
        "{0}: Attach target Equipment you control to this creature. Activate only as a sorcery."
    );
    s.activate("Test Collector");
    assert_eq!(offered(&s), vec![plate], "the target is the Equipment");
    s.target_object(plate);
    resolve_all(&mut s);
    assert_eq!(attached(&s, plate), Some(collector));
}

// "At the beginning of combat on your turn, attach up to one target Equipment you control to
// this creature" (Forge: `TargetMin$ 0 | TargetMax$ 1 | Object$ ThisTargetedCard | Defined$
// Self`): with no target chosen nothing happens (CR 115.1, 601.2c: "up to one").
#[test]
fn up_to_one_target_equipment_left_unchosen_attaches_nothing() {
    let catcher = creature(
        "Test Catcher",
        "Human Soldier",
        "4/4",
        "T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ DBAttach | TriggerDescription$ Text.\n\
         SVar:DBAttach:DB$ Attach | ValidTgts$ Equipment.YouCtrl | TargetMin$ 0 | TargetMax$ 1 | TgtPrompt$ Select up to one target Equipment you control | Object$ ThisTargetedCard | Defined$ Self",
    )
    .replace(
        "Oracle:Text.",
        "Oracle:At the beginning of combat on your turn, attach up to one target Equipment you control to this creature.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:3", "Equip {3}");
    for choose in [false, true] {
        let mut sc = scenario(&[catcher.clone(), plate.clone()]);
        let catcher = sc.card(P0, Zone::Battlefield, "Test Catcher");
        let plate = sc.card(P0, Zone::Battlefield, "Test Plate");
        let mut s = Script::new(sc.build());
        drive_until(&mut s, |s| {
            matches!(s.kind(), ChoiceKind::ChooseTargets { .. })
        });
        if choose {
            s.target_object(plate);
        } else {
            s.respond(Response::Pick(Vec::new()));
        }
        resolve_all(&mut s);
        assert_eq!(
            attached(&s, plate),
            choose.then_some(catcher),
            "chosen: {choose}"
        );
    }
}

// CR 301.5d: "An Equipment's controller is separate from the equipped creature's
// controller; the two need not be the same." CR 301.5b: "Spells and other abilities may also
// attach an Equipment to a creature." "Attach target Equipment to target creature" puts your
// Equipment on an opponent's creature: it stays yours, stays attached through the state
// check (704.5n: the creature is a legal one), and your equip still offers only creatures
// you control (702.6a).
#[test]
fn cr_301_5d_your_equipment_on_an_opponents_creature_stays_yours() {
    let theft = card(
        "Test Theft",
        "R",
        "Instant",
        "A:SP$ Pump | ValidTgts$ Equipment | TgtPrompt$ Select target Equipment | SubAbility$ DBAttach | StackDescription$ None | SpellDescription$ Text.\n\
         SVar:DBAttach:DB$ Attach | Object$ ParentTarget | ValidTgts$ Creature | TgtPrompt$ Select target creature",
        "Attach target Equipment to target creature.",
    );
    let plate = equipment("Test Plate", "1", "K:Equip:1", "Equip {1}");
    let mut sc = scenario(&[theft, plate]);
    sc.cards(P0, Zone::Battlefield, &["Mountain", "Plains"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Other Bear");
    let plate = sc.card(P0, Zone::Battlefield, "Test Plate");
    sc.attach(plate, bear);
    sc.card(P0, Zone::Hand, "Test Theft");
    let mut s = Script::new(sc.build());
    // D-113 runs one instruction once per target of *one* target word; "attach target
    // Equipment to target creature" is two target words of one instruction: one attach of
    // the first target to the second, not split.
    let theft = s.find(P0, Zone::Hand, "Test Theft").expect("in hand");
    let def = s.st.card_def(theft).clone();
    let card_model::AbilityDef::Spell(card_model::Body::Effect(m)) = &def.abilities[0] else {
        panic!("a spell: {def:?}")
    };
    assert_eq!(m.targets.len(), 2);
    let e = format!("{:?}", m.effect);
    assert_eq!(e.matches("Attach {").count(), 1, "{e}");
    assert!(
        e.contains("Attach { what: Target(0), to: Target(1) }"),
        "{e}"
    );
    s.cast("Test Theft")
        .target_object(plate)
        .target_object(theirs)
        .pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, plate), Some(theirs));
    assert_eq!(chars(&s.st, plate).controller, P0);
    assert_eq!(chars(&s.st, theirs).controller, P1);
    assert_eq!(chars(&s.st, theirs).power, Some(3));
    s.activate("Test Plate");
    assert_eq!(offered(&s), vec![bear], "equip: a creature you control");
}

// ---------------------------------------------------------------------------------------
// Equip with a quality (702.6c, 702.6d).

// CR 702.6c: "These equip abilities may legally target only a creature that's controlled
// by the player activating the ability and that has the chosen quality. Additional
// restrictions for an equip ability don't restrict what the Equipment may be attached
// to." CR 702.6d: "If a permanent has multiple equip abilities, any of its equip abilities
// may be activated." "Equip legendary creature {1}" offers only legendary creatures you
// control; plain "Equip {2}" any creature you control — and the Equipment stays on a
// nonlegendary one.
#[test]
fn cr_702_6c_equip_legendary_creature() {
    let blade = equipment(
        "Test Reforged",
        "1",
        "K:Equip:1:Creature.Legendary+YouCtrl:legendary creature\nK:Equip:2",
        "Equip legendary creature {1}\nEquip {2}",
    );
    let mut sc = scenario(&[blade]);
    lands(&mut sc, P0, 3);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let lord = sc.card(P0, Zone::Battlefield, "Test Lord");
    let their_lord = sc.card(P1, Zone::Battlefield, "Test Lord");
    let blade = sc.card(P0, Zone::Battlefield, "Test Reforged");
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(blade).clone();
    let text = card_model::describe::rules_text(&def);
    assert!(text.contains(
        &"{1}: Attach this Equipment to target legendary creature you control. Activate only as a sorcery."
            .to_string()
    ), "{text:?}");
    // The legendary-only equip (the first one offered).
    let restricted = s
        .options()
        .iter()
        .position(|o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == blade))
        .expect("equip offered");
    s.respond(Response::Pick(vec![restricted]));
    assert_eq!(
        offered(&s),
        vec![lord],
        "not the bear, not theirs ({their_lord:?})"
    );
    s.target_object(lord).pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, blade), Some(lord));
    // The other equip may put it on the bear, where it stays.
    let plain = s
        .options()
        .iter()
        .rposition(|o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == blade))
        .expect("equip offered");
    s.respond(Response::Pick(vec![plain]));
    assert!(offered(&s).contains(&bear));
    s.target_object(bear).pay();
    resolve_all(&mut s);
    assert_eq!(attached(&s, blade), Some(bear));
}

// CR 702.6c: "equip [quality] creature" targets a *creature* with the quality. Forge writes
// "Equip Wizard" as `Wizard.YouCtrl`; a noncreature Wizard (a Kindred artifact) is not a
// legal target. A flavor word before it has no rules meaning (CR 207.2d).
#[test]
fn cr_702_6c_equip_wizard_means_a_wizard_creature() {
    let staff = equipment(
        "Test Staff",
        "1",
        "K:Equip:1:Wizard.YouCtrl:Wizard:Flavor Test Words",
        "Test Words — Equip Wizard {1}",
    );
    let wizard = creature("Test Wizard", "Human Wizard", "1/1", "");
    let trinket = card(
        "Test Wizard Trinket",
        "1",
        "Kindred Artifact Wizard",
        "",
        "Text.",
    );
    let mut sc = scenario(&[staff, wizard, trinket]);
    lands(&mut sc, P0, 1);
    let wizard = sc.card(P0, Zone::Battlefield, "Test Wizard");
    let trinket = sc.card(P0, Zone::Battlefield, "Test Wizard Trinket");
    sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.card(P0, Zone::Battlefield, "Test Staff");
    let mut s = Script::new(sc.build());
    s.activate("Test Staff");
    assert_eq!(offered(&s), vec![wizard], "not {trinket:?}, not the bear");
}

// D-1375. Red or white includes both and doesn't exclude other colors.
// All creature types includes Villain even with no printed Villain subtype.
#[test]
fn cr_700_16_worthy_is_required_until_the_equip_resolves() {
    let gear = equipment(
        "Test Crest",
        "1",
        "K:Equip:1:Creature.YouCtrl+Worthy:worthy creature you control",
        "Equip worthy {1}",
    );
    let hero = |name, cost| card(name, cost, "Legendary Creature Knight", "PT:2/2", "Text.");
    let fixtures = [
        gear,
        hero("Test Dawn", "W"),
        hero("Test Dusk", "R"),
        hero("Test Rainbow", "W U R"),
        hero("Test Tide", "U"),
        card(
            "Test Bandit",
            "R",
            "Legendary Creature Villain",
            "PT:2/2",
            "Text.",
        ),
        card(
            "Test Mask",
            "W",
            "Legendary Creature Shapeshifter",
            "PT:2/2\nK:Changeling",
            "Changeling",
        ),
        card("Test Guard", "W", "Creature Knight", "PT:2/2", "Text."),
        card(
            "Test Wash",
            "0",
            "Instant",
            "A:SP$ Animate | ValidTgts$ Creature | Power$ 1 | Toughness$ 1 | Types$ Frog | RemoveCreatureTypes$ True | Colors$ Blue | OverwriteColors$ True | SpellDescription$ Text.",
            "Text.",
        ),
    ];
    for in_response in [false, true] {
        let mut sc = scenario(&fixtures);
        lands(&mut sc, P0, 1);
        let gear = sc.card(P0, Zone::Battlefield, "Test Crest");
        let dawn = sc.card(P0, Zone::Battlefield, "Test Dawn");
        let dusk = sc.card(P0, Zone::Battlefield, "Test Dusk");
        let rainbow = sc.card(P0, Zone::Battlefield, "Test Rainbow");
        sc.cards(
            P0,
            Zone::Battlefield,
            &[
                "Test Tide",
                "Test Bandit",
                "Test Mask",
                "Test Guard",
                "Test Lord",
            ],
        );
        sc.card(P1, Zone::Battlefield, "Test Dusk");
        sc.card(P0, Zone::Hand, "Test Wash");
        let mut s = Script::new(sc.build());
        s.activate("Test Crest");
        assert_eq!(offered(&s), vec![dawn, dusk, rainbow]);
        s.target_object(dawn).pay();
        if !in_response {
            resolve_all(&mut s);
            assert_eq!(attached(&s, gear), Some(dawn));
        }
        s.cast("Test Wash").target_object(dawn);
        resolve_all(&mut s);
        assert_eq!(attached(&s, gear), (!in_response).then_some(dawn));
    }
}

// ---------------------------------------------------------------------------------------
// What doesn't compile (invariant 15: named blockers).

#[test]
fn attach_shapes_not_built_are_named() {
    let with = |body: &str| card("Test Unbuilt", "1", "Artifact Equipment", body, "Text.");
    let cases = [
        (
            "A:AB$ Attach | Cost$ 1 | Choices$ Creature.YouCtrl | Object$ Self | SpellDescription$ Text.",
            "Attach:Choices",
        ),
        (
            "A:AB$ Attach | Cost$ 1 | Object$ Self | Chooser$ TriggeredCardController | Defined$ Remembered | SpellDescription$ Text.",
            "Attach:Chooser",
        ),
        (
            "A:AB$ Attach | Cost$ 1 | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 2 | SpellDescription$ Text.",
            "targets:several for Attach",
        ),
        // The target count is for a different set of permanents.
        (
            "A:AB$ Attach | Cost$ 1 | ValidTgts$ Equipment | TargetMin$ 0 | TargetMax$ MaxTargets | Object$ Targeted | Defined$ Self | SpellDescription$ Text.\nSVar:MaxTargets:Count$Valid Creature",
            "param:target.TargetMin",
        ),
        (
            "K:Equip:1:Planeswalker.Legendary+YouCtrl:legendary planeswalker",
            "kw:Equip planeswalker",
        ),
        ("K:Equip:2:::ReduceCost$ X:Text", "kw:Equip ReduceCost"),
        (
            "K:Equip:1:Creature.YouCtrl+Worthy+Blue:blue worthy creature",
            "filter:two colors",
        ),
        (
            "K:Equip:1:Creature.YouCtrl+Blue+Worthy:blue worthy creature",
            "filter:.Worthy",
        ),
        (
            "K:Equip:2:Creature.YouCtrl+Artifact,Artifact.YouCtrl:artifact",
            "kw:Equip quality",
        ),
    ];
    for (body, blocker) in cases {
        let b = forge_test_blockers(&with(body));
        assert!(b.iter().any(|x| x == blocker), "{body}: {b:?}");
    }
}
