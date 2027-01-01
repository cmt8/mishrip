//! D-1242. See docs/rules-notes/d1242-fixed-spell-price.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Mosaic Gate";
const GATE: &str = r#"Name:Test Mosaic Gate
ManaCost:6
Types:Artifact
S:Mode$ AlternativeCost | ValidPlayer$ You | Cost$ W U B R G | ValidSA$ Spell | Description$ Text.
Oracle:Text."#;
const LANDS: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
const GIANT: &str = "Test Mosaic Giant";
const BODY: &str =
    "Name:Test Mosaic Giant\nManaCost:7 R\nTypes:Legendary Creature Giant\nPT:6/7\nOracle:";
const BRIGHT: &str = "Name:Test Mosaic Lamp\nManaCost:X U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const FREE: &str = "Name:Test Mosaic Light\nManaCost:no cost\nColors:white\nTypes:Sorcery\nK:Suspend:2:1 W\nA:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const EXTRA: &str = "Name:Test Mosaic Bird\nManaCost:7 U\nTypes:Creature Bird\nPT:5/4\nA:SP$ PermanentCreature | Cost$ 7 U Discard<1/Card>\nOracle:As an additional cost to cast this spell, discard a card.";
const DOOR: &str = "Name:Test Mosaic Passage\nManaCost:3\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ Creature.YouOwn+nonLand | Condition$ PlayerTurn | MayPlay$ True | EffectZone$ Battlefield | AffectedZone$ Graveyard | MayPlayLimit$ 1 | MayPlayText$ Creature | Description$ Text.\nOracle:Text.";
const PLAY: &str = "Name:Test Mosaic View\nManaCost:0\nTypes:Instant\nA:SP$ Dig | Defined$ You | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Now | SpellDescription$ Text.\nSVar:Now:DB$ Play | Defined$ Remembered | Controller$ You | Optional$ True | SubAbility$ Clear\nSVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, BODY, BRIGHT, EXTRA, FREE, DOOR, PLAY], &[]),
        1242,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc
}
fn available(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::LimitedCast{card,..} if *card==id))
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick(
        "fixed price",
        |_, o| matches!(o,OptionDesc::LimitedCast{card,..} if *card==id),
    );
}
#[test]
fn the_price_is_reusable_and_replaces_the_mana_cost_without_changing_mana_value() {
    let mut sc = scene();
    let gate = sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &LANDS);
    sc.cards(A, Battlefield, &LANDS);
    let giant = sc.card(A, Hand, GIANT);
    let light = sc.card(A, Hand, "Test Mosaic Light");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(gate)).join(" ");
    assert!(
        text.contains("{W}{U}{B}{R}{G}") && !text.contains("Once"),
        "{text}"
    );
    assert!(!s.can_cast("Test Mosaic Light"));
    cast(&mut s, giant);
    assert_eq!(s.kind(), ChoiceKind::PayMana);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pay();
        let spell = g.st.stack.last().unwrap();
        assert_eq!(chars(&g.st, spell.id).mana_value(), 8);
        assert!(spell.alt.is_some());
        g.pass_all();
        cast(g, light);
        g.pay().pass_all();
        assert_eq!(g.st.player(A).life, 41);
        assert!(
            g.st.zones
                .battlefield
                .iter()
                .filter(|&&id| LANDS.contains(&g.name(id).as_str()))
                .all(|&id| g.st.object(id).tapped)
        );
    }
    assert_eq!(
        s.count(|e| matches!(e,Event::PriceChosen{source,..} if *source==gate)),
        2
    );
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn no_permission_without_the_permanent_or_without_a_required_color() {
    for grant in [None, Some(A), Some(B)] {
        let mut sc = scene();
        if let Some(owner) = grant {
            sc.card(owner, Battlefield, NAME);
        }
        let gate = sc.card(A, Hand, NAME);
        let giant = sc.card(A, Hand, GIANT);
        if grant == Some(A) {
            sc.cards(
                A,
                Battlefield,
                &["Plains", "Swamp", "Mountain", "Forest", "Forest"],
            );
        } else {
            sc.cards(A, Battlefield, &LANDS);
        }
        let s = Script::new(sc.build());
        assert!(!available(&s, gate) && !available(&s, giant));
        assert!(!s.can_cast_with(NAME));
    }
}
#[test]
fn spell_x_is_zero_on_an_opponents_turn_and_normal_timing_still_applies() {
    let mut sc = scene();
    sc.turn(B, Step::PrecombatMain);
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &LANDS);
    let giant = sc.card(A, Hand, GIANT);
    let lamp = sc.card(A, Hand, "Test Mosaic Lamp");
    let mut s = Script::new(sc.build());
    s.pass();
    assert!(!available(&s, giant));
    assert!(player_view(&s.st, B).decision.is_none());
    cast(&mut s, lamp);
    s.pay();
    assert_eq!(s.st.stack.last().unwrap().x, 0);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 40);
}
#[test]
fn additional_discard_and_commander_tax_stay_payable() {
    for extra in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Battlefield, &LANDS);
        let bird = sc.card(A, Hand, "Test Mosaic Bird");
        if extra {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, bird), extra);
        if extra {
            cast(&mut s, bird);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(
                s.find(A, Graveyard, "Island").is_some(),
                "{:?}",
                s.decision()
            );
        }

        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Battlefield, &LANDS);
        sc.card(A, Battlefield, "Island");
        if extra {
            sc.card(A, Battlefield, "Island");
        }
        let giant = sc.commander(A, Command, GIANT);
        let mut st = sc.build();
        let instance = st.object(giant).card_instance;
        st.players[0].commander_casts.insert(instance, 1);
        let mut s = Script::new(st);
        assert_eq!(available(&s, giant), extra);
        if extra {
            cast(&mut s, giant);
            s.pay().pass_all();
            assert_eq!(s.st.player(A).commander_casts[&instance], 2);
        }
    }
}
#[test]
fn a_separate_permission_supplies_the_zone() {
    for permission in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, NAME);
        sc.cards(A, Battlefield, &LANDS);
        if permission {
            sc.card(A, Battlefield, "Test Mosaic Passage");
        }
        let card = sc.card(A, Graveyard, GIANT);
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, card), permission);
        if permission {
            cast(&mut s, card);
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, GIANT).is_some());
        }
    }
}
#[test]
fn an_immediate_paid_cast_can_use_the_price() {
    let mut sc = scene();
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &LANDS);
    sc.card(A, Library, GIANT);
    sc.card(A, Hand, "Test Mosaic View");
    let mut s = Script::new(sc.build());
    s.cast("Test Mosaic View").pay().pass_all();
    let id = s.find(A, Exile, GIANT).unwrap();
    cast(&mut s, id);
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, GIANT).is_some());
}
#[test]
fn an_immediate_free_cast_cannot_prefix_another_alternative_price() {
    let free=PLAY.replace("Defined$ Remembered | Controller$ You","Valid$ Card.IsRemembered | ValidSA$ Spell | ValidZone$ Exile | Controller$ You | WithoutManaCost$ True | Amount$ All");
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[GATE, BODY, &free], &[]),
        1242,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.card(A, Battlefield, NAME);
    sc.cards(A, Battlefield, &LANDS);
    sc.card(A, Library, GIANT);
    sc.card(A, Hand, "Test Mosaic View");
    let mut s = Script::new(sc.build());
    s.cast("Test Mosaic View").pay().pass_all();
    let id = s.find(A, Exile, GIANT).unwrap();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert!(!available(&s, id));
    s.respond(Response::Pick(vec![0])).pay().pass_all();
    assert!(s.find(A, Battlefield, GIANT).is_some());
    assert_eq!(s.count(|e| matches!(e, Event::PriceChosen { .. })), 0);
}
#[test]
fn refuse_other_conditions_and_cost_shapes() {
    for bad in [
        GATE.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        GATE.replace("ValidSA$ Spell", "ValidSA$ Activated"),
        GATE.replace("ValidSA$ Spell", "ValidSA$ Spell | EffectZone$ Command"),
        GATE.replace("ValidSA$ Spell", "ValidSA$ Spell | Condition$ PlayerTurn"),
        GATE.replace("W U B R G", "PayLife<2>"),
        GATE.replace("W U B R G", "X G"),
        GATE.replace("Cost$ W U B R G | ", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-2397. The same independent permission and cost planner also
// handles energy prices restricted to permanent spells.
const SOURCE: &str = "Test Mosaic Keeper";
const KEEPER:&str="Name:Test Mosaic Keeper
ManaCost:3
Types:Creature Druid
PT:2/2
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | TriggerZones$ Battlefield | ValidCard$ Land.YouCtrl | Execute$ Charge | TriggerDescription$ Text.
SVar:Charge:DB$ PutCounter | Defined$ You | CounterType$ ENERGY | CounterNum$ 2
S:Mode$ Continuous | Affected$ Card.YouCtrl+Permanent+nonLand | MayPlay$ True | MayPlayAltManaCost$ PayEnergy<8> | MayPlayDontGrantZonePermissions$ True | AffectedZone$ Hand,Graveyard,Exile,Library,Command | Description$ Text.
Oracle:Text.";
const CELL: &str = "Name:Test Mosaic Cell\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T PayEnergy<1> | Produced$ U | SpellDescription$ Text.\nOracle:Text.";
const BOTH: &str = "Name:Test Mosaic Wave\nManaCost:U\nTypes:Sorcery\nAlternateMode:Modal\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.\n\nALTERNATE\n\nName:Test Mosaic Waveplate\nManaCost:X U\nTypes:Artifact\nOracle:";
const ENERGY: card_model::CounterKind = card_model::CounterKind::ENERGY;
fn charged(n: u32) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[KEEPER, BODY, EXTRA, CELL, BOTH, BRIGHT, DOOR, PLAY], &[]),
        2397,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 7);
    }
    sc.st.players[0].counters.insert(ENERGY, n);
    sc.st.players[1].counters.insert(ENERGY, 16);
    sc
}

#[test]
fn landfall_funds_repeatable_permanent_prices_for_the_proposed_face_only() {
    let mut sc = charged(14);
    let source = sc.card(A, Battlefield, SOURCE);
    let modal = sc.card(A, Hand, "Test Mosaic Wave");
    let instant = sc.card(A, Hand, "Test Mosaic Lamp");
    let land = sc.card(A, Hand, "Forest");
    let giant = sc.card(A, Hand, GIANT);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    assert!(
        text.contains("permanent spells") && text.contains("8 energy"),
        "{text}"
    );
    assert!(!available(&s, land));
    assert!(!available(&s, instant));
    s.pick("land", |_, o| *o == OptionDesc::PlayLand { card: land })
        .pass_all();
    assert_eq!(s.st.player(A).counters_of(ENERGY), 16);
    assert!(!s.has(|_, o| matches!(o,OptionDesc::LimitedCast{card,face:0,..} if *card==modal)));
    s.pick("artifact",|_,o|matches!(o,OptionDesc::LimitedCast{source:id,card,face:1,..} if *card==modal && *id==source)).pay();
    assert_eq!(s.st.stack[0].x, 0);
    assert_eq!(s.st.player(A).counters_of(ENERGY), 8);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Mosaic Waveplate").is_some());
    cast(&mut s, giant);
    s.pay();
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 8);
    s.pass_all();
    assert_eq!(s.st.player(A).counters_of(ENERGY), 0);
    assert_eq!(s.st.player(A).energy_removed_this_turn, 16);
    assert_eq!(s.st.player(B).counters_of(ENERGY), 16);
}

#[test]
fn repayment_keeps_commander_tax_and_reserves_energy_during_mana_abilities() {
    for energy in [7, 8, 9] {
        let mut sc = charged(energy);
        sc.cards(A, Battlefield, &[SOURCE, "Forest", "Test Mosaic Cell"]);
        let commander = sc.commander(A, Command, GIANT);
        let mut st = sc.build();
        let instance = st.object(commander).card_instance;
        st.players[0].commander_casts.insert(instance, 1);
        let mut s = Script::new(st);
        assert_eq!(available(&s, commander), energy == 9, "at {energy}");
        if energy == 9 {
            cast(&mut s, commander);
            assert_eq!(s.kind(), ChoiceKind::PayMana);
            let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
            for t in [&mut s, &mut g] {
                t.tap("Test Mosaic Cell", engine_core::mana::ManaType::Blue)
                    .pay()
                    .pass_all();
                assert_eq!(t.st.player(A).counters_of(ENERGY), 0);
                assert_eq!(t.st.player(A).commander_casts[&instance], 2);
                assert_eq!(t.st.player(A).energy_removed_this_turn, 9);
                assert!(t.find(A, Battlefield, GIANT).is_some());
            }
            assert_eq!(s.st.state_hash(), g.st.state_hash());
        }
    }
}
#[test]
fn energy_replaces_only_the_mana_cost_and_still_needs_permission() {
    for extra in [false, true] {
        let mut sc = charged(8);
        sc.card(A, Battlefield, SOURCE);
        let bird = sc.card(A, Hand, "Test Mosaic Bird");
        if extra {
            sc.card(A, Hand, "Island");
        }
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, bird), extra);
        if extra {
            cast(&mut s, bird);
            s.pay();
            assert_eq!(s.kind(), ChoiceKind::Discard);
            s.respond(Response::Pick(vec![0])).pay().pass_all();
            assert!(s.find(A, Graveyard, "Island").is_some());
            assert!(s.find(A, Battlefield, "Test Mosaic Bird").is_some());
            assert_eq!(s.st.player(A).counters_of(ENERGY), 0);
        }
        let mut sc = charged(8);
        sc.card(A, Battlefield, SOURCE);
        if extra {
            sc.card(A, Battlefield, "Test Mosaic Passage");
        }
        let giant = sc.card(A, Graveyard, GIANT);
        let mut s = Script::new(sc.build());
        assert_eq!(available(&s, giant), extra);
        if extra {
            cast(&mut s, giant);
            s.pay().pass_all();
            assert!(s.find(A, Battlefield, GIANT).is_some());
            assert_eq!(s.st.player(A).counters_of(ENERGY), 0);
        }
    }
}
#[test]
fn the_price_alone_neither_accelerates_spells_nor_grants_itself() {
    let mut sc = charged(8);
    let uncast = sc.card(A, Hand, SOURCE);
    let giant = sc.card(A, Hand, GIANT);
    let s = Script::new(sc.build());
    assert!(!available(&s, uncast) && !available(&s, giant));
    let mut sc = charged(8);
    sc.turn(B, Step::Upkeep);
    sc.card(A, Battlefield, SOURCE);
    let giant = sc.card(A, Hand, GIANT);
    let mut s = Script::new(sc.build());
    s.pass();
    assert_eq!(s.who(), A);
    assert!(!available(&s, giant));
    let mut sc = charged(8);
    sc.card(A, Battlefield, SOURCE);
    sc.card(A, Library, GIANT);
    sc.card(A, Hand, "Test Mosaic View");
    let mut s = Script::new(sc.build());
    s.cast("Test Mosaic View").pass_all();
    let exiled = s.find(A, Exile, GIANT).unwrap();
    cast(&mut s, exiled);
    s.pay().pass_all();
    assert!(s.find(A, Battlefield, GIANT).is_some());
    assert_eq!(s.st.player(A).counters_of(ENERGY), 0);
}
#[test]
fn energy_price_shape_requires_permanents_only_and_no_zone_permission() {
    for bad in [
        KEEPER.replace("+Permanent", ""),
        KEEPER.replace("PayEnergy<8>", "PayEnergy<0>"),
        KEEPER.replace("PayEnergy<8>", "PayEnergy<X>"),
        KEEPER.replace("PayEnergy<8>", "PayEnergy<8> PayLife<1>"),
        KEEPER.replace(
            "DontGrantZonePermissions$ True",
            "DontGrantZonePermissions$ False",
        ),
        KEEPER.replace("Library,Command", "Library"),
        KEEPER.replace("MayPlay$ True", "MayPlay$ True | MayPlayLimit$ 1"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
