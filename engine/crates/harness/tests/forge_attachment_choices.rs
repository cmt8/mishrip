//! D-2532. The link follows the Equipment, not its host or a copy.
use card_model::{AbilityDef, ChoiceOf, Trigger, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    frames::{ApplyFrame, Frame},
    layers::chars,
    replacement::{MoveCause, Proposed},
    stack::Target,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GEAR: &str = "Test Borrowed Badge";
const FOX: &str = "Test Ginger Vixen";
const OWL: &str = "Test Wind Owl";
const BADGE: &str = "Name:Test Borrowed Badge
ManaCost:1
Types:Artifact Equipment
K:Equip:0
R:Event$ Attached | ActiveZones$ Battlefield | ValidCard$ Card.Self | ValidTarget$ Creature | ReplaceWith$ Label
SVar:Label:DB$ NameCard | ValidCards$ Creature | Defined$ You | SubAbility$ Tribe
SVar:Tribe:DB$ ChooseType | Type$ Creature | Defined$ You
S:Mode$ Continuous | AffectedDefined$ Equipped | Affected$ Creature | AddType$ ChosenType | SetName$ ChosenName | RemoveCreatureTypes$ True | AddKeyword$ Ward:1
S:Mode$ CantBlockBy | ValidAttacker$ Creature.EquippedBy
Oracle:Text.";
const HOST: &str =
    "Name:Test Ginger Vixen\nManaCost:1\nTypes:Artifact Creature Food Fox\nPT:1/3\nOracle:Text.";
const SKY: &str = "Name:Test Wind Owl\nManaCost:0\nTypes:Creature Bird\nPT:2/2\nOracle:Text.";
const ALL: &str = "Name:Test Wind Twin\nManaCost:0\nTypes:Creature Shapeshifter\nK:Changeling\nPT:2/2\nOracle:Changeling.";
const MOVE: &str = "Name:Test Call the Wardrobe
ManaCost:1
Types:Creature Spider
PT:1/3
T:Mode$ Phase | Phase$ BeginCombat | ValidPlayer$ You | Execute$ Move | TriggerZones$ Battlefield | OptionalDecider$ You
SVar:Move:DB$ Attach | Defined$ Targeted | ValidTgts$ Permanent,Player | Object$ Valid Aura.YouCtrl,Equipment.YouCtrl | Optional$ True
Oracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[BADGE, HOST, SKY, ALL, MOVE], &[]),
        2532,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 11);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}

fn name(g: &mut Script, choice: &str) {
    assert_eq!(g.kind(), ChoiceKind::ChooseCardName);
    assert!(
        !g.has(|_, o| matches!(o, OptionDesc::CardName{name} if name == GEAR || name == "Forest"))
    );
    g.pick(
        "creature card name",
        |_, o| matches!(o, OptionDesc::CardName{name} if name == choice),
    );
}

fn kind(g: &mut Script, choice: &str) {
    assert!(matches!(
        g.kind(),
        ChoiceKind::Choose {
            what: ChoiceOf::CreatureType,
            ..
        }
    ));
    g.pick(
        "independent type",
        |_, o| matches!(o,OptionDesc::CreatureType{name} if name.name()==choice),
    );
}

fn ward(g: &Script, id: ObjectId) -> usize {
    chars(&g.st, id)
        .abilities
        .iter()
        .filter(|&&id| {
            matches!(
                g.st.catalog.ability(id),
                AbilityDef::Triggered {
                    when: Trigger::Ward,
                    ..
                }
            )
        })
        .count()
}

#[test]
fn reattach_changes_both_choices_and_restores_each_old_host() {
    let mut sc = scene();
    let gear = sc.card(A, Battlefield, GEAR);
    let fox = sc.card(A, Battlefield, FOX);
    let other = sc.card(A, Battlefield, "Test Wind Twin");
    let mut game = Script::new(sc.build());
    let text = rules_text(game.st.card_def(gear)).join(" ");
    assert!(
        text.contains("last chosen name") && text.contains("can't be blocked"),
        "{text}"
    );
    game.activate(GEAR).target_object(fox).pass_all();
    // No copy of the chosen card is in either deck or on the battlefield.
    name(&mut game, OWL);
    assert_eq!(game.st.object(gear).attached_to, None);
    let mut saved = Script::new(load_json(&save_json(&game.st)).unwrap());
    for g in [&mut game, &mut saved] {
        kind(g, "Wolf");
        let c = chars(&g.st, fox);
        assert_eq!(c.name, OWL);
        assert!(c.has_subtype("Wolf") && c.has_subtype("Food"));
        assert!(!c.has_subtype("Bird") && !c.has_subtype("Fox"));
        assert_eq!(ward(g, fox), 1);
        for p in [A, B] {
            let v = engine_core::view::player_view(&g.st, p);
            let host = v.battlefield.iter().find(|o| o.id == fox).unwrap();
            assert_eq!(host.name, OWL);
            assert!(host.subtypes.iter().any(|t| t == "Wolf"));
            let item = v.battlefield.iter().find(|o| o.id == gear).unwrap();
            assert!(matches!(item.linked_choices.as_slice(), [
                engine_core::objects::LinkedValue::EquipmentIdentity { name:Some(id),kind }
            ] if g.st.catalog.get(*id).name == OWL && kind.name()=="Wolf"));
        }
        let stamp = g.st.object(gear).timestamp;
        g.activate(GEAR).target_object(fox).pass_all();
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert_eq!(g.st.object(gear).timestamp, stamp);
        assert_eq!(chars(&g.st, fox).name, OWL);
        g.activate(GEAR).target_object(other).pass_all();
        name(g, FOX);
        assert_eq!(chars(&g.st, fox).name, OWL);
        kind(g, "Snake");
        assert_eq!(g.st.object(gear).linked_choices.len(), 1);
        assert_eq!(ward(g, fox), 0);
        assert_eq!(chars(&g.st, fox).name, FOX);
        assert!(chars(&g.st, fox).has_subtype("Fox"));
        let c = chars(&g.st, other);
        assert!(!c.all_creature_types && c.has_subtype("Snake"));
        assert!(!c.has_subtype("Wolf") && !c.has_subtype("Shapeshifter"));
        assert_eq!(c.name, FOX);
        assert_eq!(ward(g, other), 1);
    }
    assert_eq!(game.st.state_hash(), saved.st.state_hash());
}

#[test]
fn simultaneous_badges_wait_until_both_names_and_types_have_been_chosen() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Call the Wardrobe");
    let first = sc.card(A, Battlefield, GEAR);
    let second = sc.card(A, Battlefield, GEAR);
    let host = sc.card(B, Battlefield, FOX);
    let mut g = Script::new(sc.build());
    g.pass_all().target_object(host).pass_all();
    assert_eq!(g.kind(), ChoiceKind::ChooseAttachments { host });
    g.respond(Response::Pick(vec![0, 1]));
    g.respond(Response::Order(vec![1, 0]));
    assert_eq!(g.decision().player, A);
    name(&mut g, OWL);
    kind(&mut g, "Bird");
    name(&mut g, "Test Wind Twin");
    assert_eq!(g.decision().player, A);
    for id in [first, second] {
        assert_eq!(g.st.object(id).attached_to, None);
        assert!(g.st.object(id).linked_choices.is_empty());
    }
    assert_eq!(chars(&g.st, host).name, FOX);
    let mut saved = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut saved] {
        kind(game, "Cat");
        for id in [first, second] {
            assert_eq!(game.st.object(id).attached_to, Some(host));
        }
        assert!(game.st.object(first).timestamp > game.st.object(second).timestamp);
        let c = chars(&game.st, host);
        assert_eq!(c.name, "Test Wind Twin");
        assert!(c.has_subtype("Cat") && c.has_subtype("Food") && !c.has_subtype("Bird"));
        assert_eq!(ward(game, host), 2);
    }
    assert_eq!(g.st.state_hash(), saved.st.state_hash());
}

fn entering(gear: ObjectId, host: ObjectId) -> Proposed {
    let mut event = Proposed::moving(gear, Battlefield, MoveCause::Resolve);
    let Proposed::Move { attach_to, .. } = &mut event else {
        unreachable!()
    };
    *attach_to = Some(Target::Object(host));
    event
}

#[test]
fn simultaneous_entering_gear_uses_apnap_and_the_prospective_controllers() {
    let mut sc = scene();
    let a = sc.card(A, Graveyard, GEAR);
    let b = sc.card(B, Graveyard, GEAR);
    let fox = sc.card(B, Battlefield, FOX);
    let bird = sc.card(A, Battlefield, OWL);
    let mut st = sc.build();
    let batch = ApplyFrame::new(&st, vec![entering(b, bird), entering(a, fox)]);
    st.frames.push(Frame::Apply(batch));
    let mut g = Script::new(st);
    assert_eq!(g.decision().player, A);
    name(&mut g, OWL);
    kind(&mut g, "Bat");
    assert_eq!(g.decision().player, B);
    assert!(g.st.still_there(a) && g.st.still_there(b));
    let mut resumed = Script::new(load_json(&save_json(&g.st)).unwrap());
    for game in [&mut g, &mut resumed] {
        name(game, FOX);
        kind(game, "Rat");
        for (p, host, chosen, ty) in [(A, fox, OWL, "Bat"), (B, bird, FOX, "Rat")] {
            let id = game.find(p, Battlefield, GEAR).unwrap();
            assert_eq!(game.st.object(id).attached_to, Some(host));
            let c = chars(&game.st, host);
            assert_eq!(c.name, chosen);
            assert!(c.has_subtype(ty));
        }
    }
    assert_eq!(g.st.state_hash(), resumed.st.state_hash());
}

#[test]
fn no_choice_or_link_for_an_illegal_attachment() {
    let mut sc = scene();
    let gear = sc.card(A, Graveyard, GEAR);
    let host = sc.card(B, Battlefield, "Forest");
    let mut st = sc.build();
    let batch = ApplyFrame::new(&st, vec![entering(gear, host)]);
    st.frames.push(Frame::Apply(batch));
    let g = Script::new(st);
    assert_eq!(g.kind(), ChoiceKind::Priority);
    let id = g.find(A, Battlefield, GEAR).unwrap();
    assert_eq!(g.st.object(id).attached_to, None);
    assert!(g.st.object(id).linked_choices.is_empty());
}

#[test]
fn reject_ambiguous_links_and_unsupported_scopes() {
    for (from, to) in [
        ("ValidCards$ Creature", "ValidCards$ Card"),
        ("ValidTarget$ Creature", "ValidTarget$ Permanent"),
        ("Type$ Creature", "Type$ Land"),
        ("Defined$ You", "Defined$ Opponent"),
        ("Defined$ You", "Defined$ You | Optional$ True"),
        ("RemoveCreatureTypes$ True", "RemoveCreatureTypes$ False"),
        ("ActiveZones$ Battlefield", "ActiveZones$ Graveyard"),
        (
            "ActiveZones$ Battlefield",
            "ActiveZones$ Battlefield | ValidCard$ Card.Self",
        ),
        ("AffectedDefined$ Equipped", "AffectedDefined$ Enchanted"),
        ("Artifact Equipment", "Artifact"),
    ] {
        let bad = BADGE.replacen(from, to, 1);
        assert_ne!(bad, BADGE);
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
    for prefix in ["R:", "S:Mode$ Continuous"] {
        let line = BADGE.lines().find(|s| s.starts_with(prefix)).unwrap();
        for replacement in [String::new(), format!("{line}\n{line}")] {
            let bad = BADGE.replace(line, &replacement);
            assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
        }
    }
}
