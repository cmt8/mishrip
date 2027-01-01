//! Protection (D-108, CR 702.16): what a permanent or player with protection from a quality
//! can't be — targeted (702.16b), enchanted (702.16c), equipped (702.16d), dealt damage
//! (702.16e), blocked (702.16f) — by sources with the quality; the qualities; protection
//! given for a while (`Protection`, `ProtectionAll`, "you gain …"). Invented cards in
//! Forge's format. Rules text: docs/rules-notes/d108-protection.md.

use card_model::{Color, CounterKind, CreatureType, Keyword, PlayerRule, Quality};
use engine_core::client::{EventView, Seat};
use engine_core::events::Event;
use engine_core::stack::Target;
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

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn creature(name: &str, cost: &str, pt: &str, body: &str) -> String {
    card(name, cost, "Creature Knight", &format!("PT:{pt}\n{body}"))
}

fn spell(name: &str, cost: &str, ability: &str) -> String {
    card(
        name,
        cost,
        "Instant",
        &format!("A:SP$ {ability} | SpellDescription$ Text."),
    )
}

/// The cards most tests use: a white 2/2 with protection from red, a green 2/2, a red 3/3,
/// red and white burn, a red sweeper, a red wrath, a white spell giving protection from red.
fn base() -> Vec<String> {
    vec![
        creature("Test Red Knight", "W W", "2/2", "K:Protection from red"),
        creature("Test Bear", "1 G", "2/2", ""),
        creature("Test Ember Brute", "2 R", "3/3", ""),
        spell("Test Bolt", "R", "DealDamage | ValidTgts$ Any | NumDmg$ 3"),
        spell(
            "Test White Bolt",
            "W",
            "DealDamage | ValidTgts$ Any | NumDmg$ 3",
        ),
        spell(
            "Test Fire Sweep",
            "R",
            "DamageAll | ValidCards$ Creature | NumDmg$ 2",
        ),
        card(
            "Test Red Wrath",
            "R",
            "Sorcery",
            "A:SP$ DestroyAll | ValidCards$ Creature | SpellDescription$ Text.",
        ),
        spell(
            "Test Red Ward",
            "W",
            "Pump | ValidTgts$ Creature | KW$ Protection from red",
        ),
    ]
}

fn scenario(extra: &[String]) -> Scenario {
    let mut all = base();
    all.extend(extra.iter().cloned());
    let refs: Vec<&str> = all.iter().map(String::as_str).collect();
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&refs, &[]),
        108,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 20);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc
}

fn lands(sc: &mut Scenario, p: PlayerId, names: &[&str]) {
    sc.cards(p, Zone::Battlefield, names);
}

/// The objects and players the decision being asked offers as targets.
fn offered(s: &Script) -> Vec<Target> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Target { target } => Some(*target),
            _ => None,
        })
        .collect()
}

fn keywords(st: &GameState, id: ObjectId) -> Vec<Keyword> {
    engine_core::layers::chars(st, id).keywords
}

fn on_battlefield(s: &Script, id: ObjectId) -> bool {
    s.st.zones.battlefield.contains(&id)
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

/// Attack `defender` with `attacker` alone: each creature is asked in turn (D-093), the
/// others stay home.
fn attack(s: &mut Script, attacker: ObjectId, defender: PlayerId) {
    drive_until(s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    let mut attacked = false;
    while s.next.is_some() && s.kind() == ChoiceKind::DeclareAttackers {
        let i = s.options().iter().position(|o| {
            matches!(o, OptionDesc::Attack { attacker: a, defender: d } if *a == attacker && *d == defender)
        });
        attacked |= i.is_some();
        s.respond(Response::Pick(i.into_iter().collect()));
    }
    assert!(attacked, "it could attack");
}

/// Drive to the declaration of blockers; `false` if there is none (no creature could
/// block anything, CR 509.1a) and combat went on without it.
fn to_blockers(s: &mut Script) -> bool {
    drive_until(s, |s| {
        s.kind() == ChoiceKind::DeclareBlockers || s.st.turn.step == Step::EndOfCombat
    });
    s.kind() == ChoiceKind::DeclareBlockers
}

/// The attackers `blocker` is offered to block, when the declaration asks about it.
fn block_options(s: &Script, blocker: ObjectId) -> Vec<ObjectId> {
    let v = player_view(&s.st, s.who());
    v.declaration
        .iter()
        .find(|a| a.creature == blocker)
        .map(|a| {
            a.options
                .iter()
                .filter_map(|o| match o {
                    OptionDesc::Block { attacker, .. } => Some(*attacker),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------------------
// Targeting (702.16b).

// CR 702.16b (2026-11-06): "A permanent or player with protection can't be targeted by
// spells with the stated quality and can't be targeted by abilities from a source with the
// stated quality." A red spell and a red creature's ability can't target it; a white spell
// can (whoever controls it); a card with protection in a graveyard is no permanent and can
// be targeted.
#[test]
fn cr_702_16b_red_spells_and_red_sources_cant_target_it() {
    let pinger = creature(
        "Test Red Pinger",
        "R",
        "1/1",
        "A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ 1 | SpellDescription$ Text.",
    );
    let raise = card(
        "Test Red Raising",
        "R",
        "Sorcery",
        "A:SP$ ChangeZone | Origin$ Graveyard | Destination$ Hand | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Text | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[pinger, raise]);
    lands(&mut sc, P0, &["Mountain", "Mountain", "Plains"]);
    let knight = sc.card(P1, Zone::Battlefield, "Test Red Knight");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let own_knight = sc.card(P0, Zone::Battlefield, "Test Red Knight");
    sc.card(P0, Zone::Battlefield, "Test Red Pinger");
    let dead = sc.card(P0, Zone::Graveyard, "Test Red Knight");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Bolt", "Test White Bolt", "Test Red Raising"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Bolt");
    let t = offered(&s);
    assert!(t.contains(&Target::Object(bear)));
    assert!(!t.contains(&Target::Object(knight)), "a red spell");
    assert!(
        !t.contains(&Target::Object(own_knight)),
        "not its controller's either"
    );
    assert!(t.contains(&Target::Player(P1)));
    s.target_player(P1).pay().pass_all();
    s.activate("Test Red Pinger");
    let t = offered(&s);
    assert!(
        !t.contains(&Target::Object(knight)),
        "a red source's ability"
    );
    assert!(t.contains(&Target::Object(bear)));
    s.target_object(bear).pay().pass_all();
    s.cast("Test White Bolt");
    assert!(
        offered(&s).contains(&Target::Object(knight)),
        "a white spell"
    );
    s.target_object(knight).pay().pass_all();
    assert!(!on_battlefield(&s, knight));
    s.st.turn.step = Step::PrecombatMain;
    s.cast("Test Red Raising");
    assert!(
        offered(&s).contains(&Target::Object(dead)),
        "a card in a graveyard has no protection"
    );
}

// CR 608.2b: protection gained in response makes the only target illegal — the spell
// doesn't resolve. The same for an ability whose source has left: it is judged by the
// source's last known information (a red creature sacrificed to pay for it).
#[test]
fn cr_608_2b_protection_in_response_and_a_gone_red_source() {
    let martyr = creature(
        "Test Red Martyr",
        "R",
        "1/1",
        "A:AB$ DealDamage | Cost$ Sac<1/CARDNAME> | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[martyr]);
    lands(&mut sc, P0, &["Mountain", "Plains", "Plains"]);
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let other = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.card(P0, Zone::Battlefield, "Test Red Martyr");
    sc.cards(
        P0,
        Zone::Hand,
        &["Test Bolt", "Test Red Ward", "Test Red Ward"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Bolt").target_object(bear).pay();
    s.cast("Test Red Ward").target_object(bear).pay();
    s.pass_all(); // the ward resolves
    assert!(keywords(&s.st, bear).contains(&Keyword::Protection(Quality::Color(Color::Red))));
    s.pass_all(); // the bolt doesn't
    assert!(s.events.iter().any(|e| matches!(e, Event::Fizzled { .. })));
    assert_eq!(s.st.object(bear).damage_marked, 0);
    // The martyr is gone when its ability resolves.
    s.activate("Test Red Martyr").target_object(other).pay();
    s.cast("Test Red Ward").target_object(other).pay();
    s.pass_all();
    s.pass_all();
    assert_eq!(
        s.st.object(other).damage_marked,
        0,
        "judged as the red creature it last was"
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::Fizzled { .. })),
        2,
        "the ability doesn't resolve either"
    );
}

// ---------------------------------------------------------------------------------------
// Damage (702.16e) — and what protection doesn't stop.

// CR 702.16e: "Any damage that would be dealt by sources that have the stated quality to a
// permanent or player with protection is prevented." Untargeted damage too. CR 702.16b–f
// say nothing of other effects: a red "destroy all creatures" destroys it.
#[test]
fn cr_702_16e_red_damage_is_prevented_but_a_red_wrath_destroys() {
    let mut sc = scenario(&[]);
    lands(&mut sc, P0, &["Mountain", "Mountain"]);
    let knight = sc.card(P1, Zone::Battlefield, "Test Red Knight");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Fire Sweep", "Test Red Wrath"]);
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.cast("Test Fire Sweep").pay().pass_all();
    assert!(!on_battlefield(&s, bear));
    assert!(on_battlefield(&s, knight));
    assert_eq!(s.st.object(knight).damage_marked, 0);
    let prevented = |e: &Event| matches!(e, Event::DamagePrevented { target: engine_core::events::DamageTarget::Object(o), amount: 2 } if *o == knight);
    assert_eq!(s.count(prevented), 1);
    // Every seat is told.
    let mut view = EventView::new(&st0, Seat::Player(P0));
    assert!(view.redact(&s.events).iter().any(prevented));
    s.cast("Test Red Wrath").pay().pass_all();
    assert!(!on_battlefield(&s, knight), "destroying isn't damage");
}

// CR 702.16e in combat: a creature with protection from red blocks a red creature (702.16f
// is only about the protected creature attacking): the red creature's damage to it is
// prevented, its own damage is dealt. CR 506.4: prevention doesn't remove anything from
// combat.
#[test]
fn cr_702_16e_it_blocks_a_red_creature_and_takes_nothing() {
    let mut sc = scenario(&[]);
    let brute = sc.card(P0, Zone::Battlefield, "Test Ember Brute");
    let knight = sc.card(P1, Zone::Battlefield, "Test Red Knight");
    let mut s = Script::new(sc.build());
    attack(&mut s, brute, P1);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    assert_eq!(block_options(&s, knight), vec![brute]);
    s.pick("block", |_, o| {
        matches!(o, OptionDesc::Block { blocker, attacker } if *blocker == knight && *attacker == brute)
    });
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert!(on_battlefield(&s, knight));
    assert_eq!(s.st.object(knight).damage_marked, 0);
    assert_eq!(s.st.object(brute).damage_marked, 2);
}

// CR 616.1, 616.1e: protection and a shield counter both prevent the damage; the affected
// creature's controller chooses which applies first. Protection first: all of it is
// prevented and the shield counter stays.
#[test]
fn cr_616_1_protection_or_a_shield_counter_first() {
    let mut sc = scenario(&[]);
    lands(&mut sc, P0, &["Mountain"]);
    let knight = sc.card(P1, Zone::Battlefield, "Test Red Knight");
    sc.card(P0, Zone::Hand, "Test Fire Sweep");
    let mut st = sc.build();
    st.objects
        .get_mut(&knight)
        .unwrap()
        .counters
        .insert(CounterKind::SHIELD, 1);
    st.generation += 1;
    let mut s = Script::new(st);
    s.cast("Test Fire Sweep").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    assert_eq!(s.who(), P1);
    assert!(s.options().contains(&OptionDesc::Protection {
        target: Target::Object(knight)
    }));
    assert!(s.options().contains(&OptionDesc::CounterRule {
        object: knight,
        kind: CounterKind::SHIELD
    }));
    s.pick("protection", |_, o| {
        matches!(o, OptionDesc::Protection { .. })
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    assert_eq!(s.st.object(knight).counters_of(CounterKind::SHIELD), 1);
    assert_eq!(s.st.object(knight).damage_marked, 0);
}

// CR 702.19b example: "A 6/6 green creature with trample is blocked by a 2/2 creature with
// protection from green. The attacking creature's controller must assign at least 2 damage
// to the blocker, even though that damage will be prevented by the blocker's protection
// ability."
#[test]
fn cr_702_19b_trample_assigns_lethal_to_a_protected_blocker() {
    let wurm = card(
        "Test Green Wurm",
        "4 G G",
        "Creature Wurm",
        "PT:6/6\nK:Trample",
    );
    let ward = creature("Test Green Warden", "W", "2/2", "K:Protection from green");
    let mut sc = scenario(&[wurm, ward]);
    let wurm = sc.card(P0, Zone::Battlefield, "Test Green Wurm");
    let warden = sc.card(P1, Zone::Battlefield, "Test Green Warden");
    let mut s = Script::new(sc.build());
    attack(&mut s, wurm, P1);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    s.pick(
        "block",
        |_, o| matches!(o, OptionDesc::Block { blocker, .. } if *blocker == warden),
    );
    drive_until(&mut s, |s| s.kind() == ChoiceKind::AssignCombatDamage);
    assert!(matches!(
        s.decision().prim,
        Primitive::PickNumber { min: 0, max: 4 }
    ));
    s.respond(Response::Number(4));
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert!(on_battlefield(&s, warden));
    assert_eq!(s.st.object(warden).damage_marked, 0);
    assert_eq!(s.st.player(P1).life, 40 - 4);
}

// ---------------------------------------------------------------------------------------
// Blocking (702.16f).

// CR 702.16f: "Attacking creatures with protection can't be blocked by creatures that have
// the stated quality." The red creature isn't offered the block (D-094: only answers that
// lead to a legal declaration are offered); the green one is.
#[test]
fn cr_702_16f_red_creatures_cant_block_it() {
    let mut sc = scenario(&[]);
    let knight = sc.card(P0, Zone::Battlefield, "Test Red Knight");
    let brute = sc.card(P1, Zone::Battlefield, "Test Ember Brute");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let mut s = Script::new(sc.build());
    attack(&mut s, knight, P1);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    assert_eq!(block_options(&s, brute), Vec::<ObjectId>::new());
    assert_eq!(block_options(&s, bear), vec![knight]);
}

// ---------------------------------------------------------------------------------------
// Auras and Equipment (702.16c–d).

// CR 702.16c: it "can't be enchanted by Auras that have the stated quality. Such Auras
// attached to [it] will be put into their owners' graveyards as a state-based action." A
// red Aura spell can't target it (702.16b); a red Aura on a creature that gains protection
// from red falls off — its controller's own Aura too.
#[test]
fn cr_702_16c_a_red_aura_cant_enchant_it() {
    let aura = card(
        "Test Red Aura",
        "R",
        "Enchantment Aura",
        "K:Enchant:Creature\nS:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 1 | Description$ Text.",
    );
    let mut sc = scenario(&[aura]);
    lands(&mut sc, P0, &["Mountain", "Plains"]);
    let knight = sc.card(P0, Zone::Battlefield, "Test Red Knight");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let on_bear = sc.card(P0, Zone::Battlefield, "Test Red Aura");
    sc.attach(on_bear, bear);
    sc.cards(P0, Zone::Hand, &["Test Red Aura", "Test Red Ward"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Red Aura");
    let t = offered(&s);
    assert!(t.contains(&Target::Object(bear)));
    assert!(!t.contains(&Target::Object(knight)));
    s.target_object(bear).pay().pass_all();
    s.cast("Test Red Ward").target_object(bear).pay().pass_all();
    assert!(on_battlefield(&s, bear));
    assert!(!on_battlefield(&s, on_bear), "704.5m");
    assert!(
        s.st.zones
            .battlefield
            .iter()
            .all(|&id| s.name(id) != "Test Red Aura"),
        "both"
    );
}

// CR 702.16d: "can't be equipped by Equipment that have the stated quality … Such
// Equipment … become unattached from that permanent as a state-based action, but remain on
// the battlefield." Equip (an ability of the red Equipment) can't target it; one already
// on a creature that gains protection from red is unattached (704.5n). Protection from
// artifacts stops a colorless one.
#[test]
fn cr_702_16d_red_equipment_and_protection_from_artifacts() {
    let blade = card(
        "Test Red Blade",
        "R",
        "Artifact Equipment",
        "K:Equip:1\nS:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | Description$ Text.",
    );
    let rod = card(
        "Test Plain Rod",
        "1",
        "Artifact Equipment",
        "K:Equip:1\nS:Mode$ Continuous | AffectedDefined$ Equipped | AddPower$ 1 | Description$ Text.",
    );
    let warded = creature(
        "Test Rust Warden",
        "W",
        "2/2",
        "K:Protection:Artifact:artifacts",
    );
    let mut sc = scenario(&[blade, rod, warded]);
    lands(&mut sc, P0, &["Mountain", "Plains", "Plains"]);
    let blade = sc.card(P0, Zone::Battlefield, "Test Red Blade");
    let knight = sc.card(P0, Zone::Battlefield, "Test Red Knight");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let warden = sc.card(P0, Zone::Battlefield, "Test Rust Warden");
    sc.card(P0, Zone::Battlefield, "Test Plain Rod");
    sc.card(P0, Zone::Hand, "Test Red Ward");
    let mut s = Script::new(sc.build());
    s.activate("Test Red Blade");
    let t = offered(&s);
    assert!(t.contains(&Target::Object(bear)));
    assert!(!t.contains(&Target::Object(knight)), "a red source");
    assert!(!t.contains(&Target::Object(warden)), "an artifact source");
    s.target_object(bear).pay().pass_all();
    assert_eq!(s.st.object(blade).attached_to, Some(bear));
    s.cast("Test Red Ward").target_object(bear).pay().pass_all();
    assert!(on_battlefield(&s, blade));
    assert_eq!(s.st.object(blade).attached_to, None, "704.5n");
    s.activate("Test Plain Rod");
    let t = offered(&s);
    assert!(
        !t.contains(&Target::Object(warden)),
        "protection from artifacts"
    );
    assert!(t.contains(&Target::Object(knight)));
}

// ---------------------------------------------------------------------------------------
// Qualities.

// CR 702.16j: "A permanent or player with protection from everything has protection from
// each object regardless of that object's characteristic values. Such a permanent or
// player can't be targeted by spells or abilities and can't be enchanted by Auras. Such a
// permanent can't be equipped by Equipment, fortified by Fortifications, or blocked by
// creatures. All damage that would be dealt to such a permanent or player is prevented."
// Its own controller's spells included.
#[test]
fn cr_702_16j_protection_from_everything() {
    let god = creature(
        "Test Untouchable",
        "W",
        "2/2",
        "K:Protection from everything",
    );
    let mut sc = scenario(&[god]);
    lands(&mut sc, P0, &["Plains", "Mountain"]);
    let god = sc.card(P0, Zone::Battlefield, "Test Untouchable");
    let brute = sc.card(P1, Zone::Battlefield, "Test Ember Brute");
    sc.cards(P0, Zone::Hand, &["Test White Bolt", "Test Fire Sweep"]);
    let mut s = Script::new(sc.build());
    s.cast("Test White Bolt");
    assert!(
        !offered(&s).contains(&Target::Object(god)),
        "its own controller's spell"
    );
    s.target_player(P1).pay().pass_all();
    s.cast("Test Fire Sweep").pay().pass_all();
    assert_eq!(s.st.object(god).damage_marked, 0);
    attack(&mut s, god, P1);
    if to_blockers(&mut s) {
        assert_eq!(block_options(&s, brute), Vec::<ObjectId>::new());
    }
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(s.st.player(P1).life, 40 - 3 - 2, "unblocked");
}

// CR 702.16k with 702.16i: "protection from each of your opponents" — from each object an
// opponent controls: their spells can't target it, their creatures can't block it, damage
// from their sources is prevented; its own controller's red spell still can.
#[test]
fn cr_702_16k_protection_from_each_opponent() {
    let envoy = creature(
        "Test Envoy",
        "W",
        "2/2",
        "K:Protection:Player.Opponent:each of your opponents",
    );
    let mut sc = scenario(&[envoy]);
    lands(&mut sc, P0, &["Mountain", "Mountain"]);
    lands(&mut sc, P1, &["Plains"]);
    let envoy = sc.card(P0, Zone::Battlefield, "Test Envoy");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Bolt"]);
    sc.cards(P1, Zone::Hand, &["Test White Bolt"]);
    let mut s = Script::new(sc.build());
    // The opponent's spell, on the opponent's turn… (the opponent casts an instant now).
    s.pass();
    s.cast("Test White Bolt");
    assert!(!offered(&s).contains(&Target::Object(envoy)));
    s.target_player(P0).pay().pass_all();
    s.cast("Test Bolt");
    assert!(
        offered(&s).contains(&Target::Object(envoy)),
        "its controller's own"
    );
    s.target_player(P1).pay().pass_all();
    attack(&mut s, envoy, P1);
    if to_blockers(&mut s) {
        assert_eq!(block_options(&s, bear), Vec::<ObjectId>::new());
    }
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(s.st.player(P1).life, 40 - 3 - 2, "unblocked");
}

// CR 702.16a: qualities other than a color — multicolored (105.2b), a creature type (a
// changeling creature is every creature type, 702.73a), "each color" (702.16h: five
// protections), colorless (105.2c).
#[test]
fn cr_702_16a_other_qualities() {
    let mono = creature(
        "Test Prism Warden",
        "W",
        "2/2",
        "K:Protection:Card.MultiColor:multicolored",
    );
    let anti = creature("Test Goblin Warden", "W", "2/2", "K:Protection:Goblin");
    let shifter = card(
        "Test Shifter",
        "1 U",
        "Creature Shapeshifter",
        "PT:2/2\nK:Changeling",
    );
    let duo = card("Test Duo", "R G", "Creature Beast", "PT:3/3");
    let all = creature(
        "Test Rainbow Warden",
        "W",
        "2/2",
        "K:Protection from each color",
    );
    let drone = card("Test Drone", "2", "Artifact Creature Construct", "PT:1/1");
    let pale = creature(
        "Test Pale Warden",
        "W",
        "2/2",
        "K:Protection from colorless",
    );
    let mut sc = scenario(&[mono, anti, shifter, duo, all, drone, pale]);
    let prism = sc.card(P0, Zone::Battlefield, "Test Prism Warden");
    let goblin = sc.card(P0, Zone::Battlefield, "Test Goblin Warden");
    let rainbow = sc.card(P0, Zone::Battlefield, "Test Rainbow Warden");
    let pale = sc.card(P0, Zone::Battlefield, "Test Pale Warden");
    let shifter = sc.card(P1, Zone::Battlefield, "Test Shifter");
    let duo = sc.card(P1, Zone::Battlefield, "Test Duo");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let drone = sc.card(P1, Zone::Battlefield, "Test Drone");
    let st = sc.build();
    assert_eq!(
        keywords(&st, rainbow)
            .iter()
            .filter(|k| matches!(k, Keyword::Protection(Quality::Color(_))))
            .count(),
        5
    );
    let goblins = Keyword::Protection(Quality::CreatureType(
        CreatureType::named("Goblin").unwrap(),
    ));
    assert!(keywords(&st, goblin).contains(&goblins));
    for (attacker, cant, can) in [
        (prism, vec![duo], vec![bear, shifter, drone]),
        (goblin, vec![shifter], vec![bear, duo, drone]),
        (rainbow, vec![bear, duo, shifter], vec![drone]),
        (pale, vec![drone], vec![bear, duo, shifter]),
    ] {
        let mut s = Script::new(st.clone());
        attack(&mut s, attacker, P1);
        drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
        for b in cant {
            assert!(!block_options(&s, b).contains(&attacker), "{}", s.name(b));
        }
        for b in can {
            assert!(block_options(&s, b).contains(&attacker), "{}", s.name(b));
        }
    }
}

// ---------------------------------------------------------------------------------------
// Protection given for a while (Forge `Protection`, `ProtectionAll`; CR 611.2c, 613.1f).

// "Target creature you control gains protection from the color of your choice until end of
// turn": the color is chosen as it resolves (the opponent is told), the keyword is a
// one-shot layer-6 effect, gone at cleanup (CR 514.2).
#[test]
fn the_color_of_your_choice_until_end_of_turn() {
    let mother = "Name:Test Rune Keeper\nManaCost:W\nTypes:Creature Cleric\nPT:1/1\n\
        A:AB$ Protection | Cost$ T | ValidTgts$ Creature.YouCtrl | TgtPrompt$ Text | Gains$ Choice | Choices$ AnyColor | SpellDescription$ Text.\n\
        Oracle:{T}: Target creature you control gains protection from the color of your choice until end of turn."
        .to_string();
    let mut sc = scenario(&[mother]);
    lands(&mut sc, P1, &["Mountain"]);
    sc.card(P0, Zone::Battlefield, "Test Rune Keeper");
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.card(P1, Zone::Hand, "Test Bolt");
    let st0 = sc.build();
    let mut s = Script::new(st0.clone());
    s.activate("Test Rune Keeper")
        .target_object(bear)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Choose { .. }));
    assert_eq!(s.who(), P0);
    s.pick("red", |_, o| {
        matches!(o, OptionDesc::Color { color: Color::Red })
    });
    let red = Keyword::Protection(Quality::Color(Color::Red));
    assert!(keywords(&s.st, bear).contains(&red));
    for seat in [P0, P1] {
        let v = player_view(&s.st, seat);
        let o = v.battlefield.iter().find(|o| o.id == bear).unwrap();
        assert!(o.keywords.contains(&red), "{seat:?}");
    }
    let mut view = EventView::new(&st0, Seat::Player(P1));
    assert!(view.redact(&s.events).iter().any(|e| matches!(
        e,
        Event::Chose {
            chosen: card_model::Chosen::Color(Color::Red),
            ..
        }
    )));
    // The opponent's red spell can't target it now.
    s.pass();
    s.cast("Test Bolt");
    assert!(!offered(&s).contains(&Target::Object(bear)));
    s.target_player(P0).pay().pass_all();
    drive_until(&mut s, |s| {
        s.st.turn.active == P1 && s.st.turn.step == Step::Upkeep
    });
    assert!(!keywords(&s.st, bear).contains(&red), "until end of turn");
}

// "As this enters, choose a color. Enchanted creature has protection from the chosen
// color." (CR 607.2d: the choice of the Aura, read in the layer walk) and "Sacrifice this:
// target creature gains protection from the chosen color until end of turn" (the Aura's
// choice, remembered by the ability once the Aura is gone, CR 608.2h). With no choice made
// it protects from nothing (CR 607.5a).
#[test]
fn cr_607_2d_protection_from_the_chosen_color() {
    let shield = "Name:Test Hue Shield\nManaCost:W\nTypes:Enchantment Aura\n\
        K:Enchant:Creature\n\
        K:ETBReplacement:Other:ChooseColor\n\
        SVar:ChooseColor:DB$ ChooseColor | Defined$ You | SpellDescription$ As CARDNAME enters, choose a color.\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | Affected$ Creature | AddKeyword$ Protection:Card.ChosenColor:chosenColor | Description$ Text.\n\
        A:AB$ Protection | Cost$ Sac<1/CARDNAME> | ValidTgts$ Creature | TgtPrompt$ Text | Gains$ ChosenColor | SpellDescription$ Text.\n\
        Oracle:Enchant creature\\nAs this Aura enters, choose a color.\\nEnchanted creature has protection from the chosen color.\\nSacrifice this Aura: Target creature gains protection from the chosen color until end of turn."
        .to_string();
    let mut sc = scenario(&[shield]);
    lands(&mut sc, P0, &["Plains"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let other = sc.card(P0, Zone::Battlefield, "Test Bear");
    sc.card(P0, Zone::Hand, "Test Hue Shield");
    let unchosen = sc.card(P1, Zone::Battlefield, "Test Hue Shield");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.attach(unchosen, theirs);
    let mut s = Script::new(sc.build());
    assert!(
        !keywords(&s.st, theirs)
            .iter()
            .any(|k| matches!(k, Keyword::Protection(_))),
        "nothing chosen: no protection"
    );
    s.cast("Test Hue Shield")
        .target_object(bear)
        .pay()
        .pass_all();
    s.pick("red", |_, o| {
        matches!(o, OptionDesc::Color { color: Color::Red })
    });
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.stack.is_empty()
    });
    let red = Keyword::Protection(Quality::Color(Color::Red));
    assert_eq!(
        keywords(&s.st, bear)
            .iter()
            .filter(|k| matches!(k, Keyword::Protection(_)))
            .collect::<Vec<_>>(),
        vec![&red]
    );
    s.activate("Test Hue Shield")
        .target_object(other)
        .pay()
        .pass_all();
    assert!(
        keywords(&s.st, other).contains(&red),
        "the gone Aura's choice"
    );
    assert!(!keywords(&s.st, bear).contains(&red), "the Aura is gone");
}

// "Creatures you control gain protection from white and from red until end of turn"
// (`ProtectionAll`): the set is fixed as it resolves (CR 611.2c) — a creature that enters
// later doesn't have it.
#[test]
fn cr_611_2c_creatures_you_control_gain_protection() {
    let banner = spell(
        "Test Bright Banner",
        "W",
        "ProtectionAll | ValidCards$ Creature.YouCtrl | Gains$ white,red",
    );
    let mut sc = scenario(&[banner]);
    lands(&mut sc, P0, &["Plains", "Forest", "Forest"]);
    let bear = sc.card(P0, Zone::Battlefield, "Test Bear");
    let theirs = sc.card(P1, Zone::Battlefield, "Test Bear");
    sc.cards(P0, Zone::Hand, &["Test Bright Banner", "Test Bear"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Bright Banner").pay().pass_all();
    let ks = keywords(&s.st, bear);
    assert!(ks.contains(&Keyword::Protection(Quality::Color(Color::White))));
    assert!(ks.contains(&Keyword::Protection(Quality::Color(Color::Red))));
    assert!(
        !keywords(&s.st, theirs)
            .iter()
            .any(|k| matches!(k, Keyword::Protection(_)))
    );
    s.cast("Test Bear").pay().pass_all();
    let late = *s.st.zones.battlefield.last().unwrap();
    assert!(
        !keywords(&s.st, late)
            .iter()
            .any(|k| matches!(k, Keyword::Protection(_)))
    );
}

// ---------------------------------------------------------------------------------------
// Players (702.16b, 702.16e, 702.16j).

// "You have protection from everything" (a static ability, read like hexproof, D-070): a
// spell can't target the player, damage to the player is prevented. Every seat sees the
// rule. "You gain protection from red until end of turn" (`Pump | Defined$ You`) is a
// lasting effect carrying the rule, gone at cleanup.
#[test]
fn cr_702_16j_players_with_protection() {
    let aegis = card(
        "Test Aegis",
        "W",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ You | AddKeyword$ Protection from everything | Description$ Text.",
    );
    let veil = spell(
        "Test Red Veil",
        "W",
        "Pump | Defined$ You | KW$ Protection from red",
    );
    // `aegis`: P0 has the Aegis; `active`: whose turn it is.
    let build = |with_aegis: bool, active: PlayerId| {
        let mut sc = scenario(&[aegis.clone(), veil.clone()]);
        sc.turn(active, Step::PrecombatMain);
        lands(&mut sc, P0, &["Plains"]);
        lands(&mut sc, P1, &["Mountain", "Mountain"]);
        if with_aegis {
            sc.card(P0, Zone::Battlefield, "Test Aegis");
        }
        sc.card(P1, Zone::Battlefield, "Test Red Knight");
        let brute = sc.card(P1, Zone::Battlefield, "Test Ember Brute");
        sc.card(P1, Zone::Hand, "Test Bolt");
        sc.card(P0, Zone::Hand, "Test Red Veil");
        (sc.build(), brute)
    };
    let (st0, _) = build(true, P0);
    for seat in [P0, P1] {
        let v = player_view(&st0, seat);
        assert!(
            v.players[0]
                .rules
                .contains(&PlayerRule::Protection(Quality::Everything)),
            "{seat:?}"
        );
    }
    let mut s = Script::new(st0);
    s.pass();
    s.cast("Test Bolt");
    assert!(!offered(&s).contains(&Target::Player(P0)));
    assert!(offered(&s).contains(&Target::Player(P1)));
    s.target_player(P1).pay().pass_all();
    // Combat damage to the player is prevented.
    let (st, brute) = build(true, P1);
    let mut s = Script::new(st);
    attack(&mut s, brute, P0);
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(s.st.player(P0).life, 40);
    assert!(s.events.iter().any(|e| matches!(
        e,
        Event::DamagePrevented {
            target: engine_core::events::DamageTarget::Player(P0),
            amount: 3
        }
    )));
    // Without the Aegis, the veil: protection from red for the turn.
    let (st, _) = build(false, P0);
    let mut s = Script::new(st);
    s.cast("Test Red Veil").pay().pass_all();
    let v = player_view(&s.st, P1);
    assert!(
        v.players[0]
            .rules
            .contains(&PlayerRule::Protection(Quality::Color(Color::Red)))
    );
    s.pass();
    s.cast("Test Bolt");
    assert!(!offered(&s).contains(&Target::Player(P0)), "a red spell");
    s.target_player(P1).pay().pass_all();
    drive_until(&mut s, |s| {
        s.st.turn.active == P1 && s.st.turn.step == Step::Upkeep
    });
    assert!(engine_core::players::protections(&s.st, P0).is_empty());
}

// ---------------------------------------------------------------------------------------
// Text and what isn't built.

// The text of a compiled card is written like a printed card: "Protection from black and
// from red" (CR 702.16g), "protection from each color" (702.16h), "protection from
// Vampires", "creatures you control gain protection from the chosen color".
#[test]
fn protection_text() {
    let cat = forge_test_catalog(
        &[
            &creature(
                "Test Two Ward",
                "W",
                "2/2",
                "K:Flying\nK:Protection from black\nK:Protection from red",
            ),
            &creature("Test Five Ward", "W", "2/2", "K:Protection from each color"),
            &creature("Test Fang Ward", "W", "2/2", "K:Protection:Vampire"),
        ],
        &[],
    );
    let text =
        |name: &str| card_model::describe::rules_text(cat.get(cat.find(name).unwrap())).join(" / ");
    assert_eq!(
        text("Test Two Ward"),
        "Flying, Protection from black and from red"
    );
    assert_eq!(text("Test Five Ward"), "Protection from each color");
    assert_eq!(text("Test Fang Ward"), "Protection from Vampires");
}

// Not built, named (invariant 15): "this effect doesn't remove [this Aura]" (CR 702.16n),
// Forge's placeholder `Protection` for "the protection abilities of those cards", a
// quality of a shape the engine doesn't have, a choice of other qualities than a color.
#[test]
fn what_is_not_built_is_named() {
    let blocked = |body: &str| {
        forge_test_blockers(&card(
            "Test Odd Ward",
            "W",
            "Creature Knight",
            &format!("PT:1/1\n{body}"),
        ))
    };
    assert!(
        blocked("K:Protection:Card.Black:black:Card.CardUID_HostCardUID")
            .contains(&"kw:Protection that doesn't remove".to_string())
    );
    assert!(
        blocked("K:Protection:Card.cmcNEX:mana value other than X")
            .contains(&"kw:Protection from Card.cmcNEX".to_string())
    );
    assert!(
        blocked("A:AB$ Pump | Cost$ T | Defined$ Self | KW$ Protection | SpellDescription$ Text.")
            .contains(&"kw:Protection placeholder".to_string())
    );
    assert!(
        blocked("A:AB$ Protection | Cost$ T | Defined$ Self | Gains$ Choice | Choices$ AnyColor,Artifact | SpellDescription$ Text.")
            .contains(&"Protection:a choice of AnyColor,Artifact".to_string())
    );
}

// CR 702.16e with 608.2h: untargeted damage from a source that has left — a red creature
// sacrificed to pay for "it deals 2 damage to each creature" — is judged by the source as it
// last existed (red): prevented on the creature with protection from red, dealt to the rest.
#[test]
fn cr_702_16e_damage_from_a_gone_red_source_is_prevented() {
    let bomber = creature(
        "Test Red Bomber",
        "R",
        "1/1",
        "A:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidCards$ Creature | NumDmg$ 2 | SpellDescription$ Text.",
    );
    let mut sc = scenario(&[bomber]);
    let knight = sc.card(P1, Zone::Battlefield, "Test Red Knight");
    let bear = sc.card(P1, Zone::Battlefield, "Test Bear");
    let bomber = sc.card(P0, Zone::Battlefield, "Test Red Bomber");
    let mut s = Script::new(sc.build());
    s.activate("Test Red Bomber").pay();
    assert!(!s.st.objects.contains_key(&bomber), "sacrificed to pay");
    s.pass_all();
    assert!(on_battlefield(&s, knight));
    assert_eq!(s.st.object(knight).damage_marked, 0);
    assert!(!on_battlefield(&s, bear));
}
