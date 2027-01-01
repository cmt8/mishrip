//! Counters on players (D-096): poison (infect, toxic, poisonous, "gets N poison counters"),
//! energy, experience; proliferate of players; the state-based action for ten poison
//! counters. Invented cards in Forge's format. Rules text:
//! docs/rules-notes/d096-player-counters.md (CR 122.1, 122.1f, 107.14, 104.3d, 704.5c,
//! 120.3–120.4, 702.90, 702.80, 702.164, 702.70, 701.34a, 800.4).

use card_model::CounterKind;
use engine_core::client::{EventView, Seat};
use engine_core::events::{Event, LossReason};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

const POISON: CounterKind = CounterKind::POISON;
const ENERGY: CounterKind = CounterKind::ENERGY;

fn card(name: &str, cost: &str, types: &str, body: &str, oracle: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:{oracle}")
}

fn scenario_n(n: u8, cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(GameConfig::commander(n), forge_test_catalog(cards, &[]), 47);
    for p in 0..n {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc
}

fn scenario(cards: &[&str]) -> Scenario {
    scenario_n(2, cards)
}

fn poison(st: &GameState, p: PlayerId) -> u32 {
    st.player(p).counters_of(POISON)
}

fn with_counters(mut st: GameState, p: PlayerId, kind: CounterKind, n: u32) -> GameState {
    st.players[p.index()].counters.insert(kind, n);
    st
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

/// Attack the player with `attacker` (and nobody blocks unless `block` is given), then play
/// to the end of combat.
fn attack(s: &mut Script, attacker: ObjectId, block: Option<ObjectId>) {
    drive_until(s, |s| {
        s.kind() == ChoiceKind::DeclareAttackers
            && s.has(|_, o| matches!(o, OptionDesc::Attack { attacker: a, .. } if *a == attacker))
    });
    s.pick("attack", |_, o| {
        matches!(o, OptionDesc::Attack { attacker: a, defender } if *a == attacker && *defender == P1)
    });
    if let Some(b) = block {
        drive_until(s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        s.pick("block", |_, o| {
            matches!(o, OptionDesc::Block { blocker, attacker: a } if *blocker == b && *a == attacker)
        });
    }
    drive_until(s, |s| s.st.turn.step == Step::EndOfCombat);
}

const VENOM: &str = "Name:Test Venom Drip\nManaCost:B\nTypes:Sorcery\n\
    A:SP$ Poison | ValidTgts$ Player | TgtPrompt$ Select target player | Num$ 3 | SpellDescription$ Target player gets three poison counters.\n\
    Oracle:Target player gets three poison counters.";

fn elf(name: &str, pt: &str, kws: &[&str]) -> String {
    let body: String = core::iter::once(format!("PT:{pt}"))
        .chain(kws.iter().map(|k| format!("K:{k}")))
        .collect::<Vec<_>>()
        .join("\n");
    card(
        name,
        "G",
        "Creature Phyrexian Elf",
        &body,
        &kws.join(", ").replace(':', " "),
    )
}

fn bear() -> String {
    card("Test Bear", "1 G", "Creature Bear", "PT:2/2", "")
}

// CR 704.5c / 122.1f / 104.3d (2026-11-06): a player with ten or more poison counters loses
// the game as a state-based action; nine is not enough. The counters are public: every
// seat's `PlayerView` shows them and the opponent's event stream says each was given; the
// loss says why.
#[test]
fn cr_704_5c_ten_poison_counters_lose_and_nine_dont() {
    let mut sc = scenario(&[VENOM]);
    sc.cards(P0, Zone::Battlefield, &["Swamp", "Swamp"]);
    sc.cards(P0, Zone::Hand, &["Test Venom Drip", "Test Venom Drip"]);
    sc.turn(P0, Step::PrecombatMain);
    let st0 = with_counters(sc.build(), P1, POISON, 6);
    let mut s = Script::new(st0.clone());
    s.cast("Test Venom Drip").target_player(P1).pay().pass_all();
    assert_eq!(poison(&s.st, P1), 9);
    assert!(!s.st.player(P1).has_lost, "nine is not ten");
    for seat in [P0, P1] {
        let v = player_view(&s.st, seat);
        assert_eq!(v.players[1].counters, vec![(POISON, 9)], "{seat:?}");
        assert!(v.players[0].counters.is_empty());
    }
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::PlayerCountersPut { player, kind, n: 3 } if *player == P1 && *kind == POISON
    )));
    s.cast("Test Venom Drip").target_player(P1).pay().pass_all();
    assert_eq!(poison(&s.st, P1), 12);
    assert!(s.st.player(P1).has_lost);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::PlayerLost { player, reason: LossReason::Poison } if *player == P1
    )));
    assert_eq!(s.st.player(P1).life, 40, "no life was lost");
}

// CR 120.3b / 702.90b: combat damage to a player by a source with infect gives that many
// poison counters and causes no loss of life (CR 120.3a: only damage without infect does) —
// so "whenever you lose life" doesn't trigger. CR 120.4b: the damage is still dealt.
#[test]
fn cr_702_90b_infect_to_a_player_gives_poison_not_life_loss() {
    let watcher = card(
        "Test Life Watcher",
        "1 U",
        "Enchantment",
        "T:Mode$ LifeLost | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ TrigDraw | TriggerDescription$ Text.\nSVar:TrigDraw:DB$ Draw | NumCards$ 1",
        "Whenever you lose life, draw a card.",
    );
    let glist = elf("Test Glistener", "3/3", &["Infect"]);
    let mut sc = scenario(&[&glist, &watcher]);
    let g = sc.card(P0, Zone::Battlefield, "Test Glistener");
    sc.card(P1, Zone::Battlefield, "Test Life Watcher");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let hand = s.st.zones.hands[1].len();
    attack(&mut s, g, None);
    assert_eq!(poison(&s.st, P1), 3);
    assert_eq!(s.st.player(P1).life, 40);
    assert_eq!(
        s.st.zones.hands[1].len(),
        hand,
        "no life was lost: no trigger"
    );
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::DamageDealt { source, amount: 3, combat: true, .. } if *source == g
    )));
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::LifeChanged { .. }))
    );
}

// CR 120.3d / 702.90c: damage dealt to a creature by a source with infect isn't marked; it
// puts that many -1/-1 counters on the creature, which dies to the ordinary state-based
// action (CR 704.5f, toughness 0). The infect creature's own damage taken is marked as usual.
// CR 702.80a: wither does the same to creatures, and nothing different to players.
#[test]
fn cr_702_90c_infect_and_wither_to_a_creature_give_minus_one_counters() {
    let glist = elf("Test Glistener", "3/3", &["Infect"]);
    let wither = elf("Test Witherer", "1/1", &["Wither"]);
    let big = card("Test Big Bear", "3 G", "Creature Bear", "PT:3/3", "");
    let mut sc = scenario(&[&glist, &wither, &bear(), &big]);
    let g = sc.card(P0, Zone::Battlefield, "Test Glistener");
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, g, Some(b));
    assert!(
        s.find(P1, Zone::Graveyard, "Test Bear").is_some(),
        "toughness 0"
    );
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::CountersPut { object, kind: CounterKind::MinusOne, n: 3 } if *object == b
    )));
    assert_eq!(
        s.st.object(g).damage_marked,
        2,
        "its own damage taken is marked"
    );
    assert_eq!(poison(&s.st, P1), 0);
    // Wither.
    let mut sc2 = scenario(&[&glist, &wither, &bear(), &big]);
    let w2 = sc2.card(P0, Zone::Battlefield, "Test Witherer");
    let big2 = sc2.card(P1, Zone::Battlefield, "Test Big Bear");
    sc2.turn(P0, Step::PrecombatMain);
    let mut s2 = Script::new(sc2.build());
    attack(&mut s2, w2, Some(big2));
    assert_eq!(s2.st.object(big2).counters_of(CounterKind::MinusOne), 1);
    assert_eq!(s2.st.object(big2).damage_marked, 0);
    // Wither to a player is ordinary damage.
    let mut sc3 = scenario(&[&wither]);
    let w3 = sc3.card(P0, Zone::Battlefield, "Test Witherer");
    sc3.turn(P0, Step::PrecombatMain);
    let mut s3 = Script::new(sc3.build());
    attack(&mut s3, w3, None);
    assert_eq!(s3.st.player(P1).life, 39);
    assert_eq!(poison(&s3.st, P1), 0);
}

// CR 120.3 (2026-11-06): "Damage may have one or more of the following results, depending
// on whether the recipient of the damage is a player or permanent, the characteristics of
// the damage's source, and the characteristics of the damage's recipient (if it's a
// permanent)." 120.3c: "Damage dealt to a planeswalker causes that many loyalty counters to
// be removed from that planeswalker." 120.3d: "Damage dealt to a creature by a source with
// wither and/or infect causes that source's controller to put that many -1/-1 counters on
// that creature." 120.3e: only damage from a source with neither is marked. So a permanent
// that is both a creature and a planeswalker, dealt 2 infect damage, loses 2 loyalty and
// gets two -1/-1 counters, and no damage is marked.
#[test]
fn cr_120_3c_d_infect_to_a_creature_planeswalker() {
    let walker = card(
        "Test Walking Beast",
        "3 G",
        "Legendary Creature Planeswalker Ajani",
        "PT:4/4\nLoyalty:5",
        "",
    );
    let zap = card(
        "Test Infect Zap",
        "B",
        "Instant",
        "K:Infect\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.",
        "Infect\\nTest Infect Zap deals 2 damage to any target.",
    );
    let mut sc = scenario(&[&walker, &zap]);
    let w = sc.card(P1, Zone::Battlefield, "Test Walking Beast");
    sc.card(P0, Zone::Battlefield, "Swamp");
    sc.card(P0, Zone::Hand, "Test Infect Zap");
    sc.turn(P0, Step::PrecombatMain);
    let mut st = sc.build();
    st.objects
        .get_mut(&w)
        .unwrap()
        .counters
        .insert(CounterKind::LOYALTY, 5);
    let mut s = Script::new(st);
    s.cast("Test Infect Zap").target_object(w).pay().pass_all();
    let o = s.st.object(w);
    assert_eq!(o.counters_of(CounterKind::LOYALTY), 3, "120.3c");
    assert_eq!(o.counters_of(CounterKind::MinusOne), 2, "120.3d");
    assert_eq!(o.damage_marked, 0, "120.3e: not marked");
}

// "Whenever this creature attacks and isn't blocked, defending player gets a poison counter"
// (CR 508.5: the player it attacks): that player gets it, and the text says so.
#[test]
fn defending_player_gets_a_poison_counter() {
    let cobra = card(
        "Test Crypt Snake",
        "3 B",
        "Creature Snake",
        "PT:3/3\nT:Mode$ AttackerUnblocked | ValidCard$ Card.Self | Execute$ TrigPoison | TriggerDescription$ Text.\nSVar:TrigPoison:DB$ Poison | Defined$ TriggeredDefendingPlayer | Num$ 1",
        "Whenever this creature attacks and isn't blocked, defending player gets a poison counter.",
    );
    let cat = forge_test_catalog(&[&cobra], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Crypt Snake").unwrap()));
    assert_eq!(
        text,
        [
            "Whenever this creature attacks and isn't blocked, defending player gets a poison counter."
        ]
    );
    let mut sc = scenario(&[&cobra]);
    let c = sc.card(P0, Zone::Battlefield, "Test Crypt Snake");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, c, None);
    assert_eq!(poison(&s.st, P1), 1);
    assert_eq!(poison(&s.st, P0), 0);
}

// CR 120.3f: lifelink's life gain is in addition to the damage's other results — with infect
// the player gets poison counters and the source's controller gains that much life.
#[test]
fn cr_120_3f_infect_with_lifelink() {
    let leech = elf("Test Leech Elf", "2/2", &["Infect", "Lifelink"]);
    let mut sc = scenario(&[&leech]);
    let l = sc.card(P0, Zone::Battlefield, "Test Leech Elf");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, l, None);
    assert_eq!(poison(&s.st, P1), 2);
    assert_eq!(s.st.player(P1).life, 40);
    assert_eq!(s.st.player(P0).life, 42);
}

// CR 615.1, 120.4b: prevented damage is never dealt, so infect damage that is prevented
// gives no poison counters (its results, 120.4c, come only from damage dealt).
#[test]
fn cr_615_prevented_infect_damage_gives_nothing() {
    let shield = card(
        "Test Shield Ward",
        "1 W",
        "Enchantment",
        "R:Event$ DamageDone | ActiveZones$ Battlefield | ValidTarget$ You | Prevent$ True | Description$ Prevent all damage that would be dealt to you.",
        "Prevent all damage that would be dealt to you.",
    );
    let glist = elf("Test Glistener", "3/3", &["Infect"]);
    let mut sc = scenario(&[&glist, &shield]);
    let g = sc.card(P0, Zone::Battlefield, "Test Glistener");
    sc.card(P1, Zone::Battlefield, "Test Shield Ward");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, g, None);
    assert_eq!(poison(&s.st, P1), 0);
    assert!(
        !s.events
            .iter()
            .any(|e| matches!(e, Event::PlayerCountersPut { .. }))
    );
}

// CR 702.164c / 120.3g: combat damage to a player by a creature with toxic also gives the
// player poison counters equal to its total toxic value — the sum of its toxic N (702.164b:
// toxic 1 and toxic 2 make 3), in addition to the loss of life; combat damage to a creature
// and noncombat damage give none.
#[test]
fn cr_702_164_toxic_adds_poison_to_combat_damage_to_a_player() {
    let tox = elf("Test Toxic Elf", "2/2", &["Toxic:1", "Toxic:2"]);
    let mut sc = scenario(&[&tox, &bear()]);
    let t = sc.card(P0, Zone::Battlefield, "Test Toxic Elf");
    let b = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.turn(P0, Step::PrecombatMain);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    attack(&mut s, t, None);
    assert_eq!(s.st.player(P1).life, 38);
    assert_eq!(poison(&s.st, P1), 3);
    // Blocked: its damage goes to the creature; no poison.
    let mut s = Script::new(st0);
    attack(&mut s, t, Some(b));
    assert_eq!(poison(&s.st, P1), 0);
    assert_eq!(s.st.player(P1).life, 40);
    // Text: "Toxic 1, Toxic 2".
    let cat = forge_test_catalog(&[&tox], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Toxic Elf").unwrap()));
    assert_eq!(text, ["Toxic 1, Toxic 2"]);
    // 702.164b's example: toxic gained from an effect adds to the toxic it has — even of
    // the same N.
    let one = elf("Test Toxic One", "1/1", &["Toxic:1"]);
    let banner = card(
        "Test Toxic Banner",
        "2",
        "Artifact",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Toxic:1 | Description$ Text.",
        "Creatures you control have toxic 1.",
    );
    let mut sc = scenario(&[&one, &banner]);
    let o = sc.card(P0, Zone::Battlefield, "Test Toxic One");
    sc.card(P0, Zone::Battlefield, "Test Toxic Banner");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, o, None);
    assert_eq!(poison(&s.st, P1), 2);
}

// CR 702.70a: "Poisonous N" — "Whenever this creature deals combat damage to a player, that
// player gets N poison counters" (a triggered ability: it uses the stack).
#[test]
fn cr_702_70_poisonous() {
    let snake = elf("Test Snake Elf", "1/1", &["Poisonous:2"]);
    let mut sc = scenario(&[&snake]);
    let sn = sc.card(P0, Zone::Battlefield, "Test Snake Elf");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    attack(&mut s, sn, None);
    assert_eq!(s.st.player(P1).life, 39);
    assert_eq!(poison(&s.st, P1), 2);
    let cat = forge_test_catalog(&[&snake], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Snake Elf").unwrap()));
    assert_eq!(
        text,
        [
            "Whenever this creature deals combat damage to a player, that player gets two poison counters."
        ]
    );
}

// CR 614.1a, 122.1: "if an opponent would get one or more poison counters, they get twice
// that many instead" applies to poison from infect (the counters are their own event,
// 120.4c) and from an effect; "if you would get one or more {E}, you get twice that many {E}
// instead" to energy (Forge's `ValidPlayer$`). The ones written "on a permanent or player"
// all say "if you would put": who puts counters is not built (blocker named, below).
#[test]
fn cr_614_1a_doubling_counters_on_players() {
    let doubler = card(
        "Test Venom Doubler",
        "2 B",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ Opponent | ValidCounterType$ POISON | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ValidCounterType$ POISON | Amount$ ReplaceCount$CounterNum/Twice",
        "If an opponent would get one or more poison counters, they get twice that many instead.",
    );
    let refinery = card(
        "Test Refinery",
        "4",
        "Artifact",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidPlayer$ You | ValidCounterType$ ENERGY | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | ValidCounterType$ ENERGY | ChooseCounter$ True | Amount$ ReplaceCount$CounterNum/Twice",
        "If you would get one or more {E}, you get twice that many {E} instead.",
    );
    let charge = card(
        "Test Charge Up",
        "R",
        "Sorcery",
        "A:SP$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2 | SpellDescription$ Text.",
        "You get {E}{E} (two energy counters).",
    );
    let glist = elf("Test Glistener", "3/3", &["Infect"]);
    let mut sc = scenario(&[&doubler, &refinery, &charge, &glist, VENOM]);
    let g = sc.card(P0, Zone::Battlefield, "Test Glistener");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Venom Doubler", "Test Refinery", "Mountain", "Swamp"],
    );
    sc.cards(P0, Zone::Hand, &["Test Charge Up", "Test Venom Drip"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Charge Up").pay().pass_all();
    assert_eq!(s.st.player(P0).counters_of(ENERGY), 4);
    s.cast("Test Venom Drip").target_player(P1).pay().pass_all();
    assert_eq!(poison(&s.st, P1), 6);
    attack(&mut s, g, None);
    assert_eq!(poison(&s.st, P1), 6 + 6, "the 10 poison: lost");
    assert!(s.st.player(P1).has_lost);
    let cat = forge_test_catalog(&[&doubler, &refinery], &[]);
    let text = |n| card_model::describe::rules_text(cat.get(cat.find(n).unwrap()));
    assert_eq!(
        text("Test Venom Doubler"),
        [
            "If an opponent would get one or more poison counters, that player gets twice that many poison counters instead."
        ]
    );
    assert_eq!(
        text("Test Refinery"),
        ["If you would get one or more {E}, you get twice that many {E} instead."]
    );
    // D-424. The actor and the counter recipient are independent.
    let both = card(
        "Test Both Doubler",
        "3 G",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice",
        "If you would put one or more counters on a permanent or player, put twice that many of each of those kinds of counters on that permanent or player instead.",
    );
    let cat = forge_test_catalog(&[&both], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Both Doubler").unwrap()));
    assert_eq!(
        text,
        [
            "If you would put one or more counters on a permanent or player, put twice that many of each of those kinds of counters on that permanent or player instead."
        ]
    );
}

// CR 701.34a: proliferate — "choose any number of permanents and/or players that have a
// counter, then give each one additional counter of each kind": the options are the
// permanents (timestamp order), then the players (seat order).
#[test]
fn cr_701_34a_proliferate_players() {
    let spread = card(
        "Test Spread",
        "1 G",
        "Sorcery",
        "A:SP$ Proliferate | SpellDescription$ Proliferate.",
        "Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)",
    );
    let mut sc = scenario(&[&spread, &bear()]);
    let b = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Spread");
    sc.turn(P0, Step::PrecombatMain);
    let mut st = with_counters(sc.build(), P1, POISON, 2);
    st = with_counters(st, P0, ENERGY, 1);
    st.objects
        .get_mut(&b)
        .unwrap()
        .counters
        .insert(CounterKind::PlusOne, 1);
    let mut s = Script::new(st);
    s.cast("Test Spread").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::Proliferate);
    assert_eq!(
        s.options(),
        &[
            OptionDesc::Card { card: b },
            OptionDesc::Player { player: P0 },
            OptionDesc::Player { player: P1 },
        ]
    );
    s.respond(Response::Pick(vec![0, 2]));
    s.pass_all();
    assert_eq!(poison(&s.st, P1), 3);
    assert_eq!(s.st.player(P0).counters_of(ENERGY), 1, "not chosen");
    assert_eq!(s.st.object(b).counters_of(CounterKind::PlusOne), 2);
}

// CR 107.14 (2026-11-06): "To pay {E}, a player removes one energy counter from themselves";
// CR 118.3: a cost can't be paid without the resources — the ability isn't offered with too
// little energy. A client sees the cost in the ability's text ("Pay {E}{E}: …") and the
// energy in `PlayerView`, and the removal in its events.
#[test]
fn cr_107_14_energy_gained_and_paid() {
    let cub = card(
        "Test Spark Cub",
        "1 G",
        "Creature Cat",
        "PT:2/2\nT:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ TrigEnergy | TriggerDescription$ Text.\nSVar:TrigEnergy:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 3\nA:AB$ PutCounter | Cost$ PayEnergy<2> | CounterType$ P1P1 | CounterNum$ 1 | SpellDescription$ Put a +1/+1 counter on CARDNAME.",
        "When this creature enters, you get {E}{E}{E} (three energy counters).\\nPay {E}{E}: Put a +1/+1 counter on this creature.",
    );
    let cat = forge_test_catalog(&[&cub], &[]);
    let text = card_model::describe::rules_text(cat.get(cat.find("Test Spark Cub").unwrap()));
    assert_eq!(
        text,
        [
            "When this creature enters, you get {E}{E}{E}.",
            "Pay {E}{E}: Put a +1/+1 counter on this creature."
        ]
    );
    let mut sc = scenario(&[&cub]);
    sc.cards(P0, Zone::Battlefield, &["Forest", "Forest"]);
    sc.card(P0, Zone::Hand, "Test Spark Cub");
    sc.turn(P0, Step::PrecombatMain);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Spark Cub").pay().pass_all().pass_all();
    let c = s.find(P0, Zone::Battlefield, "Test Spark Cub").unwrap();
    assert_eq!(s.st.player(P0).counters_of(ENERGY), 3);
    let offered = |s: &Script| {
        s.has(|_, o| matches!(o, OptionDesc::ActivateAbility { source, .. } if *source == c))
    };
    assert!(offered(&s));
    s.activate("Test Spark Cub").pass_all();
    assert_eq!(s.st.player(P0).counters_of(ENERGY), 1);
    assert_eq!(s.st.object(c).counters_of(CounterKind::PlusOne), 1);
    assert!(!offered(&s), "one {{E}} is not enough");
    let v = player_view(&s.st, P1);
    assert_eq!(v.players[0].counters, vec![(ENERGY, 1)]);
    let mut view = EventView::new(&st0, Seat::Player(P1));
    let seen = view.redact(&s.events);
    assert!(seen.iter().any(|e| matches!(
        e,
        Event::PlayerCountersRemoved { player, kind, n: 2 } if *player == P0 && *kind == ENERGY
    )));
}

// CR 107.14, 603.5 / 118.3: "Whenever this creature attacks, you may pay {E}{E}. If you do,
// put a +1/+1 counter on it" — paid as the trigger resolves, only with the energy to pay.
#[test]
fn cr_107_14_a_trigger_that_may_pay_energy() {
    let grubs = card(
        "Test Thriving Grub",
        "1 R",
        "Creature Gremlin",
        "PT:2/1\nT:Mode$ Attacks | ValidCard$ Card.Self | Execute$ TrigPut | TriggerDescription$ Text.\nSVar:TrigPut:AB$ PutCounter | Cost$ PayEnergy<2> | Defined$ Self | CounterType$ P1P1 | CounterNum$ 1",
        "Whenever this creature attacks, you may pay {E}{E}. If you do, put a +1/+1 counter on it.",
    );
    for (have, grown) in [(3u32, true), (1, false)] {
        let mut sc = scenario(&[&grubs]);
        let g = sc.card(P0, Zone::Battlefield, "Test Thriving Grub");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(with_counters(sc.build(), P0, ENERGY, have));
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == g && *defender == P1)
        });
        // Say yes to every "you may" (the payment), then play on.
        for _ in 0..200 {
            if s.st.turn.step == Step::EndOfCombat || s.next.is_none() {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => {
                    s.pass();
                }
                _ => {
                    let n = s.options().len();
                    let pick = match &s.decision().prim {
                        Primitive::PickN { min, .. } => {
                            Response::Pick((0..(*min).max(1).min(n)).collect())
                        }
                        Primitive::PickNumber { min, .. } => Response::Number(*min),
                        Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
                        Primitive::Order => Response::Order((0..n).collect()),
                    };
                    s.respond(pick);
                }
            }
        }
        let counters = s.st.object(g).counters_of(CounterKind::PlusOne);
        assert_eq!(counters == 1, grown, "with {have} energy");
        assert_eq!(
            s.st.player(P0).counters_of(ENERGY),
            if grown { have - 2 } else { have }
        );
    }
}

// CR 122.1: counting counters on players — "the number of {E} you have", experience
// counters ("you get an experience counter", then "for each experience counter you have"),
// and corrupted ("as long as an opponent has three or more poison counters").
#[test]
fn cr_122_1_counting_counters_on_players() {
    let sage = card(
        "Test Experienced Sage",
        "1 U",
        "Creature Human",
        "PT:1/1\nA:AB$ PutCounter | Cost$ T | Defined$ You | CounterType$ EXPERIENCE | CounterNum$ 1 | SubAbility$ DBDraw | SpellDescription$ Text.\nSVar:DBDraw:DB$ Draw | NumCards$ X\nSVar:X:Count$YourCountersExperience",
        "{T}: You get an experience counter, then draw a card for each experience counter you have.",
    );
    let corrupt = card(
        "Test Corrupted Brute",
        "2 B",
        "Creature Phyrexian Horror",
        "PT:2/2\nS:Mode$ Continuous | Affected$ Card.Self | AddPower$ 2 | CheckSVar$ X | SVarCompare$ GE3 | Description$ Text.\nSVar:X:PlayerCountOpponents$HighestCounters.Poison",
        "Corrupted — This creature gets +2/+0 as long as an opponent has three or more poison counters.",
    );
    let mut sc = scenario(&[&sage, &corrupt]);
    let sg = sc.card(P0, Zone::Battlefield, "Test Experienced Sage");
    let br = sc.card(P0, Zone::Battlefield, "Test Corrupted Brute");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(with_counters(sc.build(), P0, CounterKind::EXPERIENCE, 1));
    let hand = s.st.zones.hands[0].len();
    s.activate("Test Experienced Sage").pass_all();
    assert_eq!(s.st.player(P0).counters_of(CounterKind::EXPERIENCE), 2);
    assert_eq!(s.st.zones.hands[0].len(), hand + 2);
    let _ = sg;
    let power = |st: &GameState| engine_core::layers::chars(st, br).power;
    assert_eq!(power(&s.st), Some(2));
    let mut st = with_counters(s.st.clone(), P1, POISON, 3);
    st.generation += 1;
    assert_eq!(power(&st), Some(4));
    // My own poison doesn't count.
    let mut st = with_counters(s.st.clone(), P0, POISON, 5);
    st.generation += 1;
    assert_eq!(power(&st), Some(2));
}

// CR 800.4 / 104.3d: in a multiplayer game a player who loses to poison leaves it; the
// others play on.
#[test]
fn cr_800_4_a_four_player_game_goes_on_after_a_poison_loss() {
    let mut sc = scenario_n(4, &[VENOM]);
    sc.cards(P0, Zone::Battlefield, &["Swamp"]);
    sc.card(P0, Zone::Hand, "Test Venom Drip");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(with_counters(sc.build(), P2, POISON, 8));
    s.cast("Test Venom Drip").target_player(P2).pay().pass_all();
    assert!(s.st.player(P2).has_lost);
    assert!(!s.st.is_over());
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::PlayerLost { player, reason: LossReason::Poison } if *player == P2
    )));
    assert!(!s.st.player(P1).has_lost && !s.st.player(PlayerId(3)).has_lost);
    assert!(s.next.is_some());
}

// Invariant 15: the shapes that stay blocked, by name.
#[test]
fn what_stays_blocked() {
    let hub = card(
        "Test Aether Hub",
        "no cost",
        "Land",
        "A:AB$ Mana | Cost$ T PayEnergy<1> | Produced$ Any | SpellDescription$ Add one mana of any color.",
        "{T}, Pay {E}: Add one mana of any color.",
    );
    // CR 107.14, 605.3. D-252 reserves and pays energy in mana abilities.
    assert!(forge_test_blockers(&hub).is_empty());
    let mixed = hub.replace("T PayEnergy<1>", "1 T PayEnergy<1>");
    assert_eq!(forge_test_blockers(&mixed), ["Mana:cost counters"]);
    let rad = card(
        "Test Rad Spitter",
        "B",
        "Sorcery",
        "A:SP$ PutCounter | Defined$ Opponent | CounterType$ RAD | CounterNum$ 2 | SpellDescription$ Text.",
        "Each opponent gets two rad counters.",
    );
    assert!(forge_test_blockers(&rad).is_empty());
    assert_eq!(
        forge_test_blockers(&rad.replace("RAD", "TICKET")),
        ["counter:TICKET (on players)"]
    );
}

// The heuristic agent counts poison when it judges lethal damage (CR 704.5c, 702.90b): with
// eight poison counters it chump-blocks a 3/3 infect attacker it lets through with none.
#[test]
fn the_heuristic_agent_blocks_lethal_poison() {
    use engine_core::agent::Agent;
    let glist = elf("Test Glistener", "3/3", &["Infect"]);
    let blocks = |poisoned: u32| {
        let mut sc = scenario(&[&glist, &bear()]);
        let g = sc.card(P0, Zone::Battlefield, "Test Glistener");
        let b = sc.card(P1, Zone::Battlefield, "Test Bear");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(with_counters(sc.build(), P1, POISON, poisoned));
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
        s.pick("attack", |_, o| {
            matches!(o, OptionDesc::Attack { attacker, defender } if *attacker == g && *defender == P1)
        });
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        let mut agent = ai::HeuristicAgent::new(7, s.st.catalog.clone());
        let d = s.decision().clone();
        let Response::Pick(picked) = agent.decide(&player_view(&s.st, d.player), &d) else {
            panic!("a pick");
        };
        picked.iter().any(|&i| {
            matches!(d.options[i], OptionDesc::Block { blocker, attacker } if blocker == b && attacker == g)
        })
    };
    assert!(blocks(8), "eight poison and a 3/3 infect attacker: lethal");
    assert!(!blocks(0), "no poison: no reason to chump");
}

#[test]
fn cr_120_3b_g_the_damage_sources_controller_gives_poison_counters() {
    let doubler = card(
        "Test Placing Doubler",
        "3 G",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceCounter | Amount$ ReplaceCount$CounterNum/Twice",
        "Text.",
    );
    for keyword in ["Infect", "Toxic:2"] {
        for (controller, n) in [(P0, 4), (P1, 2)] {
            let attacker = elf("Test Meadow Adder", "2/2", &[keyword]);
            let mut sc = scenario(&[&doubler, &attacker]);
            let id = sc.card(P0, Zone::Battlefield, "Test Meadow Adder");
            sc.card(controller, Zone::Battlefield, "Test Placing Doubler");
            sc.turn(P0, Step::PrecombatMain);
            let mut s = Script::new(sc.build());
            attack(&mut s, id, None);
            assert_eq!(poison(&s.st, P1), n);
        }
    }
}

// D-631. The ability filter ignores the magnitude of each instance.
// CR 613.8. A later grant can determine which creatures get lifelink.
const LANTERN:&str="Name:Test Fever Lantern
ManaCost:1
Types:Artifact
S:Mode$ Continuous | Affected$ Creature.YouCtrl+withToxic | AddKeyword$ Lifelink | CheckSVar$ High | SVarCompare$ GE3 | Description$ Text.
SVar:High:PlayerCountOpponents$HighestCounters.Poison
Oracle:As long as an opponent has three or more poison counters, creatures you control with toxic have lifelink.";
#[test]
fn toxic_matches_any_value_once_and_checks_individual_opponents() {
    use card_model::Keyword::Lifelink;
    use engine_core::layers::chars;
    let one = elf("Test Mist", "2/2", &["Toxic:1", "Toxic:2"]);
    let four = elf("Test Fog", "1/1", &["Toxic:4"]);
    let infect = elf("Test Haze", "1/1", &["Infect"]);
    let mut sc = scenario_n(3, &[LANTERN, &one, &four, &infect]);
    sc.turn(P0, Step::PrecombatMain);
    let a = sc.card(P0, Zone::Battlefield, "Test Mist");
    let b = sc.card(P0, Zone::Battlefield, "Test Fog");
    let c = sc.card(P0, Zone::Battlefield, "Test Haze");
    let d = sc.card(P1, Zone::Battlefield, "Test Fog");
    let lamp = sc.card(P0, Zone::Battlefield, "Test Fever Lantern");
    let mut st = with_counters(
        with_counters(with_counters(sc.build(), P0, POISON, 6), P1, POISON, 2),
        P2,
        POISON,
        2,
    );
    let text = card_model::describe::rules_text(st.card_def(lamp)).join(" ");
    assert!(text.contains("with toxic"), "{text}");
    for id in [a, b, c, d] {
        assert!(!chars(&st, id).has(Lifelink));
    }
    st = with_counters(st, P2, POISON, 3);
    st.generation += 1;
    assert!(chars(&st, a).has(Lifelink) && chars(&st, b).has(Lifelink));
    assert!(!chars(&st, c).has(Lifelink) && !chars(&st, d).has(Lifelink));
}
#[test]
fn a_later_toxic_grant_affects_lifelink_in_the_same_layer() {
    let empty = elf("Test Dew", "2/2", &[]);
    let banner = card(
        "Test Fumes",
        "1",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Toxic:2 | Description$ Text.",
        "Creatures you control have toxic 2.",
    );
    let mut sc = scenario(&[LANTERN, &empty, &banner]);
    sc.turn(P0, Step::PrecombatMain);
    let dew = sc.card(P0, Zone::Battlefield, "Test Dew");
    sc.cards(P0, Zone::Battlefield, &["Test Fever Lantern", "Test Fumes"]);
    let mut s = Script::new(with_counters(sc.build(), P1, POISON, 3));
    assert!(engine_core::layers::chars(&s.st, dew).has(card_model::Keyword::Lifelink));
    attack(&mut s, dew, None);
    assert_eq!(poison(&s.st, P1), 5);
    assert_eq!((s.st.player(P0).life, s.st.player(P1).life), (42, 38));
}
#[test]
fn lack_of_toxic_excludes_any_toxic_value_and_rejects_ambiguous_filters() {
    let without = LANTERN.replace("withToxic", "withoutToxic");
    let a = elf("Test Poisoned", "1/1", &["Toxic:2"]);
    let b = elf("Test Poisonous", "1/1", &["Poisonous:1"]);
    let mut sc = scenario(&[&without, &a, &b]);
    sc.turn(P0, Step::PrecombatMain);
    sc.card(P0, Zone::Battlefield, "Test Fever Lantern");
    let yes = sc.card(P0, Zone::Battlefield, "Test Poisonous");
    let no = sc.card(P0, Zone::Battlefield, "Test Poisoned");
    let st = with_counters(sc.build(), P1, POISON, 3);
    assert!(engine_core::layers::chars(&st, yes).has(card_model::Keyword::Lifelink));
    assert!(!engine_core::layers::chars(&st, no).has(card_model::Keyword::Lifelink));
    for f in [
        "withToxic+withoutToxic",
        "withToxic+withToxic",
        "withToxicGE1",
        "withToxic:0",
    ] {
        assert!(
            !forge_test_blockers(&LANTERN.replace("withToxic", f)).is_empty(),
            "{f}"
        );
    }
}

// D-2502. CR 702.70b. The player controlling the recipient, even
// an opponent of the source's controller, orders both triggers.
#[test]
fn poisonous_from_a_global_rule_or_an_attachment_is_independent() {
    let elf = elf("Test Thorn Scout", "1/1", &["Poisonous:1"]);
    let banner = "Name:Test Venom Banner\nManaCost:2\nTypes:Artifact\nS:Mode$ Continuous | Affected$ Creature.Elf | AddKeyword$ Poisonous:2 | Description$ Text.\nOracle:Text.";
    let aura = "Name:Test Venom Thread\nManaCost:B\nTypes:Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Poisonous:2 | Description$ Text.\nOracle:Text.";
    for name in ["Test Venom Banner", "Test Venom Thread"] {
        let mut sc = scenario(&[&elf, banner, aura]);
        let id = sc.card(P0, Zone::Battlefield, "Test Thorn Scout");
        let source = sc.card(P1, Zone::Battlefield, name);
        if name == "Test Venom Thread" {
            sc.attach(source, id);
        }
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
        s.pick("attack",|_,o|matches!(o,OptionDesc::Attack{attacker,defender} if *attacker==id && *defender==P1));
        drive_until(&mut s, |s| {
            s.kind() == ChoiceKind::OrderTriggers || s.st.turn.step == Step::EndOfCombat
        });
        assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
        assert_eq!(s.who(), P0);
        s.respond(Response::Order(vec![0, 1]));
        assert_eq!(poison(&s.st, P1), 0);
        s.pass_all();
        assert!([1, 2].contains(&poison(&s.st, P1)));
        s.pass_all();
        assert_eq!(poison(&s.st, P1), 3);
    }
    for n in ["0", "X", "1:Other"] {
        assert!(
            !harness::forge_test_blockers(
                &banner.replace("Poisonous:2", &format!("Poisonous:{n}"))
            )
            .is_empty()
        );
    }
}
