//! D-676. Battle entry, defense, defeat and casting a transformed card.
//! See docs/rules-notes/d676-siege-defense.md.
use card_model::{CardType, CounterKind};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    layers::chars, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const FRONT: &str = "Test Clash at Dawn";
const BACK: &str = "Test Dawn Herald";
const SIEGE: &str = "Name:Test Clash at Dawn\nManaCost:1\nTypes:Battle Siege\nDefense:3\n\
AlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\n\
Name:Test Dawn Herald\nManaCost:no cost\nColors:red\nTypes:Creature Elemental\nPT:5/3\nK:Haste\nOracle:Haste";
const SPARK: &str = "Name:Test Dusk Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 4 | SpellDescription$ Text.\nOracle:Test Dusk Bolt deals 4 damage to any target.";
const REMOVE: &str = "Name:Test Dawn Recall\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Battlefield | Destination$ Hand | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Return target permanent to its owner's hand.";
fn game(n: u8, others: &[&str]) -> Scenario {
    let mut cards = vec![SIEGE, SPARK, REMOVE];
    cards.extend_from_slice(others);
    let mut sc = Scenario::new(
        GameConfig::commander(n),
        forge_test_catalog(&cards, &[]),
        676,
    );
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 9);
    }
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Battlefield, "Forest");
    sc.cards(A, Hand, &[FRONT, "Test Dusk Bolt", "Test Dawn Recall"]);
    sc
}
fn enter(sc: Scenario) -> (Script, ObjectId) {
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast(BACK));
    s.cast(FRONT).pay().pass_all();
    if s.st.num_players() > 2 {
        assert_eq!(s.kind(), ChoiceKind::ChooseProtector { battle: None });
        assert_eq!(s.who(), A);
        assert_eq!(
            s.options(),
            [
                OptionDesc::Player { player: B },
                OptionDesc::Player { player: C }
            ]
        );
        let mut saved = load_json(&save_json(&s.st)).unwrap();
        let start = s.events.len();
        let step = engine_core::step(&mut saved, Response::Pick(vec![0])).unwrap();
        s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
        assert_eq!(step.truth, s.events[start..]);
        assert_eq!(saved.state_hash(), s.st.state_hash());
    }
    let id = s.find(A, Battlefield, FRONT).unwrap();
    let o = s.st.object(id);
    assert_eq!(o.protector, Some(B));
    assert_eq!(o.counters_of(CounterKind::DEFENSE), 3);
    assert_eq!(s.st.card_def(id).defense, Some(3));
    assert!(chars(&s.st, id).is(CardType::Battle));
    assert!(chars(&s.st, id).has_subtype("Siege"));
    assert_eq!(
        s.count(|e| matches!(e, Event::BattleProtected{battle,player:B} if *battle==id)),
        1
    );
    assert_eq!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .protector,
        Some(B)
    );
    (s, id)
}
fn defeat(s: &mut Script, battle: ObjectId) {
    s.cast("Test Dusk Bolt")
        .target_object(battle)
        .pay()
        .pass_all();
    assert_eq!(s.st.object(battle).counters_of(CounterKind::DEFENSE), 0);
    assert_eq!(s.st.object(battle).damage_marked, 0);
    assert_eq!(s.count(|e|matches!(e,Event::CountersRemoved{object,kind:CounterKind::DEFENSE,n:3} if *object==battle)),1);
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.st.stack[0].controller, A);
    assert_eq!(s.st.object(battle).zone, Battlefield);
}
#[test]
fn choose_a_protector_then_remove_defense_and_cast_the_back_from_exile() {
    for n in [2, 3] {
        let (mut s, id) = enter(game(n, &[]));
        defeat(&mut s, id);
        s.pass_all();
        let card = s.find(A, Exile, FRONT).unwrap();
        assert_ne!(id, card);
        assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
        assert_eq!(s.who(), A);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options(), [OptionDesc::CastFace { card, face: 1 }]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0])).pay();
            assert_eq!(g.st.stack.len(), 1);
            let spell = g.st.stack[0].id;
            assert_eq!(g.st.object(spell).arrived.cast.unwrap().from, Exile);
            assert_eq!(chars(&g.st, spell).name, BACK);
            assert_eq!(chars(&g.st, spell).mana_value(), 1);
            g.pass_all();
            let creature = g.find(A, Battlefield, BACK).unwrap();
            assert_eq!(g.st.object(creature).face, 1);
            assert_eq!(g.st.object(creature).protector, None);
            assert_eq!(g.st.object(creature).counters_of(CounterKind::DEFENSE), 0);
        }
        assert_eq!(saved.st.state_hash(), s.st.state_hash());
    }
}
#[test]
fn the_defeat_permission_still_checks_the_back_faces_spell_type() {
    const LOCK: &str = "Name:Test Dawn Seal\nManaCost:1\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Creature | Caster$ You | Description$ Text.\nOracle:You can't cast creature spells.";
    let mut sc = game(2, &[LOCK]);
    sc.card(A, Battlefield, "Test Dawn Seal");
    let (mut s, id) = enter(sc);
    defeat(&mut s, id);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Exile, FRONT).is_some());
    assert!(s.find(A, Battlefield, BACK).is_none());
}

#[test]
fn declining_keeps_the_front_in_exile_and_departure_in_response_ends_the_link() {
    let (mut s, id) = enter(game(3, &[]));
    defeat(&mut s, id);
    s.pass_all().respond(Response::Pick(vec![]));
    assert!(s.find(A, Exile, FRONT).is_some());
    assert!(!s.can_cast(FRONT) && !s.can_cast(BACK));
    let (mut s, id) = enter(game(2, &[]));
    defeat(&mut s, id);
    s.cast("Test Dawn Recall")
        .target_object(id)
        .pay()
        .pass_all()
        .pass_all();
    assert!(s.find(A, Hand, FRONT).is_some());
    assert!(s.find(A, Exile, FRONT).is_none());
    assert!(s.st.stack.is_empty());
}
#[test]
fn zero_defense_without_removal_never_triggers_defeat() {
    let mut sc = game(2, &[]);
    sc.card(A, Battlefield, FRONT);
    let s = Script::new(sc.build());
    assert!(s.find(A, Graveyard, FRONT).is_some());
    assert!(s.st.stack.is_empty());
}
#[test]
fn refuse_malformed_or_unrelated_defense_lines() {
    for card in [
        SIEGE.replace("Defense:3\n", ""),
        SIEGE.replace("Defense:3", "Defense:X"),
        SIEGE.replace("Battle Siege", "Battle"),
        SIEGE.replace("Battle Siege", "Enchantment"),
    ] {
        assert!(!forge_test_blockers(&card).is_empty(), "{card}");
    }
}

const RIDER: &str =
    "Name:Test Dawn Rider\nManaCost:3\nTypes:Creature Scout\nPT:4/4\nK:Trample\nOracle:Trample";
const GUARD: &str = "Name:Test Dawn Patrol\nManaCost:1\nTypes:Creature Soldier\nPT:1/2\nOracle:";
const SHIELD: &str = "Name:Test Dawn Shelter\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttack | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Description$ Text.\nOracle:Creatures can't attack you or planeswalkers you control.";
const GAIN: &str = "Name:Test Siege Seizure\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Gain control of target permanent.";

fn combat_game(active: PlayerId, more: &[&str]) -> (Scenario, ObjectId, ObjectId) {
    let mut extra = vec![RIDER, GUARD, SHIELD, GAIN];
    extra.extend_from_slice(more);
    let mut sc = game(3, &extra);
    sc.turn(active, Step::BeginningOfCombat);
    let battle = sc.card(A, Battlefield, FRONT);
    sc.counters(battle, CounterKind::DEFENSE, 3);
    let attacker = sc.card(active, Battlefield, "Test Dawn Rider");
    (sc, battle, attacker)
}

fn start_combat(sc: Scenario, battle: ObjectId) -> Script {
    let mut s = Script::new(sc.build());
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseProtector {
            battle: Some(battle)
        }
    );
    assert_eq!(s.who(), A);
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B });
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::DeclareAttackers);
    s
}

fn attack(s: &mut Script, attacker: ObjectId, battle: ObjectId) {
    let attack = OptionDesc::AttackBattle { attacker, battle };
    let v = player_view(&s.st, s.who());
    assert!(
        v.declaration_rules
            .as_ref()
            .unwrap()
            .rules
            .creatures
            .iter()
            .any(|c| c.creature == attacker && c.choices.iter().any(|o| o.option == attack))
    );
    s.pick("attack battle", |_, o| *o == attack);
    let combat = &s.st.combat.as_ref().unwrap().attackers[0];
    assert_eq!(
        (combat.defender, combat.battle, combat.planeswalker),
        (B, Some(battle), None)
    );
    assert!(!s.st.player(B).attacked_by_this_turn.contains(&attacker));
    assert_eq!(s.count(|e|matches!(e, Event::AttacksBattle{attacker:id,battle:target,protector:B,entered:false} if *id==attacker && *target==battle)),1);
}

#[test]
fn owner_or_third_player_can_attack_and_only_protector_can_block() {
    for active in [A, C] {
        let (mut sc, battle, rider) = combat_game(active, &[]);
        let guard = sc.card(B, Battlefield, "Test Dawn Patrol");
        sc.card(
            if active == A { C } else { A },
            Battlefield,
            "Test Dawn Patrol",
        );
        sc.card(B, Battlefield, "Test Dawn Shelter");
        let mut s = start_combat(sc, battle);
        assert!(!s.options().contains(&OptionDesc::Attack {
            attacker: rider,
            defender: B
        }));
        attack(&mut s, rider, battle);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::DeclareBlockers);
        assert_eq!(s.who(), B);
        assert_eq!(
            s.options(),
            [OptionDesc::Block {
                blocker: guard,
                attacker: rider
            }]
        );
        s.respond(Response::Pick(vec![0])).pass_all();
        assert_eq!(s.kind(), ChoiceKind::AssignCombatDamage);
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 2 });
        s.respond(Response::Number(2));
        assert_eq!(s.st.object(battle).counters_of(CounterKind::DEFENSE), 1);
        assert_eq!(s.st.object(rider).damage_marked, 1);
        assert!(s.find(B, Graveyard, "Test Dawn Patrol").is_some());
        assert_eq!(s.st.player(B).life, 40);
    }
}

#[test]
fn protector_cannot_attack_but_any_other_player_can_defeat_for_the_controller() {
    let (sc, id, rider) = combat_game(B, &[]);
    let s = start_combat(sc, id);
    assert!(!s.options().contains(&OptionDesc::AttackBattle {
        attacker: rider,
        battle: id
    }));
    let (sc, id, rider) = combat_game(C, &[]);
    let mut s = start_combat(sc, id);
    attack(&mut s, rider, id);
    s.pass_all().pass_all();
    assert_eq!(s.st.stack[0].controller, A);
    assert_eq!(s.st.player(B).life, 40);
    s.pass_all();
    assert_eq!(s.who(), A);
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
}

#[test]
fn losing_the_attacked_battle_never_redirects_damage_to_the_protector() {
    let (sc, id, rider) = combat_game(A, &[]);
    let mut s = start_combat(sc, id);
    attack(&mut s, rider, id);
    s.cast("Test Dawn Recall")
        .target_object(id)
        .pay()
        .pass_all();
    let attack = &s.st.combat.as_ref().unwrap().attackers[0];
    assert!(attack.destination_left);
    assert_eq!(attack.permanent_in_combat(&s.st), None);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(
        s.count(|e| matches!(e, Event::DamageDealt{source,..} if *source==rider)),
        0
    );
}

#[test]
fn changing_control_ends_the_attack_on_the_battle_and_prompts_its_new_controller() {
    let (mut sc, id, rider) = combat_game(A, &[]);
    sc.card(B, Hand, "Test Siege Seizure");
    let mut s = start_combat(sc, id);
    attack(&mut s, rider, id);
    s.pass()
        .cast("Test Siege Seizure")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseProtector { battle: Some(id) });
    assert_eq!(s.who(), B);
    assert_eq!(chars(&s.st, id).controller, B);
    assert!(!s.options().contains(&OptionDesc::Player { player: B }));
    s.pick("new protector", |_, o| {
        *o == OptionDesc::Player { player: C }
    });
    assert_eq!(s.st.object(id).protector, Some(C));
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::DEFENSE), 3);
    assert_eq!(s.st.player(B).life, 40);
}

#[test]
fn departed_protector_is_replaced_only_after_the_attack_ends() {
    let (mut sc, id, rider) = combat_game(A, &[]);
    sc.life(B, 4);
    sc.counters(id, CounterKind::DEFENSE, 6);
    let mut s = start_combat(sc, id);
    attack(&mut s, rider, id);
    s.cast("Test Dusk Bolt").target_player(B).pay().pass_all();
    assert!(!s.st.in_game(B));
    assert_eq!(s.st.object(id).protector, Some(B));
    s.pass_all().pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::DEFENSE), 2);
    for _ in 0..6 {
        if s.st.object(id).protector == Some(C) {
            break;
        }
        s.pass_all();
    }
    assert_eq!(s.st.object(id).protector, Some(C));
}

#[test]
fn ninjutsu_keeps_the_battle_as_the_attack_destination() {
    let spy = "Name:Test Dawn Spy\nManaCost:2 U\nTypes:Creature Ninja\nPT:1/1\nK:Ninjutsu:U\nOracle:Ninjutsu {U}";
    let (mut sc, id, rider) = combat_game(A, &[spy]);
    sc.card(A, Hand, "Test Dawn Spy");
    sc.card(A, Battlefield, "Island");
    let mut s = start_combat(sc, id);
    attack(&mut s, rider, id);
    s.pass_all();
    s.activate("Test Dawn Spy")
        .pay()
        .pick("rider", |_, o| *o == OptionDesc::Card { card: rider })
        .pass_all();
    let spy = s.find(A, Battlefield, "Test Dawn Spy").unwrap();
    let attack = &s.st.combat.as_ref().unwrap().attackers[0];
    assert_eq!(
        (attack.attacker, attack.battle, attack.defender),
        (spy, Some(id), B)
    );
    assert_eq!(
        s.count(|e| matches!(e,Event::AttacksBattle{attacker,entered:true,..} if *attacker==spy)),
        1
    );
    s.pass_all();
    assert_eq!(s.st.object(id).counters_of(CounterKind::DEFENSE), 2);
}

#[test]
fn countering_defeat_sends_the_zero_defense_card_to_its_owners_graveyard() {
    const STOP: &str = "Name:Test Dawn Interruption\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Triggered | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Counter target triggered ability.";
    let mut sc = game(2, &[STOP]);
    sc.card(A, Hand, "Test Dawn Interruption");
    let (mut s, id) = enter(sc);
    defeat(&mut s, id);
    let trigger = s.st.stack[0].id;
    s.cast("Test Dawn Interruption")
        .target_object(trigger)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.find(A, Graveyard, FRONT).is_some());
    assert!(s.find(A, Exile, FRONT).is_none());
}

const EXPEDITION:&str="Name:Test Dusk Expedition
ManaCost:X G
Types:Battle Siege
Defense:2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Fetch | TriggerDescription$ Text.
SVar:Fetch:DB$ ChangeZone | ChangeType$ Creature.YouCtrl+nonHuman+cmcLEX | Hidden$ True | Origin$ Library | OriginAlternative$ Graveyard | Destination$ Battlefield | ShuffleNonMandatory$ True
SVar:X:Count$xPaid
AlternateMode:DoubleFaced
Oracle:Text.

ALTERNATE

Name:Test Dusk Vanguard
ManaCost:no cost
Colors:green
Types:Creature Scout
PT:4/3
S:Mode$ AssignCombatDamageAsUnblocked | ValidCard$ Creature.YouCtrl+nonHuman | Optional$ True | Description$ Text.
Oracle:Text.";
#[test]
fn siege_entry_uses_paid_x_and_shuffles_only_if_the_library_was_searched() {
    const PERSON: &str =
        "Name:Test Dawn Engineer\nManaCost:1\nTypes:Creature Human\nPT:1/1\nOracle:";
    const LARGE: &str = "Name:Test Dawn Giant\nManaCost:2\nTypes:Creature Giant\nPT:3/3\nOracle:";
    for library in [false, true] {
        let mut sc = game(2, &[EXPEDITION, GUARD, PERSON, LARGE]);
        sc.card(A, Battlefield, "Forest");
        sc.card(A, Hand, "Test Dusk Expedition");
        for zone in [Library, Graveyard] {
            sc.cards(
                A,
                zone,
                &["Test Dawn Patrol", "Test Dawn Engineer", "Test Dawn Giant"],
            );
        }
        let mut s = Script::new(sc.build());
        let order = s.st.zones.libraries[0].clone();
        s.cast("Test Dusk Expedition").x(1).pay().pass_all();
        let id = s.find(A, Battlefield, "Test Dusk Expedition").unwrap();
        assert_eq!(s.st.object(id).counters_of(CounterKind::DEFENSE), 2);
        assert_eq!(s.st.object(id).protector, Some(B));
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchZones);
        s.respond(Response::Pick(if library { vec![0, 1] } else { vec![1] }));
        if library {
            assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
            assert_eq!(s.options().len(), 2);
            let card = s.find(A, Library, "Test Dawn Patrol").unwrap();
            s.pick("patrol", |_, o| *o == OptionDesc::Card { card });
        } else {
            assert_eq!(s.st.zones.libraries[0], order);
        }
        assert!(s.find(A, Battlefield, "Test Dawn Patrol").is_some());
        assert_eq!(s.find(A, Graveyard, "Test Dawn Patrol").is_some(), library);
        assert_eq!(
            s.count(|e| matches!(e, Event::Shuffled { .. })),
            usize::from(library)
        );
    }
}

// D-1468. Explicit battlefield zone for a back-face phase trigger.
#[test]
fn defeated_siege_can_untap_opposing_creatures_at_its_controllers_end_step() {
    let reef=SIEGE.replace("K:Haste\nOracle:Haste",r#"T:Mode$ Phase | Phase$ End of Turn | Execute$ Wake | TriggerZones$ Battlefield | ValidPlayer$ You | TriggerDescription$ Text.
SVar:Wake:DB$ Untap | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 4
Oracle:Text."#);
    let seal = "Name:Test Turquoise Seal\nManaCost:1\nTypes:Creature Fish\nPT:1/2\nOracle:";
    let bare = reef.replace("TriggerZones$ Battlefield | ", "");
    assert!(
        forge_test_blockers(&bare)
            .iter()
            .any(|s| s.contains("zone unstated"))
    );
    for targets in [None, Some(0), Some(4)] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[&reef, SPARK, seal], &[]),
            1468,
        );
        sc.turn(A, Step::PostcombatMain);
        for p in [A, B] {
            sc.library(p, "Forest", 8);
        }
        sc.card(A, Battlefield, "Island");
        sc.cards(A, Hand, &[FRONT, "Test Dusk Bolt"]);
        let own = sc.cards(A, Battlefield, &["Test Turquoise Seal"; 5]);
        let other = sc.card(B, Battlefield, "Test Turquoise Seal");
        for id in own.iter().copied().chain([other]) {
            sc.tapped(id);
        }
        let (mut s, battle) = enter(sc);
        if targets.is_some() {
            defeat(&mut s, battle);
            s.pass_all()
                .respond(Response::Pick(vec![0]))
                .pay()
                .pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        let Some(n) = targets else {
            assert!(s.st.stack.is_empty());
            assert_eq!(s.kind(), ChoiceKind::Priority);
            continue;
        };
        assert_eq!(s.kind(), ChoiceKind::ChooseTargets { slot: 0 });
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 7);
        assert!(s.options().contains(&OptionDesc::Target {
            target: engine_core::stack::Target::Object(other)
        }));
        let mut again = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut again] {
            for id in core::iter::once(other).chain(own.iter().copied()).take(n) {
                g.target_object(id);
            }
            if n == 0 {
                g.respond(Response::Pick(vec![]));
            }
            assert_eq!(g.kind(), ChoiceKind::Priority);
            g.pass_all();
            for (i, id) in own.iter().enumerate() {
                assert_eq!(g.st.object(*id).tapped, i + 1 >= n);
            }
            assert_eq!(g.st.object(other).tapped, n == 0);
        }
        assert_eq!(s.st.state_hash(), again.st.state_hash());
    }
}

// D-2620. A printed observer exists only while its face is on the battlefield.
const MOON: &str = r#"Name:Test Moon Valley
ManaCost:1
Types:Battle Siege
Defense:3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Hunt
SVar:Hunt:DB$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Aura,Demigod,God | ChangeNum$ 1
AlternateMode:DoubleFaced
Oracle:When this Siege enters, search your library for a God, Demigod or Aura card, reveal it, put it in your hand and shuffle.

ALTERNATE

Name:Test Moon Sentinel
ManaCost:no cost
Colors:blue
Types:Enchantment Creature God
PT:2/3
S:Mode$ Continuous | AffectedDefined$ Self | AddKeyword$ Lifelink & Indestructible | IsPresent$ Enchantment.Other+YouCtrl | PresentCompare$ GE3
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Enchantment.Other+YouCtrl | Execute$ Gift
SVar:Gift:DB$ Draw | Defined$ You | NumCards$ 1
Oracle:This creature has lifelink and indestructible while you control three or more other enchantments.\nWhenever another enchantment you control enters, draw a card."#;
const MOON_AURA: &str =
    "Name:Test Cotton Veil\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Creature\nOracle:Text.";
const MOON_GOD: &str = "Name:Test Wind Runner\nManaCost:1\nTypes:Creature God\nPT:2/1\nOracle:";
const MOON_DEMI: &str =
    "Name:Test Pale Runner\nManaCost:1\nTypes:Creature Demigod\nPT:1/2\nOracle:";
const MOON_WARD: &str =
    "Name:Test Cloud Flag\nManaCost:0\nTypes:Enchantment\nK:Flash\nOracle:Text.";
#[test]
fn a_siege_observes_other_entries_only_after_casting_its_reverse_face() {
    use card_model::Keyword;
    let mut sc = game(2, &[MOON, MOON_AURA, MOON_GOD, MOON_DEMI, MOON_WARD]);
    sc.cards(
        A,
        Library,
        &[
            "Test Cotton Veil",
            "Test Wind Runner",
            "Test Pale Runner",
            "Test Cloud Flag",
        ],
    );
    sc.cards(
        A,
        Hand,
        &["Test Moon Valley", "Test Cloud Flag", "Test Cloud Flag"],
    );
    sc.card(B, Hand, "Test Cloud Flag");
    sc.card(A, Battlefield, "Test Cloud Flag");
    let mut s = Script::new(sc.build());
    s.cast("Test Moon Valley").pay().pass_all();
    let front = s.find(A, Battlefield, "Test Moon Valley").unwrap();
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
    assert_eq!(s.options().len(), 3);
    for name in ["Test Cotton Veil", "Test Wind Runner", "Test Pale Runner"] {
        let card = s.find(A, Library, name).unwrap();
        assert!(s.options().contains(&OptionDesc::Card { card }));
    }
    s.respond(Response::Pick(vec![0]));
    s.cast("Test Cloud Flag").pass_all();
    assert!(s.st.stack.is_empty());
    defeat(&mut s, front);
    s.pass_all()
        .respond(Response::Pick(vec![0]))
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    let back = s.find(A, Battlefield, "Test Moon Sentinel").unwrap();
    assert!(!chars(&s.st, back).has(Keyword::Indestructible));
    s.pass().cast("Test Cloud Flag").pass_all();
    assert!(s.st.stack.is_empty());
    s.cast("Test Cloud Flag").pass_all();
    assert!(chars(&s.st, back).has(Keyword::Indestructible));
    assert!(chars(&s.st, back).has(Keyword::Lifelink));
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    let size = s.st.zones.libraries[0].len();
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.zones.libraries[0].len(), size - 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_unstated_observer_zone_needs_the_exact_printed_trigger() {
    let blockers =
        |text: &str| harness::forge_test_blockers_in(&[text, MOON_AURA, MOON_GOD, MOON_DEMI], &[]);
    assert!(blockers(MOON).is_empty());
    for bad in [
        MOON.replace("Whenever another", "Whenever an"),
        MOON.replace(
            "Whenever another",
            "While this is in your graveyard, whenever another",
        ),
        MOON.replace("enters, draw", "enters, if this is in your hand, draw"),
        MOON.replace("NumCards$ 1", "NumCards$ 2"),
        MOON.replace(
            "Enchantment.Other+YouCtrl | Execute",
            "Creature.Other+YouCtrl | Execute",
        ),
    ] {
        assert!(
            blockers(&bad).iter().any(|s| s.contains("zone unstated")),
            "{bad}"
        );
    }
}
