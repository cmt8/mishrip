//! D-190. CR 202.3, 608.2h, 701.23 and 707.10.
//! Invented cards. See docs/rules-notes/d190-mana-value-filters.md.
use card_model::{CounterKind, CounterName};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const ZERO: &str = "Test Rain Rust";
const ONE: &str = "Test Rain Scout";
const TWO: &str = "Test Rain Crab";
const THREE: &str = "Test Rain Bird";
const ALL: [&str; 4] = [ZERO, ONE, TWO, THREE];
const RUST: &str =
    "Name:Test Rain Rust\nManaCost:0\nTypes:Artifact Creature Construct\nPT:1/1\nOracle:";
const SCOUT: &str = "Name:Test Rain Scout\nManaCost:X G\nTypes:Creature Elf\nPT:1/2\nOracle:";
const CRAB: &str =
    "Name:Test Rain Crab\nManaCost:1 U\nTypes:Artifact Creature Crab\nPT:1/3\nOracle:";
const BIRD: &str = "Name:Test Rain Bird\nManaCost:2 U\nTypes:Creature Bird\nPT:3/3\nOracle:";

fn scene(cards: &[&str]) -> Scenario {
    let mut scripts = vec![RUST, SCOUT, CRAB, BIRD];
    scripts.extend_from_slice(cards);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&scripts, &[]),
        190,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 12);
    }
    sc.cards(P, Zone::Battlefield, &["Island"; 4]);
    sc.turn(P, Step::PrecombatMain);
    sc
}
fn ritual(body: &str) -> String {
    format!(
        "Name:Test Rain Ritual\nManaCost:X U\nTypes:Instant\nA:SP$ {body} | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text."
    )
}
fn pick(s: &mut Script, card: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card });
}
fn offered(s: &Script) -> Vec<ObjectId> {
    let mut v: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::Card { card } => Some(*card),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

#[test]
fn cr_601_2h_a_search_uses_the_costs_sacrifice_plus_one_and_can_fail() {
    let spell = "Name:Test Rain Offering\nManaCost:0\nTypes:Sorcery\n\
      A:SP$ ChangeZone | Cost$ 0 Sac<1/Creature> | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcEQX | ChangeNum$ 1 | WithCountersType$ P1P1 | SpellDescription$ Text.\n\
      SVar:X:Sacrificed$CardManaCost/Plus.1\nOracle:As an additional cost to cast this spell, sacrifice a creature.\\nSearch your library for a creature card with mana value equal to one plus its mana value, put it onto the battlefield with an additional +1/+1 counter on it, then shuffle.";
    for find in [false, true] {
        let mut sc = scene(&[spell]);
        let old = sc.card(P, Zone::Battlefield, ONE);
        let ids = sc.cards(P, Zone::Library, &ALL);
        sc.card(P, Zone::Hand, "Test Rain Offering");
        let mut s = Script::new(sc.build());
        s.cast("Test Rain Offering").pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        pick(&mut s, old);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::SearchLibrary);
        assert_eq!(offered(&s), [ids[2]]);
        let mut restored = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for g in [&mut s, &mut restored] {
            if find {
                pick(g, ids[2]);
            } else {
                g.respond(Response::Pick(vec![]));
            }
            assert_eq!(g.find(P, Zone::Battlefield, TWO).is_some(), find);
            if let Some(id) = g.find(P, Zone::Battlefield, TWO) {
                assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 1);
            }
        }
        assert_eq!(s.st.state_hash(), restored.st.state_hash());
    }
}

#[test]
fn cr_608_2h_a_sacrificed_source_uses_its_last_charge_counters() {
    let lens = "Name:Test Rain Lens\nManaCost:2\nTypes:Artifact\n\
      A:AB$ DestroyAll | Cost$ T Sac<1/CARDNAME> | ValidCards$ Permanent.nonLand+cmcEQX | SpellDescription$ Text.\n\
      SVar:X:Count$CardCounters.CHARGE\nOracle:Text.";
    for n in [0, 1, 2] {
        let mut sc = scene(&[lens]);
        let src = sc.card(P, Zone::Battlefield, "Test Rain Lens");
        sc.counters(
            src,
            CounterKind::Named(CounterName::new("charge").unwrap()),
            n,
        );
        sc.counters(src, CounterKind::Named(CounterName::new("oil").unwrap()), 2);
        for p in [P, Q] {
            sc.cards(p, Zone::Battlefield, &ALL);
        }
        let mut s = Script::new(sc.build());
        s.activate("Test Rain Lens").pay().pass_all();
        assert!(s.find(P, Zone::Graveyard, "Test Rain Lens").is_some());
        for p in [P, Q] {
            for (i, name) in ALL.iter().enumerate() {
                assert_eq!(s.find(p, Zone::Graveyard, name).is_some(), i == n as usize);
            }
        }
        assert!(s.find(P, Zone::Battlefield, "Island").is_some());
    }
}

#[test]
fn cr_608_2h_a_live_source_is_measured_when_the_instruction_is_reached() {
    let lens = "Name:Test Rain Beacon\nManaCost:0\nTypes:Artifact\n\
      A:AB$ ChangeZone | Cost$ T | Origin$ Hand | Destination$ Battlefield | ChangeType$ Creature.cmcEQX+YouCtrl | Optional$ You | SpellDescription$ Text.\n\
      SVar:X:Count$CardCounters.CHARGE\nOracle:You may put a creature card onto the battlefield.";
    let boost = "Name:Test Rain Boost\nManaCost:0\nTypes:Instant\n\
      A:SP$ PutCounter | ValidTgts$ Artifact | CounterType$ CHARGE | CounterNum$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[lens, boost]);
    let src = sc.card(P, Zone::Battlefield, "Test Rain Beacon");
    sc.counters(
        src,
        CounterKind::Named(CounterName::new("charge").unwrap()),
        1,
    );
    let ids = sc.cards(P, Zone::Hand, &ALL);
    sc.card(P, Zone::Hand, "Test Rain Boost");
    let mut s = Script::new(sc.build());
    s.activate("Test Rain Beacon").pay();
    s.cast("Test Rain Boost")
        .target_object(src)
        .pay()
        .pass_all()
        .pass_all();
    if s.kind() == ChoiceKind::MayAbility {
        s.pick("yes", |_, o| matches!(o, OptionDesc::Accept));
    }
    assert_eq!(offered(&s), [ids[2]]);
    pick(&mut s, ids[2]);
    assert!(s.find(P, Zone::Battlefield, TWO).is_some());
}

#[test]
fn cr_202_3e_a_move_uses_the_announced_x_and_each_cards_off_stack_mana_value_once() {
    let spell = ritual(
        "ChangeZoneAll | Origin$ Graveyard | Destination$ Battlefield | ChangeType$ Creature.YouOwn+cmcLEX,Artifact.YouOwn+cmcLEX",
    );
    for n in [0, 1, 2] {
        let mut sc = scene(&[&spell]);
        for p in [P, Q] {
            sc.cards(p, Zone::Graveyard, &ALL);
        }
        sc.card(P, Zone::Hand, "Test Rain Ritual");
        let mut s = Script::new(sc.build());
        s.cast("Test Rain Ritual").x(n).pay().pass_all();
        for (i, name) in ALL.iter().enumerate() {
            assert_eq!(
                s.find(P, Zone::Battlefield, name).is_some(),
                i <= n as usize
            );
            assert!(s.find(Q, Zone::Graveyard, name).is_some());
        }
    }
}

#[test]
fn cr_202_3_strictly_below_zero_or_a_negative_power_never_matches() {
    for (power, n) in [("-1", 0), ("0", 0), ("1", 1), ("3", 3)] {
        let hero = format!(
            "Name:Test Rain Host\nManaCost:0\nTypes:Creature Elf\nPT:{power}/3\n\
            A:AB$ ChangeZone | Cost$ T | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcLTY | ChangeNum$ 1 | SpellDescription$ Text.\n\
            SVar:Y:Count$CardPower\nOracle:Text."
        );
        let mut sc = scene(&[&hero]);
        sc.card(P, Zone::Battlefield, "Test Rain Host");
        let ids = sc.cards(P, Zone::Library, &ALL);
        let mut s = Script::new(sc.build());
        s.activate("Test Rain Host").pay().pass_all();
        assert_eq!(offered(&s), ids[..n]);
    }
}

#[test]
fn cr_608_2g_the_free_spell_has_its_own_x_and_uses_the_proposed_face() {
    let play = ritual("Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLEX | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True")
        .replace("Oracle:Text.", "Oracle:You may cast a spell with mana value X or less from your hand without paying its mana cost.");
    let mut sc = scene(&[&play]);
    sc.card(P, Zone::Hand, "Test Rain Ritual");
    let ids = sc.cards(P, Zone::Hand, &ALL);
    sc.card(P, Zone::Hand, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Ritual").x(2).pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(offered(&s), ids[..3]);
    pick(&mut s, ids[1]);
    s.pay();
    assert_eq!(s.st.stack[0].x, 0);
    s.pass_all();
    assert!(s.find(P, Zone::Battlefield, ONE).is_some());
}

#[test]
fn a_trigger_uses_its_recorded_damage_to_limit_the_free_spell() {
    let bell = "Name:Test Rain Bell\nManaCost:0\nTypes:Artifact\n\
        A:AB$ DealDamage | Cost$ T | ValidTgts$ Player | NumDmg$ 1 | SpellDescription$ Text.\n\
        T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player | Execute$ Cast | TriggerDescription$ Text.\n\
        SVar:Cast:DB$ Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLEX | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True\n\
        SVar:X:TriggerCount$DamageAmount\nOracle:Whenever this artifact deals damage to a player, you may cast a spell from your hand without paying its mana cost.";
    let mut sc = scene(&[bell]);
    sc.card(P, Zone::Battlefield, "Test Rain Bell");
    let ids = sc.cards(P, Zone::Hand, &ALL);
    let mut s = Script::new(sc.build());
    s.activate("Test Rain Bell")
        .target_player(Q)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(offered(&s), ids[..2]);
    pick(&mut s, ids[0]);
    s.pay().pass_all();
    assert!(s.find(P, Zone::Battlefield, ZERO).is_some());
}

#[test]
fn a_reveal_uses_the_paid_x_when_choosing_a_discard() {
    let discard = ritual("Discard | ValidTgts$ Player | Mode$ RevealYouChoose | DiscardValid$ Card.nonLand+cmcLEX")
        .replace("Oracle:Text.","Oracle:Target player reveals their hand. You choose a nonland card with mana value X or less from it. That player discards that card.");
    let mut sc = scene(&[&discard]);
    sc.card(P, Zone::Hand, "Test Rain Ritual");
    let ids = sc.cards(Q, Zone::Hand, &ALL);
    sc.card(Q, Zone::Hand, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Ritual")
        .x(2)
        .target_player(Q)
        .pay()
        .pass_all();
    assert_eq!(s.who(), P);
    assert_eq!(offered(&s), ids[..3]);
    pick(&mut s, ids[2]);
    assert!(s.find(Q, Zone::Graveyard, TWO).is_some());
}

#[test]
fn reveal_until_a_strictly_cheaper_card_uses_the_current_payment() {
    let omen = "Name:Test Rain Omen\nManaCost:0\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Dig | TriggerDescription$ Text.\n\
        SVar:Dig:AB$ DigUntil | Cost$ Sac<1/Creature> | Defined$ You | Valid$ Creature.cmcLTX | FoundDestination$ Battlefield | RevealedDestination$ Library | RevealRandomOrder$ True\n\
        SVar:X:Sacrificed$CardManaCost\nOracle:When this enchantment enters, you may sacrifice a creature. If you do, reveal cards from the top of your library until you reveal a creature card with lesser mana value.";
    let mut sc = scene(&[omen]);
    let old = sc.card(P, Zone::Battlefield, TWO);
    sc.card(P, Zone::Hand, "Test Rain Omen");
    sc.cards(P, Zone::Library, &[ONE, TWO, THREE]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Omen").pay().pass_all().pass_all();
    s.pick("yes", |_, o| matches!(o, OptionDesc::Accept));
    pick(&mut s, old);
    assert!(s.find(P, Zone::Battlefield, ONE).is_some());
    assert!(s.find(P, Zone::Battlefield, TWO).is_none());
    assert!(s.find(P, Zone::Battlefield, THREE).is_none());
}

#[test]
fn unsupported_bound_and_destination_shapes_do_not_compile() {
    let search = ritual(
        "ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcEQX | ChangeNum$ 1 | WithCountersType$ P1P1",
    );
    assert!(forge_test_blockers(&search).is_empty());
    for bad in [
        search.replace(
            "WithCountersType$ P1P1",
            "WithCountersType$ P1P1 | WithCountersAmount$ X",
        ),
        search.replace("WithCountersType$ P1P1", "WithCountersType$ P1P1,CHARGE"),
        search.replace("Destination$ Battlefield", "Destination$ Hand"),
        search.replace("cmcEQX", "cmcEQX+cmcLEX"),
        search.replace("cmcEQX", "cmcEQX+cmcLE2"),
        search.replace("cmcEQX", "cmcEQY"),
        search
            .replace("ManaCost:X U", "ManaCost:U")
            .replace("Count$xPaid", "Sacrificed$CardManaCost"),
        search
            .replace("ManaCost:X U", "ManaCost:U")
            .replace("Count$xPaid", "Count$CardPower"),
        ritual("Destroy | ValidTgts$ Creature.cmcEQX | TargetMin$ 0 | TargetMax$ 1"),
        ritual(
            "Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLEX | ValidZone$ Hand | Optional$ True",
        ),
        ritual("DestroyAll | ValidCards$ Creature.cmcLEX")
            .replace("ManaCost:X U", "ManaCost:U")
            .replace("Count$xPaid", "Count$Valid Creature.cmcLEX"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

#[test]
fn cr_601_3e_offer_a_cheap_adventure_even_when_its_creature_costs_more() {
    let play = ritual("Play | Valid$ Card.nonLand+YouOwn | ValidSA$ Spell.cmcLEX | ValidZone$ Hand | WithoutManaCost$ True | Amount$ 1 | Optional$ True")
        .replace("Oracle:Text.", "Oracle:You may cast a spell with mana value X or less from your hand without paying its mana cost.");
    let adventure = "Name:Test Rain Knight\nManaCost:4\nTypes:Creature Human Knight\nPT:3/3\n\
        AlternateMode:Adventure\nOracle:\n\nALTERNATE\n\n\
        Name:Test Rain Quest\nManaCost:2\nTypes:Sorcery Adventure\n\
        A:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(&[&play, adventure]);
    sc.cards(P, Zone::Hand, &["Test Rain Ritual", "Test Rain Knight"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Ritual").x(2).pay().pass_all();
    assert!(matches!(s.options(), [OptionDesc::CastFace { .. }]));
    s.cast_face("Test Rain Quest").pay().pass_all();
    assert_eq!(s.st.player(P).life, 42);
    assert!(s.find(P, Zone::Exile, "Test Rain Knight").is_some());
    for bad in [
        play.replace("Card.nonLand+YouOwn", "Creature.YouOwn"),
        play.replace("Card.nonLand+YouOwn", "Spell.nonLand"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

#[test]
fn cr_608_2h_targeted_conditions_see_a_permanent_leave_in_response() {
    let test = "Name:Test Rain Measure\nManaCost:0\nTypes:Instant\n\
        A:SP$ Destroy | ValidTgts$ Creature | ConditionDefined$ Targeted | ConditionPresent$ Creature.cmcLEX | ConditionCompare$ EQ1 | SpellDescription$ Text.\n\
        SVar:X:Count$Revolt.4.2\nOracle:Text.";
    let flask = "Name:Test Rain Flask\nManaCost:0\nTypes:Artifact\n\
        A:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    for leave in [false, true] {
        let mut sc = scene(&[test, flask]);
        let target = sc.card(Q, Zone::Battlefield, THREE);
        sc.card(P, Zone::Battlefield, "Test Rain Flask");
        sc.card(P, Zone::Hand, "Test Rain Measure");
        let mut s = Script::new(sc.build());
        s.cast("Test Rain Measure").target_object(target).pay();
        if leave {
            s.activate("Test Rain Flask").pay().pass_all();
        }
        s.pass_all();
        assert_eq!(s.find(Q, Zone::Graveyard, THREE).is_some(), leave);
    }
    assert!(!forge_test_blockers(&test.replace("Creature.cmcLEX", "Artifact.cmcLEX")).is_empty());
}

#[test]
fn cr_608_2h_the_same_last_known_counter_count_applies_to_draw_and_gain() {
    let jar = "Name:Test Rain Jar\nManaCost:0\nTypes:Artifact\n\
        A:AB$ Draw | Cost$ T Sac<1/CARDNAME> | NumCards$ X | SubAbility$ Gain | SpellDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$CardCounters.ACQUIREDTASTE\nOracle:Text.";
    let mut sc = scene(&[jar]);
    let src = sc.card(P, Zone::Battlefield, "Test Rain Jar");
    sc.counters(
        src,
        CounterKind::Named(CounterName::new("acquired taste").unwrap()),
        3,
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Rain Jar").pay().pass_all();
    assert_eq!(s.st.player(P).life, 43);
    assert_eq!(s.st.zones.hands[0].len(), 3);
}

#[test]
fn cr_614_16_counters_on_the_found_card_are_part_of_its_entry() {
    let spell = ritual(
        "ChangeZone | Origin$ Library | Destination$ Battlefield | ChangeType$ Creature.cmcEQX | ChangeNum$ 1 | WithCountersType$ P1P1 | WithCountersAmount$ 2 | Tapped$ True",
    );
    let ward = "Name:Test Rain Ward\nManaCost:0\nTypes:Enchantment\n\
        R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ Scale | Description$ Text.\n\
        SVar:Scale:DB$ ReplaceCounter | ValidCounterType$ P1P1 | ChooseCounter$ True | Amount$ X\n\
        SVar:X:ReplaceCount$CounterNum/Plus.1\nOracle:Text.";
    let seed = "Name:Test Rain Seed\nManaCost:1\nTypes:Creature Plant\nPT:0/0\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Gain | TriggerDescription$ Text.\n\
        SVar:Gain:DB$ GainLife | LifeAmount$ X\nSVar:X:Count$CardCounters.P1P1\nOracle:Text.";
    let mut sc = scene(&[&spell, ward, seed]);
    sc.card(P, Zone::Battlefield, "Test Rain Ward");
    let library = sc.card(P, Zone::Library, "Test Rain Seed");
    sc.card(P, Zone::Hand, "Test Rain Ritual");
    let mut s = Script::new(sc.build());
    s.cast("Test Rain Ritual").x(1).pay().pass_all();
    pick(&mut s, library);
    let id = s.find(P, Zone::Battlefield, "Test Rain Seed").unwrap();
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 3);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 43);
}
