//! D-773. See docs/rules-notes/d773-cant-sacrifice.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FRAIL: &str = "Name:Test Winter Spirit\nManaCost:1\nTypes:Creature Spirit\nPT:2/2\nOracle:";
const SAFE: &str = "Name:Test Summer Spirit\nManaCost:3\nTypes:Creature Spirit\nPT:2/2\n\
S:Mode$ CantSacrifice | ValidCard$ Card.Self | Secondary$ True | Description$ Text.\n\
A:AB$ Draw | Cost$ Sac<1/CARDNAME> | NumCards$ 1 | SpellDescription$ Text.\n\
A:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const ARMOR: &str = "Name:Test Steel Coat\nManaCost:1\nTypes:Artifact Equipment\nK:Equip:1\n\
S:Mode$ CantSacrifice | ValidCard$ Creature.EquippedBy | Description$ Text.\nOracle:Text.";
const ALTAR: &str = "Name:Test Spirit Altar\nManaCost:1\nTypes:Artifact\n\
A:AB$ Mana | Cost$ Sac<1/Creature> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
const PUMP: &str = "Name:Test Spirit Pool\nManaCost:1\nTypes:Artifact\n\
A:AB$ Pump | Cost$ B Sac<X/Spirit> | ValidTgts$ Creature | NumAtt$ +X | NumDef$ -X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const DRAIN: &str = "Name:Test Spirit Offering\nManaCost:B\nTypes:Sorcery\n\
A:SP$ GainLife | Cost$ B Sac<X/Spirit> | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
const ED: &str = "Name:Test Spirit Edict\nManaCost:0\nTypes:Instant\nA:SP$ Sacrifice | Defined$ You | SacValid$ Creature | SpellDescription$ Text.\nOracle:Sacrifice a creature.";
const ALL: &str = "Name:Test Spirit Tide\nManaCost:0\nTypes:Instant\nA:SP$ SacrificeAll | ValidCards$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DUST: &str = "Name:Test Winter Dust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Destroy target permanent.";
const EAT: &str = "Name:Test Burning Lamp\nManaCost:1\nTypes:Artifact\nA:AB$ Draw | Cost$ Sac<1/Creature> | NumCards$ 1 | SpellDescription$ Text.\nOracle:Text.";
const COIN: &str = "Name:Test Summer Coin\nManaCost:B\nTypes:Artifact\nOracle:";
const HERO: &str = "Name:Test Winter Camp\nManaCost:1\nTypes:Creature Human\nPT:2/2\nK:Mobilize:1\n\
S:Mode$ Continuous | Affected$ Warrior.YouCtrl+token | AddStaticAbility$ Safe | Condition$ PlayerTurn | Phases$ End of Turn | Description$ Text.\n\
SVar:Safe:Mode$ CantSacrifice | ValidCard$ Card.Self | ActiveZones$ Battlefield | Description$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "r_1_1_warrior",
    "Name:Test Winter Token\nManaCost:no cost\nColors:red\nTypes:Creature Warrior\nPT:1/1\nOracle:",
);
fn setup(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[
                FRAIL, SAFE, ARMOR, ALTAR, PUMP, DRAIN, ED, ALL, DUST, COIN, HERO, extra,
            ],
            &[TOKEN],
        ),
        773,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn neither_the_source_nor_another_cost_can_sacrifice_the_protected_spirit() {
    let mut sc = setup(EAT);
    let spirit = sc.card(A, Battlefield, "Test Summer Spirit");
    sc.cards(A, Battlefield, &["Test Spirit Altar", "Test Burning Lamp"]);
    sc.cards(
        A,
        Hand,
        &[
            "Test Summer Coin",
            "Test Spirit Edict",
            "Test Spirit Tide",
            "Test Winter Dust",
        ],
    );
    let mut s = Script::new(sc.build());
    assert!(
        rules_text(s.st.card_def(spirit))
            .join(" ")
            .contains("can't be sacrificed")
    );
    assert!(!s.can_cast("Test Summer Coin"));
    assert!(!s.has(|_, o| matches!(
        o,
        OptionDesc::ActivateAbility { .. } | OptionDesc::TapForMana { .. }
    )));
    s.cast("Test Spirit Edict").pass_all();
    assert!(s.st.still_there(spirit));
    s.cast("Test Spirit Tide").pass_all();
    assert!(s.st.still_there(spirit));
    s.cast("Test Winter Dust").target_object(spirit).pass_all();
    assert!(!s.st.still_there(spirit));
}
#[test]
fn x_sacrifices_for_a_spell_or_activation_only_count_legal_choices() {
    for spell in [true, false] {
        let mut sc = setup(EAT);
        let safe = sc.card(A, Battlefield, "Test Summer Spirit");
        let offer = sc.card(A, Battlefield, "Test Winter Spirit");
        sc.cards(A, Battlefield, &["Swamp", "Test Spirit Pool"]);
        sc.card(A, Hand, "Test Spirit Offering");
        let mut s = Script::new(sc.build());
        if spell {
            s.cast("Test Spirit Offering");
        } else {
            s.activate("Test Spirit Pool");
        }
        assert_eq!(s.decision().prim, Primitive::PickNumber { min: 0, max: 1 });
        s.x(1);
        if !spell {
            s.target_object(safe);
        }
        s.pay();
        assert_eq!(s.kind(), ChoiceKind::Sacrifice);
        assert_eq!(s.options(), &[OptionDesc::Card { card: offer }]);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let mark = s.events.len();
        for g in [&mut s, &mut saved] {
            g.respond(Response::Pick(vec![0])).pass_all();
            assert!(!g.st.still_there(offer) && g.st.still_there(safe));
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
        assert_eq!(&s.events[mark..], saved.events);
    }
}
#[test]
fn tap_and_exile_costs_are_still_legal() {
    for cost in ["tapXType<1/Creature>", "Exile<1/Creature>"] {
        let mut sc = setup(&EAT.replace("Sac<1/Creature>", cost));
        let id = sc.card(A, Battlefield, "Test Summer Spirit");
        sc.card(A, Battlefield, "Test Burning Lamp");
        let mut s = Script::new(sc.build());
        s.activate("Test Burning Lamp")
            .pick("pay", |_, o| *o == OptionDesc::Card { card: id })
            .pass_all();
        if cost.starts_with("tap") {
            assert!(s.st.object(id).tapped);
        } else {
            assert!(s.find(A, Exile, "Test Summer Spirit").is_some());
        }
    }
}
#[test]
fn attached_equipment_prevents_only_the_equipped_creatures_sacrifice() {
    let mut sc = setup(EAT);
    let armor = sc.card(A, Battlefield, "Test Steel Coat");
    let body = sc.card(A, Battlefield, "Test Winter Spirit");
    sc.attach(armor, body);
    let other = sc.card(A, Battlefield, "Test Winter Spirit");
    sc.cards(
        A,
        Hand,
        &["Test Spirit Edict", "Test Winter Dust", "Test Spirit Tide"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Spirit Edict").pass_all();
    assert_eq!(s.options(), &[OptionDesc::Card { card: other }]);
    s.respond(Response::Pick(vec![0]));
    s.cast("Test Winter Dust").target_object(armor).pass_all();
    s.cast("Test Spirit Tide").pass_all();
    assert!(!s.st.still_there(body));
}
#[test]
fn a_grant_during_the_end_step_applies_before_the_delayed_sacrifice() {
    for remove in [false, true] {
        let mut sc = setup(EAT);
        sc.turn(A, Step::BeginningOfCombat);
        let hero = sc.card(A, Battlefield, "Test Winter Camp");
        sc.card(A, Hand, "Test Winter Dust");
        let mut s = Script::new(sc.build());
        s.pass_all()
            .pick("attack", |_, o| {
                matches!(o, OptionDesc::Attack { defender: B, .. })
            })
            .pass_all();
        let token =
            s.st.zones
                .battlefield
                .iter()
                .copied()
                .find(|&id| s.st.object(id).is_token)
                .unwrap();
        for _ in 0..50 {
            if s.st.turn.step == Step::End {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass_all(),
                ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
                other => panic!("unexpected {other:?}"),
            };
        }
        assert_eq!(s.st.stack.len(), 1);
        if remove {
            s.cast("Test Winter Dust").target_object(hero).pass_all();
        }
        s.pass_all();
        assert_eq!(s.st.still_there(token), !remove);
    }
}
#[test]
fn costs_and_causes_cannot_be_narrowed_silently() {
    for text in [
        SAFE.replace("Card.Self", "Card.YouCtrl"),
        SAFE.replace("Secondary$ True", "ForCost$ False"),
        HERO.replace("ActiveZones$ Battlefield", "ActiveZones$ Command"),
        ARMOR.replace("Creature.EquippedBy", "Creature.EnchantedBy"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

#[test]
fn mana_activations_respect_the_attachment_at_priority_and_while_paying() {
    use engine_core::mana::ManaType;
    const LAMP: &str = "Name:Test Frost Lamp\nManaCost:1\nTypes:Creature Spirit\nPT:1/1\nA:AB$ Mana | Cost$ Sac<1/CARDNAME> | Produced$ B | SpellDescription$ Text.\nOracle:Text.";
    for own in [false, true] {
        let mut sc = setup(LAMP);
        let armor = sc.card(A, Battlefield, "Test Steel Coat");
        let id = sc.card(
            A,
            Battlefield,
            if own {
                "Test Frost Lamp"
            } else {
                "Test Winter Spirit"
            },
        );
        sc.attach(armor, id);
        let name = if own {
            "Test Frost Lamp"
        } else {
            sc.card(A, Battlefield, "Test Spirit Altar");
            "Test Spirit Altar"
        };
        sc.cards(A, Hand, &["Test Summer Coin", "Test Winter Dust"]);
        let mut s = Script::new(sc.build());
        assert!(!s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
        assert!(!s.can_cast("Test Summer Coin"));
        s.cast("Test Winter Dust").target_object(armor).pass_all();
        assert!(s.has(|_, o| matches!(o, OptionDesc::TapForMana { .. })));
        s.cast("Test Summer Coin").tap(name, ManaType::Black);
        if !own {
            assert_eq!(s.options(), &[OptionDesc::Card { card: id }]);
            s.respond(Response::Pick(vec![0]));
        }
        s.pass_all();
        assert!(s.find(A, Battlefield, "Test Summer Coin").is_some());
        assert!(!s.st.still_there(id));
    }
    let mut sc = setup(EAT);
    let safe = sc.card(A, Battlefield, "Test Summer Spirit");
    let free = sc.card(A, Battlefield, "Test Winter Spirit");
    sc.card(A, Battlefield, "Test Spirit Altar");
    sc.card(A, Hand, "Test Summer Coin");
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Coin")
        .tap("Test Spirit Altar", ManaType::Black);
    assert_eq!(s.options(), &[OptionDesc::Card { card: free }]);
    s.respond(Response::Pick(vec![0])).pass_all();
    assert!(s.st.still_there(safe) && !s.st.still_there(free));
}
