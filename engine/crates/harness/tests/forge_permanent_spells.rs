//! D-1424. See docs/rules-notes/d1424-permanent-spells.md.
use card_model::{CardType::Enchantment, CounterKind, describe::rules_text};
use engine_core::{
    GameConfig, OptionDesc, PlayerId, layers::chars, rooms::Door, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);
const LEFT: &str = "Name:Test Glass Lamp\nManaCost:0\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Permanent.nonLand+YouCtrl | AffectedZone$ Battlefield,Stack | AddType$ Enchantment | Description$ Text.\nOracle:Text.";
const RIGHT: &str = "Name:Test Glass Hall\nManaCost:0\nTypes:Enchantment Room\n\
 T:Mode$ SpellCast | ValidCard$ Enchantment | ValidActivatingPlayer$ You | Execute$ Scale | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
 SVar:Scale:DB$ PutCounter | ValidTgts$ Creature | TargetMin$ 0 | TargetMax$ 1 | CounterType$ P1P1 | CounterNum$ Size\n\
 SVar:Size:TriggeredSpellAbility$CardManaCostLKI\nOracle:Text.";
const CUBE: &str = "Name:Test Glass Cube\nManaCost:X 1\nTypes:Artifact\nOracle:";
const BIRD: &str = "Name:Test Glass Bird\nManaCost:2\nTypes:Creature Bird\nPT:2/1\nOracle:";
const SNAP: &str = "Name:Test Glass Snap\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const QUICK: &str =
    "Name:Test Glass Flea\nManaCost:0\nTypes:Creature Insect\nPT:1/1\nK:Flash\nOracle:Flash";
const DISCOUNT: &str = "Name:Test Glass Cheap\nManaCost:1\nTypes:Artifact\nS:Mode$ ReduceCost | ValidCard$ Enchantment | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const TAX: &str = "Name:Test Glass Tax\nManaCost:1\nTypes:Artifact\nS:Mode$ RaiseCost | ValidCard$ Enchantment | Type$ Spell | Activator$ You | Amount$ 1 | Description$ Text.\nOracle:Text.";
const BAN: &str = "Name:Test Glass Stop\nManaCost:1\nTypes:Artifact\nS:Mode$ CantBeCast | ValidCard$ Enchantment | Caster$ You | Description$ Text.\nOracle:Text.";
const HASTE: &str = "Name:Test Glass Fast\nManaCost:1\nTypes:Artifact\nS:Mode$ CastWithFlash | ValidCard$ Enchantment | ValidSA$ Spell | Caster$ You | Description$ Text.\nOracle:Text.";
fn scene(light: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[light, CUBE, BIRD, SNAP, QUICK, DISCOUNT, TAX, BAN, HASTE],
            &[],
        ),
        1424,
    );
    for p in [P, Q] {
        sc.library(p, "Forest", 9);
    }
    sc.turn(P, Step::PrecombatMain);
    sc
}

#[test]
fn cr_709_5_door_type_on_spells_and_permanents_and_x_when_cast() {
    let room = format!(
        "{}\n\nALTERNATE\n\n{RIGHT}",
        LEFT.replace("Types:Enchantment", "Types:Enchantment Room")
            .replace("Oracle:Text.", "AlternateMode:Split\nOracle:Text.")
    );
    let mut sc = scene(&room);
    sc.card(P, Hand, "Test Glass Lamp // Test Glass Hall");
    let cube = sc.card(P, Hand, "Test Glass Cube");
    let other = sc.card(Q, Battlefield, "Test Glass Bird");
    let bird = sc.card(P, Battlefield, "Test Glass Bird");
    let tree = sc.card(P, Battlefield, "Forest");
    sc.cards(P, Battlefield, &["Forest"; 2]);
    sc.card(Q, Hand, "Test Glass Flea");
    sc.card(P, Hand, "Test Glass Snap");
    let mut s = Script::new(sc.build());
    s.cast_face("Test Glass Hall").pay().pass_all();
    assert!(!chars(&s.st, bird).is(Enchantment));
    s.pick("left door", |_, o| {
        matches!(
            o,
            OptionDesc::UnlockDoor {
                door: Door::Left,
                ..
            }
        )
    })
    .pay();
    assert!(chars(&s.st, bird).is(Enchantment));
    for id in [cube, other, tree] {
        assert!(!chars(&s.st, id).is(Enchantment));
    }
    s.cast("Test Glass Snap").pay();
    assert_eq!(s.st.stack.len(), 1);
    assert!(!chars(&s.st, s.st.stack[0].id).is(Enchantment));
    s.pass().cast("Test Glass Flea").pay();
    assert_eq!(s.st.stack.len(), 2);
    assert!(!chars(&s.st, s.st.stack[1].id).is(Enchantment));
    s.pass_all().pass_all().cast("Test Glass Cube").x(2).pay();
    assert!(chars(&s.st, s.st.stack[0].id).is(Enchantment));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.target_object(bird).pass_all();
        assert_eq!(g.st.object(bird).counters_of(CounterKind::PlusOne), 3);
        g.pass_all();
        assert!(chars(&g.st, g.find(P, Battlefield, "Test Glass Cube").unwrap()).is(Enchantment));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn cr_601_2f_a_card_outside_the_stack_does_not_need_the_projected_type_to_get_its_price() {
    for (source, lands, legal) in [
        ("Test Glass Cheap", 1, true),
        ("Test Glass Tax", 2, false),
        ("Test Glass Tax", 3, true),
        ("Test Glass Stop", 3, false),
    ] {
        let mut sc = scene(LEFT);
        let lamp = sc.card(P, Battlefield, "Test Glass Lamp");
        sc.card(P, Battlefield, source);
        for _ in 0..lands {
            sc.card(P, Battlefield, "Forest");
        }
        let ids = [Hand, Graveyard, Exile, Library].map(|zone| sc.card(P, zone, "Test Glass Bird"));
        let mut s = Script::new(sc.build());
        let rules = rules_text(s.st.card_def(lamp)).join(" ");
        assert!(rules.contains("permanent spells you control"), "{rules}");
        for id in ids {
            assert!(!chars(&s.st, id).is(Enchantment));
        }
        assert_eq!(s.can_cast("Test Glass Bird"), legal, "{source}");
        if legal {
            s.cast("Test Glass Bird").pay();
            assert_eq!(s.st.stack.len(), 1);
            assert!(s.st.player(P).cast_this_turn[0].chars.is(Enchantment));
        }
    }
}

#[test]
fn cr_601_3b_flash_permission_checks_the_proposed_spell() {
    for active in [false, true] {
        let mut sc = scene(LEFT);
        if active {
            sc.card(P, Battlefield, "Test Glass Lamp");
        }
        sc.cards(P, Battlefield, &["Test Glass Fast", "Forest", "Forest"]);
        sc.cards(P, Hand, &["Test Glass Snap", "Test Glass Bird"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Glass Snap").pay();
        assert_eq!(s.can_cast("Test Glass Bird"), active);
        if active {
            s.cast("Test Glass Bird").pay();
            assert_eq!(s.st.stack.len(), 2);
        }
    }
}

#[test]
fn cr_112_2_borrowed_spell_uses_its_casters_grant_for_restricted_mana() {
    let lend = "Name:Test Glass Loan\nManaCost:0\nTypes:Artifact\n\
 A:AB$ Dig | Cost$ T | ValidTgts$ Opponent | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Permit | SpellDescription$ Text.\n\
 SVar:Permit:DB$ Effect | RememberObjects$ RememberedCard | StaticAbilities$ Borrow | SubAbility$ Clear | ForgetOnMoved$ Exile\n\
 SVar:Borrow:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Exile the top two cards of target opponent's library. Until end of turn, you may play those cards.";
    let well = "Name:Test Glass Well\nManaCost:0\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ C | RestrictValid$ Spell.Enchantment | SpellDescription$ Text.\nOracle:Text.";
    for controller in [P, Q] {
        let mut sc = Scenario::new(
            GameConfig::commander(2),
            forge_test_catalog(&[LEFT, lend, well, BIRD], &[]),
            1424,
        );
        sc.turn(P, Step::PrecombatMain);
        for p in [P, Q] {
            sc.library(p, "Forest", 7);
        }
        sc.card(Q, Library, "Test Glass Bird");
        sc.cards(
            P,
            Battlefield,
            &["Test Glass Loan", "Test Glass Well", "Forest"],
        );
        sc.card(controller, Battlefield, "Test Glass Lamp");
        let mut s = Script::new(sc.build());
        s.activate("Test Glass Loan").target_player(Q).pass_all();
        let bird = s.find(Q, Exile, "Test Glass Bird").unwrap();
        assert!(!chars(&s.st, bird).is(Enchantment));
        assert_eq!(s.can_cast("Test Glass Bird"), controller == P);
        if controller == P {
            s.cast("Test Glass Bird").pay().pass_all();
            let arrived = s.find(Q, Battlefield, "Test Glass Bird").unwrap();
            assert_eq!(chars(&s.st, arrived).controller, P);
            assert!(chars(&s.st, arrived).is(Enchantment));
        }
    }
}

#[test]
fn partial_zone_grants_of_other_kinds_stay_closed() {
    for bad in [
        LEFT.replace("Battlefield,Stack", "Stack"),
        LEFT.replace("AddType$ Enchantment", "AddKeyword$ Flying"),
        LEFT.replace("AddType$ Enchantment", "AddType$ Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
