//! CR 701.42, 713. A pair of physical cards becomes a single permanent.
use card_model::{Color, Layout, color_identity, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIRST: &str = "Test Lunar Gate";
const SECOND: &str = "Test Lunar Herald";
const BOTH: &str = "Test Joined Being";
const GATE: &str = "Name:Test Lunar Gate\nManaCost:2 W\nTypes:Creature Angel\nPT:2/3\n\
T:Mode$ Phase | Phase$ End of Turn | IsPresent$ Card.Self+YouCtrl+YouOwn | IsPresent2$ Creature.YouCtrl+YouOwn+namedTest Lunar Herald | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Pair | TriggerDescription$ Text.\n\
SVar:Pair:DB$ Meld | Primary$ Test Lunar Gate | Secondary$ Test Lunar Herald | Name$ Test Joined Being\n\
MeldPair:Test Lunar Herald\nAlternateMode:Meld\nOracle:Text.\nALTERNATE\n\
Name:Test Joined Being\nManaCost:no cost\nTypes:Creature Angel\nPT:9/9\nK:Flying\nK:Haste\nOracle:Flying, haste";
const MATE: &str = "Name:Test Lunar Herald\nManaCost:1 W\nTypes:Creature Angel\nPT:2/2\nMeldPair:Test Lunar Gate\nAlternateMode:Meld\nOracle:Text.";
const BOUNCE: &str = "Name:Test Dismantling Gust\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Dismantling Bolt\nManaCost:0\nTypes:Instant\n\
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Test Dismantling Twin\nManaCost:0\nTypes:Instant\n\
A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

const BLINK: &str = "Name:Test Lunar Passage\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | RememberTargets$ True | SubAbility$ Restore | SpellDescription$ Text.\n\
SVar:Restore:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ Forget\n\
SVar:Forget:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
mod knowledge;
const TUCK: &str = "Name:Test Lunar Sleep\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene(first: &str) -> Scenario {
    let cat = forge_test_catalog(&[first, MATE, BOUNCE, DESTROY, COPY, BLINK, TUCK], &[]);
    let mut sc = Scenario::new(GameConfig::commander(2), cat, 693);
    sc.turn(A, Step::PostcombatMain);
    for player in [A, B] {
        sc.library(player, "Island", 12);
    }
    sc
}

fn joined(s: &mut Script) -> ObjectId {
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.turn.step, Step::End);
    s.pass_all();
    s.find(A, Battlefield, BOTH).expect("combined permanent")
}

#[test]
fn a_single_entry_has_only_the_combined_face_and_the_sum_of_both_mana_values() {
    let mut sc = scene(GATE);
    let x = sc.card(A, Battlefield, FIRST);
    let y = sc.card(A, Battlefield, SECOND);
    sc.card(A, Hand, "Test Dismantling Gust");
    let mut s = Script::new(sc.build());
    let def = s.st.card_def(x);
    assert_eq!(def.layout, Layout::Meld);
    assert_eq!(color_identity(def), [Color::White]);
    let text = rules_text(def).join(" ");
    assert!(
        text.contains("both own and control") && text.contains("meld them into Test Joined Being"),
        "{text}"
    );
    let first = s.st.object(x).card_instance;
    let second = s.st.object(y).card_instance;
    let id = joined(&mut s);
    assert_eq!(s.st.zones.battlefield, [id]);
    assert!(s.st.zones.exile.is_empty());
    assert_eq!(s.st.object(id).meld.unwrap().instance, second);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Exile,
                to: Battlefield,
                ..
            }
        )),
        1
    );
    assert_eq!(s.count(|e| matches!(e, Event::Melded { .. })), 1);
    let c = chars(&s.st, id);
    assert_eq!(
        (c.power, c.toughness, c.mana_value()),
        (Some(9), Some(9), 5)
    );
    assert!(c.mana_cost.is_none());
    let json = save_json(&s.st);
    s.st = load_json(&json).unwrap();
    assert_eq!(save_json(&s.st), json);
    s.cast("Test Dismantling Gust").target_object(id).pass_all();
    assert!(s.st.zones.battlefield.is_empty());
    for (name, original) in [(FIRST, first), (SECOND, second)] {
        let returned = s.find(A, Hand, name).unwrap();
        let card = s.st.object(returned);
        assert_eq!(card.card_instance, original);
        assert_eq!(card.face, 0);
        assert!(card.meld.is_none());
    }
}

#[test]
fn check_the_intervening_condition_at_both_times() {
    for owner in [B, A] {
        let mut sc = scene(GATE);
        sc.card(A, Battlefield, FIRST);
        let other = sc.card(owner, Battlefield, SECOND);
        sc.card(A, Hand, "Test Dismantling Gust");
        let mut s = Script::new(sc.build());
        s.pass_all();
        if owner == A {
            assert_eq!(s.st.stack.len(), 1);
            s.cast("Test Dismantling Gust")
                .target_object(other)
                .pass_all();
            s.pass_all();
        }
        assert!(s.st.stack.is_empty());
        assert!(s.find(A, Battlefield, FIRST).is_some());
        assert!(s.st.zones.exile.is_empty());
    }
}

#[test]
fn two_cards_arrive_in_either_order_but_only_one_permanent_dies() {
    for reverse in [false, true] {
        let mut sc = scene(GATE);
        sc.card(A, Battlefield, FIRST);
        sc.card(A, Battlefield, SECOND);
        sc.card(A, Hand, "Test Dismantling Bolt");
        let mut s = Script::new(sc.build());
        let id = joined(&mut s);
        s.cast("Test Dismantling Bolt").target_object(id).pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::OrderMeld {
                object: id,
                zone: Graveyard
            }
        );
        assert_eq!(s.who(), A);
        assert_eq!(s.options().len(), 2);
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.respond(Response::Order(if reverse {
            vec![1, 0]
        } else {
            vec![0, 1]
        }));
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::ZoneChange {
                    from: Battlefield,
                    to: Graveyard,
                    creature: true,
                    ..
                }
            )),
            1
        );
        let fronts: Vec<_> =
            s.st.zones
                .list(Graveyard, A)
                .iter()
                .map(|id| s.st.card_def(*id).name.as_str())
                .filter(|n| [FIRST, SECOND].contains(n))
                .collect();
        assert_eq!(
            fronts,
            if reverse {
                [SECOND, FIRST]
            } else {
                [FIRST, SECOND]
            }
        );
    }
}

#[test]
fn copies_get_the_combined_characteristics_without_a_second_card_or_the_mana_value() {
    let mut sc = scene(GATE);
    sc.card(A, Battlefield, FIRST);
    sc.card(A, Battlefield, SECOND);
    sc.card(A, Hand, "Test Dismantling Twin");
    let mut s = Script::new(sc.build());
    let id = joined(&mut s);
    s.cast("Test Dismantling Twin").target_object(id).pass_all();
    let copy = *s.st.zones.battlefield.iter().find(|&&o| o != id).unwrap();
    let c = chars(&s.st, copy);
    assert_eq!(c.name, BOTH);
    assert_eq!((c.power, c.mana_value()), (Some(9), 0));
    assert!(s.st.object(copy).meld.is_none());
}

#[test]
fn a_matching_token_can_be_chosen_but_cannot_meld() {
    let mut sc = scene(GATE);
    sc.card(A, Battlefield, FIRST);
    let second = sc.card(A, Battlefield, SECOND);
    sc.card(A, Hand, "Test Dismantling Twin");
    let mut s = Script::new(sc.build());
    s.cast("Test Dismantling Twin")
        .target_object(second)
        .pass_all();
    s.pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.options().len(), 2);
    s.pick(
        "the token",
        |s, o| matches!(o,OptionDesc::Card{card} if s.st.object(*card).is_token),
    );
    assert_eq!(s.st.zones.battlefield, [second]);
    assert!(s.find(A, Exile, FIRST).is_some());
    assert!(s.find(A, Battlefield, BOTH).is_none());
}

#[test]
fn malformed_pairs_and_unimplemented_conditions_stay_blocked() {
    for bad in [
        GATE.replace("YouCtrl+YouOwn+named", "YouCtrl+named"),
        GATE.replace("IsPresent2$", "CheckSVar$ X | IsPresent2$"),
        GATE.replace("Primary$ Test Lunar Gate", "Primary$ Test Lunar Beacon"),
        GATE.replace(
            "Secondary$ Test Lunar Herald",
            "Secondary$ Test Lunar Herald II",
        ),
        GATE.replace("Name$ Test Joined Being", "Name$ Test Other Being"),
        GATE.replace("MeldPair:Test Lunar Herald", "MeldPair:Test Lunar Guide"),
        GATE.replace("MeldPair:Test Lunar Herald", ""),
        GATE.replace(
            "Name$ Test Joined Being",
            "Name$ Test Joined Being | SubAbility$ More",
        ),
        GATE.split("ALTERNATE").next().unwrap().to_string(),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn either_component_can_be_the_commander_but_only_that_card_goes_to_command() {
    for (commander, other) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let mut sc = scene(GATE);
        let old = sc.commander(A, Battlefield, commander);
        let instance = sc.st.object(old).card_instance;
        sc.card(A, Battlefield, other);
        sc.card(A, Hand, "Test Dismantling Gust");
        let mut s = Script::new(sc.build());
        let id = joined(&mut s);
        s.st.check_invariants().unwrap();
        assert!(s.st.is_commander(id));
        assert!(chars(&s.st, id).is_commander);
        let view = engine_core::player_view(&s.st, B);
        assert_eq!(
            view.battlefield
                .iter()
                .find(|o| o.id == id)
                .unwrap()
                .card_instance,
            instance
        );
        s.cast("Test Dismantling Gust").target_object(id).pass_all();
        s.pick("send to command", |_, o| *o == OptionDesc::Accept);
        assert!(s.find(A, Command, commander).is_some());
        assert!(s.find(A, Hand, other).is_some());
        assert!(s.find(A, Hand, commander).is_none());
        s.st.check_invariants().unwrap();
    }
}

#[test]
fn a_blink_finds_both_fronts_and_the_player_exiling_chooses_their_timestamps() {
    let mut sc = scene(GATE);
    sc.card(A, Battlefield, FIRST);
    sc.card(A, Battlefield, SECOND);
    sc.card(B, Hand, "Test Lunar Passage");
    let mut s = Script::new(sc.build());
    let id = joined(&mut s);
    s.pass()
        .cast("Test Lunar Passage")
        .target_object(id)
        .pass_all();
    assert_eq!(
        s.kind(),
        ChoiceKind::OrderMeld {
            object: id,
            zone: Exile
        }
    );
    assert_eq!(s.who(), B);
    s.respond(Response::Order(vec![1, 0]));
    assert!(s.find(A, Battlefield, FIRST).is_some());
    assert!(s.find(A, Battlefield, SECOND).is_some());
    assert!(s.st.zones.exile.is_empty());
    assert!(s.find(A, Battlefield, BOTH).is_none());
    s.st.check_invariants().unwrap();
}

fn activated() -> String {
    let front = GATE.split("T:Mode$").next().unwrap();
    let back = GATE.split("MeldPair:").nth(1).unwrap();
    format!(
        "{front}A:AB$ Meld | Primary$ Test Lunar Gate | Secondary$ Test Lunar Herald | Name$ Test Joined Being | Cost$ 0 | ConditionPresent$ Card.Self+YouCtrl+YouOwn | ConditionCheckSVar$ Count | SpellDescription$ Text.\nSVar:Count:Count$Valid Creature.YouCtrl+YouOwn+namedTest Lunar Herald\nMeldPair:{back}"
    )
}

#[test]
fn the_activated_condition_is_checked_only_on_resolution() {
    let gate = activated();
    for present in [false, true] {
        let mut sc = scene(&gate);
        sc.card(A, Battlefield, FIRST);
        if present {
            sc.card(A, Battlefield, SECOND);
        }
        let mut s = Script::new(sc.build());
        s.activate(FIRST).pass_all();
        assert_eq!(s.find(A, Battlefield, BOTH).is_some(), present);
        assert_eq!(s.find(A, Battlefield, FIRST).is_some(), !present);
    }
    for bad in [
        gate.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        gate.replace("Cost$ 0", "Cost$ 0 | ActivationLimit$ 1"),
        gate.replace("Secondary$ Test Lunar Herald", "Secondary$ Test Lunar Moon"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn library_order_is_private_and_both_events_and_fresh_views_track_the_cards() {
    use engine_core::client::{EventView, Seat};
    let mut public = Vec::new();
    for order in [vec![0, 1], vec![1, 0]] {
        let mut sc = scene(GATE);
        sc.card(A, Battlefield, FIRST);
        sc.card(A, Battlefield, SECOND);
        sc.card(A, Hand, "Test Lunar Sleep");
        let start = sc.build();
        let seat = Seat::Player(B);
        let mut known = knowledge::Model::new(&start, seat);
        let mut client = EventView::new(&start, seat);
        let mut s = Script::new(start);
        let id = joined(&mut s);
        let mut trace = Vec::new();
        for e in &s.events {
            let output = client.redact(core::slice::from_ref(e));
            known.check(e, &output);
            trace.extend(output);
        }
        known.check_view(&s.st, &engine_core::seat_view(&s.st, seat));
        let before = s.events.len();
        let mut resumed = EventView::new(&s.st, seat);
        s.cast("Test Lunar Sleep").target_object(id).pass_all();
        assert_eq!(
            s.kind(),
            ChoiceKind::OrderMeld {
                object: id,
                zone: Library
            }
        );
        let top = if order[1] == 1 { SECOND } else { FIRST };
        s.respond(Response::Order(order));
        assert_eq!(
            s.st.card_def(*s.st.zones.list(Library, A).last().unwrap())
                .name,
            top
        );
        let mut tail = Vec::new();
        for e in &s.events[before..] {
            let output = client.redact(core::slice::from_ref(e));
            known.check(e, &output);
            tail.extend(output);
        }
        assert_eq!(resumed.redact(&s.events[before..]), tail);
        known.check_view(&s.st, &engine_core::seat_view(&s.st, seat));
        trace.extend(tail);
        public.push(trace);
    }
    assert_eq!(public[0], public[1]);
}

#[test]
fn combat_damage_follows_the_designated_card_through_the_combination() {
    use engine_core::{
        actions::{GameAction, execute},
        events::DamageTarget,
    };
    for (commander, other) in [(FIRST, SECOND), (SECOND, FIRST)] {
        let mut sc = scene(GATE);
        let front = sc.commander(A, Battlefield, commander);
        let key = sc.st.object(front).card_instance;
        sc.commander_damage(B, front, 7);
        sc.card(A, Battlefield, other);
        let mut s = Script::new(sc.build());
        let source = joined(&mut s);
        execute(
            &mut s.st,
            GameAction::Damage {
                source,
                target: DamageTarget::Player(B),
                amount: 9,
                combat: true,
                deathtouch: false,
                infect: false,
                wither: false,
            },
        );
        assert_eq!(s.st.player(B).commander_damage[&key], 16);
    }
}

#[test]
fn neither_an_independent_front_nor_a_combined_permanent_can_transform_or_turn_face_down() {
    use engine_core::actions::{GameAction, execute};
    let mut sc = scene(GATE);
    let first = sc.card(A, Battlefield, FIRST);
    let second = sc.card(A, Battlefield, SECOND);
    let mut s = Script::new(sc.build());
    let check = |s: &Script, object| {
        let mut st = s.st.clone();
        let before = st.object(object).clone();
        execute(&mut st, GameAction::Transform { object });
        execute(
            &mut st,
            GameAction::FaceDown {
                object,
                how: card_model::FaceDown::Manifest,
            },
        );
        assert_eq!(st.object(object), &before);
    };
    check(&s, first);
    check(&s, second);
    let id = joined(&mut s);
    check(&s, id);
}

#[test]
fn the_combined_face_alone_restricts_an_opponents_small_spells() {
    let gate=GATE.replace("Oracle:Flying, haste","S:Mode$ CantBeCast | ValidCard$ Card.cmcLE3 | Caster$ Opponent | Description$ Text.\nOracle:Text.");
    let mut sc = scene(&gate);
    sc.card(A, Battlefield, FIRST);
    sc.card(A, Battlefield, SECOND);
    // Keep a legal target even after the combined permanent has left.
    let other = sc.card(B, Battlefield, SECOND);
    for p in [A, B] {
        sc.card(p, Hand, "Test Dismantling Gust");
    }
    let mut s = Script::new(sc.build());
    assert!(s.can_cast("Test Dismantling Gust"));
    s.pass();
    assert!(s.can_cast("Test Dismantling Gust"));
    s.pass();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let id = s.find(A, Battlefield, BOTH).unwrap();
    assert!(s.can_cast("Test Dismantling Gust"));
    s.pass();
    assert!(!s.can_cast("Test Dismantling Gust"));
    s.pass();
    if s.who() == B {
        s.pass();
    }
    s.cast("Test Dismantling Gust").target_object(id).pass_all();
    if s.who() == A {
        s.pass();
    }
    assert_eq!(s.who(), B);
    assert!(s.can_cast("Test Dismantling Gust"));
    s.cast("Test Dismantling Gust")
        .target_object(other)
        .pass_all();
    assert!(!s.st.still_there(other));
}

#[test]
fn an_entry_exiled_instead_reexiles_both_unmelded_cards() {
    let ward = "Name:Test Lunar Guard\nManaCost:1\nTypes:Creature Human\nPT:2/3\nR:Event$ Moved | ActiveZones$ Battlefield | Destination$ Battlefield | ValidCard$ Creature.!token+!wasCast | ReplaceWith$ Out | Description$ Text.\nSVar:Out:DB$ ChangeZone | Origin$ All | Destination$ Exile | Defined$ ReplacedCard | Hidden$ True\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, MATE, ward], &[]),
        1444,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(A, Battlefield, &[FIRST, SECOND]);
    sc.card(B, Battlefield, "Test Lunar Guard");
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::ZoneChange {
                from: Exile,
                to: Exile,
                ..
            }
        )),
        2
    );
    assert_eq!(s.count(|e| matches!(e, Event::Melded { .. })), 0);
    s.st.check_invariants().unwrap();
}

#[test]
fn one_optional_return_finds_the_remaining_cards_after_the_melded_creature_died() {
    let watcher = "Name:Test Lunar Keeper\nManaCost:2\nTypes:Enchantment\nT:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.OppCtrl | TriggerZones$ Battlefield | Execute$ Wake | ResolvedLimit$ 1 | OptionalDecider$ You | TriggerDescription$ Text.\nSVar:Wake:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | GainControl$ True | Defined$ TriggeredNewCardLKICopy\nOracle:You may return it to the battlefield under your control. Do this only once each turn.";
    let exile = "Name:Test Lunar Severance\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    for remove in [None, Some(FIRST), Some(SECOND)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[GATE, MATE, DESTROY, watcher, exile], &[]),
            1449,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 10);
        }
        sc.cards(A, Battlefield, &[FIRST, SECOND]);
        sc.card(B, Battlefield, "Test Lunar Keeper");
        sc.cards(A, Hand, &["Test Dismantling Bolt", "Test Lunar Severance"]);
        let mut s = Script::new(sc.build());
        let id = joined(&mut s);
        s.cast("Test Dismantling Bolt")
            .target_object(id)
            .pass_all()
            .respond(Response::Order(vec![1, 0]));
        assert_eq!(s.st.stack.len(), 1);
        if let Some(name) = remove {
            let card = s.find(A, Graveyard, name).unwrap();
            s.cast("Test Lunar Severance")
                .target_object(card)
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
        s.pick("return", |_, o| *o == OptionDesc::Accept);
        for name in [FIRST, SECOND] {
            if Some(name) == remove {
                assert!(s.find(A, Exile, name).is_some());
            } else {
                let new = s.find(A, Battlefield, name).unwrap();
                assert_eq!(engine_core::layers::controller_of(&s.st, new), B);
            }
        }
        assert_eq!(s.st.actions_taken_this_turn.len(), 1);
    }
}

// D-1480. A named land and a separate count of land cards.
const LAND: &str = "Name:Test Lunar Harbor\nManaCost:no cost\nTypes:Land\nMeldPair:Test Lunar Gate\nAlternateMode:Meld\nOracle:Text.";
const TIDE: &str = "Name:Test Lunar Tide\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";

fn upkeep_gate() -> String {
    GATE.replace(
        "Phase$ End of Turn",
        "Phase$ Upkeep | CheckSVar$ Coast | SVarCompare$ GE4",
    )
    .replace("Test Lunar Herald", "Test Lunar Harbor")
    .replace("IsPresent2$ Creature.", "IsPresent2$ Land.")
    .replace("DB$ Meld |", "DB$ Meld | SecondaryType$ Land |")
    .replace(
        "MeldPair:",
        "SVar:Coast:Count$ValidGraveyard Land.YouOwn\nMeldPair:",
    )
}

fn shore(land_count: usize, owner: PlayerId) -> (Script, ObjectId) {
    let first = upkeep_gate();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[&first, LAND, TIDE], &[]),
        1480,
    );
    sc.turn(B, Step::End);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    let source = sc.card(A, Battlefield, FIRST);
    sc.card(owner, Battlefield, "Test Lunar Harbor");
    sc.card(B, Graveyard, "Island");
    sc.card(A, Graveyard, "Test Lunar Tide");
    sc.card(A, Hand, "Test Lunar Tide");
    let mut id = sc.card(A, Graveyard, "Island");
    for _ in 1..land_count {
        id = sc.card(A, Graveyard, "Forest");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("four or more land cards in your graveyard")
            && text.contains("a land named Test Lunar Harbor"),
        "{text}"
    );
    s.pass_all();
    assert_eq!((s.st.turn.step, s.st.turn.active), (Step::Upkeep, A));
    (s, id)
}

#[test]
fn upkeep_meld_checks_land_cards_and_the_named_land_at_both_times() {
    for (n, p) in [(3, A), (4, B)] {
        let (s, _) = shore(n, p);
        assert!(s.st.stack.is_empty());
    }
    for (n, remove, expect) in [(4, false, true), (4, true, false), (5, true, true)] {
        let (mut s, land) = shore(n, A);
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Lunar Tide")
                .target_object(land)
                .pay()
                .pass_all();
        }
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        assert_eq!(s.find(A, Battlefield, BOTH).is_some(), expect);
        assert_eq!(s.find(A, Battlefield, FIRST).is_some(), !expect);
        assert_eq!(
            s.find(A, Battlefield, "Test Lunar Harbor").is_some(),
            !expect
        );
        assert_eq!(s.st.zones.list(Graveyard, A).len(), n + 1);
        s.st.check_invariants().unwrap();
    }
}

#[test]
fn upkeep_meld_does_not_discard_unsupported_conditions() {
    let first = upkeep_gate();
    for bad in [
        first.replace("GE4", "LE4"),
        first.replace("GE4", "GE0"),
        first.replace("ValidGraveyard Land.", "ValidGraveyard Creature."),
        first.replace("SecondaryType$ Land", "SecondaryType$ Creature"),
        first.replace("IsPresent2$ Land.", "IsPresent2$ Creature."),
        first.replace("Phase$ Upkeep", "Phase$ End of Turn"),
        first.replace(" | SVarCompare$ GE4", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
